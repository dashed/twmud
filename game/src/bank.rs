//! The bank: `SPECIAL(bank)` in spec_rooms.c. Whoever stands in its room puts gold there, takes some out
//! and asks for their balance.
//!
//! How much it holds for somebody follows from their level: [`most_for`]. Every coin goes from the
//! hand to the bank or back by [`World::pay`](crate::world::live::World::pay), and nothing here makes
//! or ends one.

use crate::channels::log::all_gods_read;
use crate::commands::{CommandNumber, number};
use crate::gold::{MOST_IN_HAND, may_give_who_has};
use crate::movement::come_into;
use crate::newcomers::{self, Making};
use crate::player::saving::{Saving, save_here};
use crate::random::Random;
use crate::telling::{Act, Telling, To};
use crate::world::flags::PlayerFlags;
use crate::world::live::CharacterId;
use crate::world::live::money::{MOST, Purse};
use crate::world::number::{MonsterNumber, RoomNumber};
use crate::zones::Sweeps;

pub(crate) const DEPOSIT: u16 = 219;
pub(crate) const WITHDRAW: u16 = 220;
pub(crate) const BALANCE: u16 = 221;

/// What is done here takes all of these.
pub trait Scene: Saving + Making + Sweeps {}

impl<S: Saving + Making + Sweeps> Scene for S {}

/// Those who hunt somebody come from here.
const GUARD_HALL: RoomNumber = RoomNumber(3007);

/// Who hunts a player of this level: the first up to their level. Nobody hunts a god.
const HUNTERS: [(u8, MonsterNumber); 6] = [
    (10, MonsterNumber(12_010)),
    (20, MonsterNumber(12_011)),
    (30, MonsterNumber(12_012)),
    (40, MonsterNumber(12_013)),
    (49, MonsterNumber(12_014)),
    (50, MonsterNumber(10_760)),
];

fn hunter(level: u8) -> Option<MonsterNumber> {
    let hunter = HUNTERS.iter().find(|(up_to, _)| level <= *up_to);
    hunter.map(|(_, kind)| *kind)
}

/// The most that the bank holds for somebody of this level.
pub fn most_for(level: u8) -> i64 {
    i64::from(level) * 1_800_000
}

/// Somebody has typed a command in the bank, and this behind it. Whether it is one for the bank, which
/// takes it then, also when it refuses.
pub fn command(
    scene: &mut impl Scene,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if !matches!(command.0, DEPOSIT..=BALANCE) {
        return false;
    }
    let Some(is) = scene.world().character(who) else {
        return false;
    };
    // A player in another shape is a monster here: the bank knows only their own body.
    if is.player().is_none() {
        let text = b"I'm sorry, but we don't deal with monsters!  Shoo!\n\r";
        scene.tell(who, text);
        return true;
    }
    let level = is.life().level();
    if scene.world().has_chosen(who, PlayerFlags::PKILLER) {
        is_known(scene, who, level);
        return true;
    }
    let most = most_for(level);
    returns_the_rest(scene, who, most);
    let coins = i64::from(number(argument).unwrap_or(0));
    match command.0 {
        DEPOSIT => deposit(scene, who, coins, most),
        WITHDRAW => withdraw(scene, who, coins),
        _ => tell_balance(scene, who),
    }
    true
}

/// `check_convict`
fn is_known(scene: &mut impl Scene, who: CharacterId, level: u8) {
    if scene.random().number(1, 100) < 10 {
        sends_a_hunter(scene, level);
    }
    let to_them = "The teller looks pointedly between you and a poster on the wall.";
    scene.act(&Act::new(to_them, who).hidden(), To::Actor);
    let to_all = "The teller looks pointedly between $n and a poster on the wall.";
    scene.act(&Act::new(to_all, who).hidden(), To::Room);
}

/// One more of those who hunt a player of this level comes into the world: `launch_hunter`.
fn sends_a_hunter(scene: &mut impl Scene, level: u8) {
    let Some(kind) = hunter(level) else {
        return;
    };
    let Some(hall) = scene.world().find_room(GUARD_HALL) else {
        return all_gods_read(scene, "No guard hall for bounty hunters");
    };
    let Some(hunter) = newcomers::monster_or_log(scene, kind) else {
        return all_gods_read(scene, &format!("Problem loading bounty hunter: {kind}"));
    };
    // There is no reason why not: a zone sleeps for players only.
    let _ = come_into(scene, hunter, hall);
    scene.act(&Act::new("You hear a soft 'pop!'", hunter), To::Room);
    all_gods_read(scene, &format!("Launching bounty hunter {kind}"));
}

/// Whoever has lost levels gets back what the bank holds no longer, as much as they can carry.
fn returns_the_rest(scene: &mut impl Scene, who: CharacterId, most: i64) {
    let rest = has(scene, Purse::Bank(who)) - most;
    if rest <= 0 {
        return;
    }
    let text = b"I'm sorry, but we can no longer hold more than 1800000 coins per level.\n\r";
    scene.tell(who, text);
    let fits = i64::from(MOST) - has(scene, Purse::Hand(who));
    moves(scene, Purse::Bank(who), Purse::Hand(who), rest.min(fits));
}

fn deposit(scene: &mut impl Scene, who: CharacterId, coins: i64, most: i64) {
    let (hand, bank) = (Purse::Hand(who), Purse::Bank(who));
    let refusal: &[u8] = match () {
        () if coins > has(scene, hand) => b"You don't have enough for that!\n\r",
        () if coins <= 0 => b"Go away, you bother me.\n\r",
        () if coins > most - has(scene, bank) => {
            b"I'm sorry, Regulations only allow us to ensure 1800000 coins per level.\n\r"
        }
        () => {
            scene.tell(who, b"Thank you.\n\r");
            moves(scene, hand, bank, coins);
            tell_balance(scene, who);
            // If they cannot be saved, their last save has neither less in hand nor more here, and
            // the next one may work.
            let _ = save_here(scene, who);
            return;
        }
    };
    scene.tell(who, refusal);
}

fn withdraw(scene: &mut impl Scene, who: CharacterId, coins: i64) {
    let (hand, bank) = (Purse::Hand(who), Purse::Bank(who));
    let in_hand = has(scene, hand);
    if in_hand > MOST_IN_HAND {
        let text = b"You are carrying over 2 million gold!!  Deposit it or lose it!\n\r";
        scene.tell(who, text);
    }
    let may_carry_more = may_give_who_has(scene, who, who, in_hand);
    let fits = i64::from(MOST) - in_hand;
    let refusal: &[u8] = match () {
        () if coins > has(scene, bank) => b"You don't have enough in the bank for that!\n\r",
        () if coins <= 0 => b"Go away, you bother me.\n\r",
        () if may_carry_more && coins <= fits => {
            scene.tell(who, b"Thank you.\n\r");
            moves(scene, bank, hand, coins);
            return tell_balance(scene, who);
        }
        () => b"You can not possibly carry any more coins!  Make a deposit.\n\r",
    };
    scene.tell(who, refusal);
}

fn tell_balance(scene: &mut impl Scene, who: CharacterId) {
    let balance = has(scene, Purse::Bank(who));
    scene.tell(who, format!("Your balance is {balance}.\n\r").as_bytes());
}

fn has(scene: &impl Scene, purse: Purse) -> i64 {
    scene.world().gold_in(purse).unwrap_or_default()
}

/// Whoever calls this has asked whether there are so many, and room for them.
fn moves(scene: &mut impl Scene, from: Purse, to: Purse, coins: i64) {
    let coins = u32::try_from(coins).expect("more than none, and not more than a purse holds");
    let paid = scene.world_mut().pay(from, to, coins);
    paid.expect("they are there, and it fits");
}
