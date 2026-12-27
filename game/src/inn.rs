//! How somebody leaves the game with their things in an inn: `OfferChar` and `SPECIAL(receptionist)`
//! in recept.c. What it costs is in [`rent`].

use rules::position::Position;

use crate::commands::CommandNumber;
use crate::player::saving::{IN_THE_GAME, Kept, Saving, here, keep_lodged};
use crate::random::{Chances, Random};
use crate::rent::{self, MOST_THINGS, Offer, Rates};
use crate::socials::Acting;
use crate::spells::together;
use crate::telling::{Act, Phrase, To};
use crate::world::flags::{ItemFlags, MonsterFlags};
use crate::world::live::money::Purse;
use crate::world::live::player::Player;
use crate::world::live::{Character, CharacterId, Item, Lodged};

const RENT: u16 = 92;
const OFFER: u16 = 93;
const CHECK_IN: u16 = 484;

/// What a receptionist does by themselves, now and then.
const IDLY: [u16; 65] = [
    23, 24, 36, 105, 106, 109, 111, 142, 147, 264, 265, 266, 267, 268, 269, 270, 271, 272, 273,
    274, 275, 276, 277, 278, 279, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292,
    293, 294, 295, 296, 297, 298, 299, 300, 301, 302, 303, 304, 305, 306, 307, 308, 309, 310, 311,
    312, 313, 314, 315, 316, 317, 318, 319,
];

/// The text for long-term storage names the price so many times. What is taken is the price once.
const LONG_TERM: i64 = 2;

/// Why somebody gets no room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoRoom {
    TooDear,
    TooMuch,
}

/// What a receptionist needs besides telling, the world and the files of players.
pub trait Scene: Saving + Acting {
    /// Whether they sell or buy what is up for auction now.
    fn is_at_auction(&self, who: CharacterId) -> bool;
    /// What of theirs waits for a pulse of its own ends: `spevent_remove_all_char`. A test may look at when.
    fn ends_timers(&mut self, who: CharacterId)
    where
        Self: Sized,
    {
        together::all_ends(self, who);
    }
    /// They are in their file, and out of the game with all that they have: `extract_char`.
    fn leaves(&mut self, who: CharacterId, kept: Kept);
}

/// Somebody has typed a command where a receptionist is. Whether that was for them.
pub fn command(
    scene: &mut impl Scene,
    receptionist: CharacterId,
    who: CharacterId,
    command: CommandNumber,
) -> bool {
    if ![RENT, OFFER, CHECK_IN].contains(&command.0) {
        return false;
    }
    let world = scene.world();
    let Some(is) = world.character(who) else {
        return false;
    };
    let (is_player, is_it) = (
        is.player().is_some(),
        is.traits().flags.has(MonsterFlags::IT),
    );
    let sleeps = |is: &Character| {
        let position = is.life().position().known();
        position.is_some_and(|position| position <= Position::Sleeping)
    };
    if world.character(receptionist).is_some_and(sleeps) {
        let text = "$e isn't able to talk to you...";
        scene.act(&Act::new(text, receptionist).towards(who), To::Other);
        return true;
    }
    if !is_player {
        let text = "$n says, 'I don't deal with monsters!'";
        scene.act(&Act::new(text, receptionist), To::Room);
        return true;
    }
    if scene.is_at_auction(who) {
        let text = "Wait till you have sold/bought the item on auction.\n\r";
        scene.tell(who, text);
        return true;
    }
    match command.0 {
        RENT if is_it => scene.tell(who, "You can not rent now!  Tag someone first!\n\r"),
        CHECK_IN if is_it => scene.tell(who, "You can not check in now!  Tag someone first!\n\r"),
        RENT => rents(scene, receptionist, who),
        CHECK_IN => checks_in(scene, receptionist, who),
        _ => {
            // What comes of it is only for them.
            let _ = offers(scene, receptionist, who);
            let text = "$N gives $n an offer.";
            scene.act(&Act::new(text, who).towards(receptionist), To::Room);
        }
    }
    true
}

/// Nobody asks a receptionist for anything. Whether they did something.
pub fn idles(scene: &mut (impl Acting + Chances), receptionist: CharacterId) -> bool {
    if scene.random().number(0, 30) != 0 {
        return false;
    }
    let last = IDLY.len() as i32 - 1;
    let which = scene.random().number(0, last) as usize;
    scene.acts_out(receptionist, CommandNumber(IDLY[which]), b"");
    true
}

/// The receptionist goes through all that somebody has and tells them what it costs, and the inn keeps
/// that in mind: `OfferChar`. A god who has not enough gold pays nothing.
fn offers(
    scene: &mut impl Scene,
    receptionist: CharacterId,
    who: CharacterId,
) -> Result<Offer, NoRoom> {
    let world = scene.world();
    let rates = here(world, who).map_or(Rates::NOTHING, Rates::of);
    for kept in world.to_keep(who) {
        if !kept.is_kept {
            let text = "$n tells you 'I refuse storing $p'";
            let refuses = Act::new(text, receptionist).towards(who);
            scene.act(&refuses.with(kept.item), To::Other);
        } else if let Some(item) = scene.world().item(kept.item) {
            let line = line(item, rates);
            scene.tell(who, &line);
        }
    }

    let world = scene.world();
    let mut offer = rent::offer(world, who, rates);
    let without_asking = Rates::of(IN_THE_GAME).asks(world, who).into();
    let has = [Purse::Hand(who), Purse::Bank(who)].map(|purse| world.gold_in(purse));
    let has: i64 = has.into_iter().flatten().sum();
    let is_god = world.player_of(who).is_some_and(Player::is_god);
    scene.world_mut().is_asked_for(who, offer.rent());

    let percent = [rates.normal, rates.limited].map(i64::from);
    let text = Phrase::from("$n tells you 'Rent is now at ");
    let text = and(text, percent[0], "% for regular items, ");
    tells(
        scene,
        receptionist,
        who,
        and(text, percent[1], "% for limited items!'"),
    );
    let text = Phrase::from("$n tells you 'It will cost you ");
    let text = and(text, offer.price, " coins per day'\n$n tells you 'or ");
    let long = " to checkin for long-term storage'\n$n tells you 'or ";
    let text = and(text, offer.price * LONG_TERM, long);
    let text = and(text, without_asking, " coins to autorent per day'");
    tells(scene, receptionist, who, text);
    if offer.price > has {
        if !is_god {
            let text = "$n tells you 'Which I can see you can't afford'";
            tells(scene, receptionist, who, text.into());
            return Err(NoRoom::TooDear);
        }
        let text = "$n tells you 'Well, since you're a God, I guess it's okay'";
        tells(scene, receptionist, who, text.into());
        offer.price = 0;
    }
    if offer.things > MOST_THINGS {
        let text = Phrase::from("$n tells you 'Sorry, but I can't store more than ");
        let text = and(text, MOST_THINGS as i64, " items. You currently have ");
        tells(
            scene,
            receptionist,
            who,
            and(text, offer.things as i64, "."),
        );
        return Err(NoRoom::TooMuch);
    }
    Ok(offer)
}

/// `                        a lamp : 7 coins/day`
fn line(item: &Item, rates: Rates) -> Vec<u8> {
    let name = item.short_description.as_bytes();
    let mut line = vec![b' '; 30_usize.saturating_sub(name.len())];
    line.extend(name);
    line.extend(format!(" : {} coins/day", rates.price(item)).bytes());
    if item.flags.has(ItemFlags::RARE) {
        line.extend(b"    (limited item)");
    }
    line.extend(b"\n\r");
    line
}

fn and(text: Phrase, number: i64, then: &'static str) -> Phrase {
    text.words(number.to_string().as_bytes()).then(then)
}

fn tells(scene: &mut impl Scene, receptionist: CharacterId, who: CharacterId, text: Phrase) {
    scene.act(&Act::new(text, receptionist).towards(who), To::Other);
}

fn rents(scene: &mut impl Scene, receptionist: CharacterId, who: CharacterId) {
    const LAST: &str = "\n\n\rThrough this portal lies the real world.\n\r\
        You come when you can, you leave when you must.\n\r\
        Such is the endless game of life.\n\r\
        \x20                    - Unknown\n\r\n\r";
    if offers(scene, receptionist, who).is_ok() {
        let lodged = scene.world_mut().rents(who);
        goes_to_bed(scene, receptionist, who, lodged, Some(LAST));
    }
}

/// They pay once, for as long as they stay away.
fn checks_in(scene: &mut impl Scene, receptionist: CharacterId, who: CharacterId) {
    let Ok(offer) = offers(scene, receptionist, who) else {
        return;
    };
    // Whoever has it in the bank has it not here.
    let price = u32::try_from(offer.price).ok();
    let paid = price.and_then(|price| scene.world_mut().checks_in(who, price).ok());
    let Some(lodged) = paid else {
        let text = "$n tells you 'You can't afford long-term rent now.'";
        return tells(scene, receptionist, who, text.into());
    };
    let text = "$n tells you 'You will be put into long-term rent now.'";
    tells(scene, receptionist, who, text.into());
    goes_to_bed(scene, receptionist, who, lodged, None);
}

/// They leave the game, and read this last. What a save does not keep stays in the room. If they cannot be
/// saved they stay, and have paid nothing.
fn goes_to_bed(
    scene: &mut impl Scene,
    receptionist: CharacterId,
    who: CharacterId,
    lodged: Lodged,
    last: Option<&str>,
) {
    scene.ends_timers(who);
    let Some(kept) = keep_lodged(scene, lodged) else {
        let text = "!!! SAVE FAILED !!! You get no room, and pay nothing.\n\r";
        return scene.tell(who, text);
    };
    let text = "$n stores your stuff in the safe, and helps you into your chamber.";
    tells(scene, receptionist, who, text.into());
    let text = "$n helps $N into $S private chamber.";
    scene.act(&Act::new(text, receptionist).towards(who), To::Room);
    scene.world_mut().leaves_behind(who);
    if let Some(last) = last {
        scene.tell(who, last);
    }
    scene.leaves(who, kept);
}
