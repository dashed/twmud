//! Where somebody or something is, and who plays where: `do_where`.

use std::io::Write;

use super::TRUST_LORD;
use crate::commands::without_space;
use crate::find::unseen::{number_of, real_names};
use crate::find::{Wanted, first_letters, is_named, whole_number};
use crate::sight::{can_see, can_see_item, trust};
use crate::telling::{Pages, Telling, name};
use crate::world::live::{CharacterId, ItemId, Kind, Place, RoomId, World};
use crate::world::number::ItemNumber;

/// What somebody asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asks<'a> {
    /// All things of a kind: `where 3022`.
    Kind(i32),
    /// The nth with this name, or all of them.
    Named { name: &'a [u8], nth: Option<i32> },
}

impl Asks<'_> {
    /// Only a word that begins with a digit has a number. 0 is none.
    fn read(word: &[u8]) -> Asks<'_> {
        let digits = word.iter().take_while(|byte| byte.is_ascii_digit()).count();
        let number = |digits: usize| whole_number(&word[..digits]).filter(|number| *number != 0);
        let all = Asks::Named {
            name: word,
            nth: None,
        };
        if digits == 0 {
            return all;
        }
        if !word.contains(&b'.') {
            return number(digits).map_or(all, Asks::Kind);
        }
        let name = Wanted::read(word).name();
        let nth = match word.len() - name.len() {
            // Nothing is behind the dot.
            0 => Some(1),
            // As far as the dot.
            before => number(before - 1),
        };
        Asks::Named { name, nth }
    }
}

/// A mortal finds out where one in the same zone is. A god learns that of everybody and everything, and
/// who plays where.
pub fn whereabouts(game: &mut impl Pages, who: CharacterId, argument: &[u8]) {
    let Some(is) = game.world().character(who) else {
        return;
    };
    let rank = game.world().rank(who);
    let is_god = rank.trust != 0;
    let word = without_space(argument);
    let text = if !word.is_empty() {
        match Asks::read(word) {
            Asks::Kind(kind) if trust(is, &rank) >= TRUST_LORD => of_kind(game, who, kind),
            Asks::Kind(_) => Vec::new(),
            Asks::Named { name, nth } => named(game, who, name, nth),
        }
    } else if is_god {
        all_who_play(game, trust(is, &rank))
    } else {
        return game.tell(who, "Only gods can perform this action!\n\r");
    };
    if text.is_empty() {
        return game.tell(who, "Couldn't find any such thing.\n\r");
    }
    game.page(who, &text);
}

/// All who play, but gods who do not want to be seen by this one. One in another body is always there.
fn all_who_play(game: &impl Pages, trust: i32) -> Vec<u8> {
    let world = game.world();
    let mut text = b"Players:\n\r--------\n\r".to_vec();
    for body in game.playing() {
        let Some(room) = world.room_of(body) else {
            continue;
        };
        let is_own = world.who_is(body) == body;
        if is_own && trust < game.world().rank(body).unseen_below {
            continue;
        }
        padded(&mut text, real_names(world, body), 20);
        let (room, number) = room_and_number(world, Some(room));
        text.extend([b" - ", room, b" ", &number].concat());
        if !is_own {
            let body = first_letters(world.name_of(body).unwrap_or_default());
            text.extend([b" In body of ", body].concat());
        }
        text.extend(b"\n\r");
    }
    text
}

/// Everything of a kind. What is of no kind is of the same as a number that no kind has.
fn of_kind(game: &impl Pages, who: CharacterId, number: i32) -> Vec<u8> {
    let world = game.world();
    let kind = |number| world.item_kinds().place(number);
    let kind_wanted = kind(ItemNumber(number));
    let mut text = Vec::new();
    for (item, is) in world.items() {
        if kind(is.number()) == kind_wanted {
            thing(game, who, item, &mut text);
        }
    }
    text
}

/// The people and then the things with this name whom and which they see. If only one is wanted, a
/// thing is followed by whatever it is in, as far as that goes.
fn named(game: &impl Pages, who: CharacterId, name: &[u8], nth: Option<i32>) -> Vec<u8> {
    let world = game.world();
    let zone_of = |who| Some(world.room(world.room_of(who)?)?.zone);
    let is_god = game.world().rank(who).trust != 0;
    let mut text = Vec::new();
    // How many there are up to now, or how many are left up to the one.
    let mut count = nth.unwrap_or(0);
    // Whether this one is told of. All of them have a number in front.
    let mut counts = |text: &mut Vec<u8>| {
        if nth.is_some() {
            count = count.wrapping_sub(1);
            return count == 0;
        }
        count += 1;
        let _ = write!(text, "[{count:2}] ");
        true
    };
    for (other, _) in world.characters() {
        let is_near = is_god || zone_of(other) == zone_of(who);
        if world.room_of(other).is_none()
            || !is_near
            || !is_named(name, real_names(world, other))
            || !can_see(game, who, other)
        {
            continue;
        }
        if counts(&mut text) {
            person(game, who, other, &mut text);
            if nth.is_some() {
                break;
            }
        }
        // A mortal learns of the first one only.
        if !is_god {
            break;
        }
    }
    if !is_god {
        return text;
    }
    for (item, is) in world.items() {
        let means = is_named(name, is.name.as_bytes());
        if !means || !can_see_item(game, who, item) || !counts(&mut text) {
            continue;
        }
        thing(game, who, item, &mut text);
        if nth.is_some() {
            around(game, who, item, &mut text);
            break;
        }
    }
    text
}

/// `do_where_person`
fn person(game: &impl Pages, who: CharacterId, other: CharacterId, text: &mut Vec<u8>) {
    let world = game.world();
    let (room, number) = room_and_number(world, world.room_of(other));
    let is_god = game.world().rank(who).trust != 0;
    let number = if is_god { &number[..] } else { b"" };
    padded(text, name(game, other, who), 30);
    text.extend([b"- ", room, b" ", number, b"\n\r"].concat());
}

/// `do_where_object`
fn thing(game: &impl Pages, who: CharacterId, item: ItemId, text: &mut Vec<u8>) {
    let world = game.world();
    let (Some(is), Some(place)) = (world.item(item), world.place(item)) else {
        return;
    };
    let there = match place {
        Place::Room(room) => {
            let (room, number) = room_and_number(world, Some(room));
            [room, b" ", &number].concat()
        }
        Place::Carried(by) => [b"carried by ", &numbered(game, who, by)[..]].concat(),
        Place::Worn(by, _) => [b"equipped by ", &numbered(game, who, by)[..]].concat(),
        Place::Inside(outer) => {
            let outer = world.item(outer);
            let outer = outer.map_or(&b""[..], |is| is.short_description.as_bytes());
            [b"in ", outer].concat()
        }
    };
    padded(text, is.short_description.as_bytes(), 30);
    text.extend([b"- ", &there[..], b"\n\r"].concat());
}

/// Who has the item, or what it is in, and what that is in.
fn around(game: &impl Pages, who: CharacterId, item: ItemId, text: &mut Vec<u8>) {
    let mut inner = item;
    // Nothing is in itself, so this ends.
    while let Some(place) = game.world().place(inner) {
        match place {
            Place::Room(_) => return,
            Place::Carried(by) | Place::Worn(by, _) => return person(game, who, by, text),
            Place::Inside(outer) => {
                thing(game, who, outer, text);
                inner = outer;
            }
        }
    }
}

/// What a god types to mean this monster, or what others call them: `numbered_person`.
fn numbered(game: &impl Pages, who: CharacterId, other: CharacterId) -> Vec<u8> {
    let world = game.world();
    let is_monster = |other| {
        world
            .character(other)
            .is_some_and(|is| is.kind() != Kind::Player)
    };
    if !is_monster(other) || game.world().rank(who).trust == 0 {
        return name(game, other, who).to_vec();
    }
    let mut text = format!("{}.", number_of(world, other).unwrap_or(0)).into_bytes();
    text.extend_from_slice(first_letters(real_names(world, other)));
    text
}

/// What a room is called, and its number as gods read it.
fn room_and_number(world: &World, room: Option<RoomId>) -> (&[u8], Vec<u8>) {
    let room = room.and_then(|room| world.room(room));
    let number = room.map_or(-1, |room| room.number().0);
    let name = room.map_or(&b"Nowhere"[..], |room| room.name.as_bytes());
    (name, format!("[{number}]").into_bytes())
}

/// In a column that has so many letters at least.
fn padded(text: &mut Vec<u8>, word: &[u8], width: usize) {
    text.extend(word);
    text.resize(text.len() + width.saturating_sub(word.len()), b' ');
}
