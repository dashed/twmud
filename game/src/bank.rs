//! The bank: `SPECIAL(bank)` in spec_rooms.c. Whoever stands in its room puts gold there, takes some out
//! and asks for their balance.
//!
//! How much it holds for somebody follows from their level: [`most_for`]. Every coin goes from the
//! hand to the bank or back by [`World::pay`](crate::world::live::World::pay), and nothing here makes
//! or ends one.

use crate::commands::{CommandNumber, number};
use crate::gold::{MOST_IN_HAND, may_give_who_has};
use crate::random::Random;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::PlayerFlags;
use crate::world::live::CharacterId;
use crate::world::live::money::{MOST, Purse};
use crate::world::number::MonsterNumber;

const DEPOSIT: u16 = 219;
const WITHDRAW: u16 = 220;
const BALANCE: u16 = 221;

/// What the bank needs besides telling and the world.
pub trait Scene: Stage {
    /// A player of this level is wanted, and one more of those who hunt them may come into the world:
    /// `launch_hunter`.
    fn sends_a_hunter(&mut self, level: u8);
    /// Write down what the player has: `SaveChar`.
    fn saves(&mut self, who: CharacterId);
}

/// Who hunts a player of this level: the first up to their level. Nobody hunts a god.
const HUNTERS: [(u8, MonsterNumber); 6] = [
    (10, MonsterNumber(12_010)),
    (20, MonsterNumber(12_011)),
    (30, MonsterNumber(12_012)),
    (40, MonsterNumber(12_013)),
    (49, MonsterNumber(12_014)),
    (50, MonsterNumber(10_760)),
];

pub fn hunter(level: u8) -> Option<MonsterNumber> {
    let hunter = HUNTERS.iter().find(|(up_to, _)| level <= *up_to);
    hunter.map(|(_, kind)| *kind)
}

/// The most that the bank holds for somebody of this level.
pub fn most_for(level: u8) -> i64 {
    i64::from(level) * 1_800_000
}

/// Somebody has typed a command in the bank, and this behind it. Whether the bank takes it. It does
/// not take the wish of somebody who has too much in hand, so that they read of that, and then what
/// everybody reads who wants to take gold out anywhere else.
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
        WITHDRAW => return withdraw(scene, who, coins),
        _ => tell_balance(scene, who),
    }
    true
}

/// `check_convict`
fn is_known(scene: &mut impl Scene, who: CharacterId, level: u8) {
    if scene.random().number(1, 100) < 10 {
        scene.sends_a_hunter(level);
    }
    let to_them = "The teller looks pointedly between you and a poster on the wall.";
    scene.act(&Act::new(to_them, who).hidden(), To::Actor);
    let to_all = "The teller looks pointedly between $n and a poster on the wall.";
    scene.act(&Act::new(to_all, who).hidden(), To::Room);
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
            return scene.saves(who);
        }
    };
    scene.tell(who, refusal);
}

/// Whether the bank takes the command: see [`command`].
fn withdraw(scene: &mut impl Scene, who: CharacterId, coins: i64) -> bool {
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
            tell_balance(scene, who);
            return true;
        }
        () => {
            let text = b"You can not possibly carry any more coins!  Make a deposit.\n\r";
            scene.tell(who, text);
            return false;
        }
    };
    scene.tell(who, refusal);
    true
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
