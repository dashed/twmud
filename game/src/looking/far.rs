//! Looking around for people, further than the next door: `do_scan` and `do_farlook`.

use super::Eyes;
use crate::commands::without_space;
use crate::find::Wanted;
use crate::find::far::{Distance, in_sight, rooms_ahead};
use crate::movement::heading;
use crate::sight::{View, can_see};
use crate::telling::{Act, Connections, Phrase, Telling, To};
use crate::world::live::{CharacterId, RoomId};
use crate::world::number::Direction;

/// How far somebody is, from the next room on.
const FAR: [&str; 6] = [
    "immediately",
    "nearby",
    "a little ways",
    "a ways",
    "a long ways",
    "quite far",
];

/// The same for `farlook`, which has other words.
const SPOTTED: [&str; 6] = ["Immediately", "Nearby", "A ways", "A ways", "Far", "Far"];

/// Everybody in sight from here in this direction, or in all of them. Gives for how many pulses whoever
/// does it gets no other command (`WAIT_STATE`).
pub fn scan(game: &mut impl Eyes, who: CharacterId, argument: &[u8]) -> u8 {
    let Some(here) = game.world().room_of(who) else {
        return 0;
    };
    let way = way(argument);
    let around = way.map_or("all around", heading);
    let act = Phrase::from("$n peers intently ").then(around).then(".");
    game.act(&Act::new(act, who), To::Room);
    game.tell(who, &format!("You peer intently {around}, and see :\n\r"));

    let mut seen = Vec::new();
    list(game, who, here, "right here\n\r", &mut seen);
    let ways = Direction::ALL.into_iter();
    for way in ways.filter(|one| way.is_none_or(|way| way == *one)) {
        let rooms = rooms_ahead(game.world(), here, way);
        for (far, room) in FAR.into_iter().zip(rooms) {
            let place = format!("{far} {}\n\r", heading(way));
            list(game, who, room, &place, &mut seen);
        }
    }
    match seen.is_empty() {
        true => game.tell(who, "Absolutely no-one anywhere\n\r"),
        false => game.tell(who, &seen),
    }
    if way.is_some() { 1 } else { 3 }
}

/// The first direction that begins with the first word.
fn way(argument: &[u8]) -> Option<Direction> {
    let spaces = argument.iter().take_while(|byte| **byte == b' ').count();
    let words = argument[spaces..].iter();
    // The server takes a letter with an accent for a number below 0, and so for no letter.
    let word: Vec<u8> = words
        .take_while(|byte| (b' ' + 1..0x80).contains(*byte))
        .map(u8::to_ascii_lowercase)
        .collect();
    let begins = |way: &Direction| way.name().as_bytes().starts_with(&word);
    Direction::ALL
        .into_iter()
        .find(|way| !word.is_empty() && begins(way))
}

/// A line for each other person in the room whom they see.
fn list(view: &impl View, who: CharacterId, room: RoomId, place: &str, seen: &mut Vec<u8>) {
    let world = view.world();
    for other in world.people(room) {
        let Some(is) = world.character(other) else {
            continue;
        };
        if other != who && can_see(view, who, other) {
            let name = is.about().short_description.as_bytes();
            seen.resize(seen.len() + 30_usize.saturating_sub(name.len()), b' ');
            seen.extend_from_slice(name);
            seen.extend_from_slice(b" : ");
            seen.extend_from_slice(place.as_bytes());
        }
    }
}

/// Where somebody of this name is, whom they see from here.
pub fn far_look(game: &mut impl Connections, who: CharacterId, argument: &[u8]) {
    let wanted = Wanted::read(without_space(argument));
    let spotted = in_sight(game, who, wanted);
    let Some((there, is)) =
        spotted.and_then(|one| Some((one.there, game.world().character(one.who)?)))
    else {
        let text = "You peer around, but can't find anyone of that description.\n\r";
        return game.tell(who, text);
    };
    let place = match there {
        Distance::Here => "Right here".to_owned(),
        Distance::Ahead { way, between } => {
            let far = SPOTTED.get(between).copied().unwrap_or_default();
            format!("{far} {}", heading(way))
        }
    };
    let name = is.about().short_description.as_bytes();
    let text = [place.as_bytes(), b", you spot ", name, b".\n\r"].concat();
    game.tell(who, &text);
}
