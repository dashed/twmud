//! `load`: a god brings a monster or an item into the world, by the number of its kind or by its name.
//! `do_make` in act.wizard.c. And `duplicate`, which brings more like a monster that is there: `do_dup`.
//!
//! Rooms and texts that are read again from their files, players who are brought without a link, and items
//! with a property that the god picks are not ported: [`NotYet`].

use super::listings::place;
use super::places::is_a_monster;
use super::through::has;
use super::whom::trust;
use crate::commands::{Group, begins, first_that_counts, halves, number, whole};
use crate::find::{self, People, Wanted};
use crate::movement::come_into;
use crate::newcomers::{self, Making};
use crate::telling::{Act, Telling, To};
use crate::world::live::{Character, CharacterId, Count, Place, World};
use crate::world::number::{ItemNumber, MonsterNumber};
use crate::world::trust::{GREAT_GOD, LORD};
use crate::zones::Sweeps;

/// What was asked for is not ported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotYet;

/// A god has to have been given [`Group::Oload`] for these, whether they may be loaded or not: a board,
/// a sword that dances, what quests are about.
fn is_special(number: ItemNumber) -> bool {
    matches!(
        number.0,
        3095 | 4126..=4145 | 15831 | 22050 | 24000..=24010 | 29000
    )
}

/// `load mobile`, `load object` and the like. In a shape and in a borrowed monster a god does nothing
/// by it.
pub fn load(
    game: &mut (impl Making + Sweeps),
    who: CharacterId,
    argument: &[u8],
) -> Result<(), NotYet> {
    let world = game.world();
    if is_a_monster(world, who) {
        return Ok(());
    }
    let (what, rest) = first_that_counts(argument);
    let (how, behind) = first_that_counts(rest);
    let has_all = has(world, who, Group::Oload);
    // Only an item can have a property, but this is asked first.
    if how == b"random" && !behind.is_empty() {
        if has_all {
            return Err(NotYet);
        }
        game.tell(who, "You just don't have the skills quite yet.\n\r");
        return Ok(());
    }
    let is_exact = how == b"full" && !behind.is_empty() && has_all;
    let word = whole(if is_exact { behind } else { rest });
    let is = |whole: &str| begins(&what, whole);
    if is("mobile") {
        monster(game, who, word);
    } else if is("object") {
        item(game, who, word, is_exact);
    } else if is("room") {
        return Err(NotYet);
    } else if is("file") {
        if trust(world, who) >= LORD {
            return Err(NotYet);
        }
        game.tell(who, "Sorry, you cannot do this.\n\r");
    } else if is("player") {
        if has(world, who, Group::Pload) {
            return Err(NotYet);
        }
        game.tell(who, "You want a player loaded, go log him in...\n\r");
    } else {
        let usage = usage(world, who);
        game.tell(who, &usage);
    }
    Ok(())
}

fn monster(game: &mut (impl Making + Sweeps), who: CharacterId, word: &[u8]) {
    let kinds = game.world().monster_kinds();
    let place = place(kinds, word, MonsterNumber, |kind| kind.name.as_bytes());
    let kind = place.and_then(|place| kinds.iter().nth(place));
    let Some(number) = kind.map(|kind| kind.number) else {
        return game.tell(who, "There is no such monster.\n\r");
    };
    let Ok(one) = newcomers::monster(number, &mut game.parts()) else {
        return game.tell(who, "Internal Errors Occured\n\r");
    };
    if let Some(room) = game.world().room_of(who) {
        // It stays nowhere if nobody can come here.
        let _ = come_into(game, one, room);
    }
    let act = |text| Act::new(text, who).towards(one);
    game.act(&act("$n has summoned $N from the ether!"), To::Room);
    game.act(&act("You load $N."), To::Actor);
}

/// It is just as its file has it, or a little different.
fn item(game: &mut impl Making, who: CharacterId, word: &[u8], is_exact: bool) {
    let world = game.world();
    let kinds = world.item_kinds();
    let place = place(kinds, word, ItemNumber, |kind| kind.name.as_bytes());
    let kind = place.and_then(|place| kinds.iter().nth(place));
    let Some(number) = kind.map(|kind| kind.number) else {
        return game.tell(who, "There is no such object.\n\r");
    };
    if !has(world, who, Group::Oload) {
        if is_special(number) {
            return game.tell(who, "*cackle*  Your not a TACO!\n\r");
        }
        if !world.item_count(number).is_some_and(Count::has_room) {
            let text = "It takes REAL power to make non-loading items\n\r";
            return game.tell(who, text);
        }
    }
    let (hand, parts) = (Place::Carried(who), &mut game.parts());
    let made = match is_exact {
        true => newcomers::exact_item(number, hand, parts),
        false => newcomers::item(number, hand, parts),
    };
    let Ok(item) = made else {
        return game.tell(who, "Internal Errors Occured.\n\r");
    };
    let act = |text| Act::new(text, who).with(item);
    game.act(&act("$n grabs $p from nothingness!"), To::Room);
    game.act(&act("You now have $p."), To::Actor);
}

/// What there is to load, as far as they may.
fn usage(world: &World, who: CharacterId) -> String {
    let own = trust(world, who);
    let lines = [
        (true, "Usage: load (object|mobile) (number|name)\n\r"),
        (true, "       load room start [end [filename]]\n\r"),
        (
            own > LORD,
            "       load object random (number|name) randomload\n\r",
        ),
        (own > GREAT_GOD, "       load file <filename>\n\r"),
        (
            has(world, who, Group::Pload),
            "       load player <player_name>\n\r",
        ),
    ];
    let lines = lines.into_iter().filter(|(may, _)| *may);
    lines.map(|(_, line)| line).collect()
}

/// More than so many come of nobody at once.
const MOST_COPIES: i32 = 50;

/// `duplicate NAME [NUMBER]`: so many more like this monster, wherever it is, come to the god.
pub fn duplicate(game: &mut (impl Making + Sweeps), who: CharacterId, argument: &[u8]) {
    let (name, behind) = halves(argument);
    // One, if it begins with something else.
    let copies = Some(behind).filter(|behind| behind.first().is_some_and(u8::is_ascii_digit));
    let copies = copies.and_then(number).unwrap_or(1).min(MOST_COPIES);
    if argument.is_empty() {
        return game.tell(who, "Syntax: dup <mob> <number of copies>\n");
    }
    let Some(like) = find::person(game, who, Wanted::read(name), People::World) else {
        return game.tell(who, "Can't find a mob by that name in the world\n\r");
    };
    let is_player = |is: &Character| is.is_player();
    if game.world().character(like).is_none_or(is_player) {
        return game.tell(who, "No mobile by that name in the world\n\r");
    }
    for _ in 0..copies {
        let Some(copy) = newcomers::monster_like(like, &mut game.parts()) else {
            return game.tell(who, "Internal Errors Occured\n\r");
        };
        if let Some(room) = game.world().room_of(who) {
            // It stays nowhere if nobody can come here.
            let _ = come_into(game, copy, room);
        }
    }
    game.tell(who, "Copies made.\n\r");
}
