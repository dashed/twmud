//! The first save of a character that somebody has made at the login: what `nanny` in interpreter.c
//! has filled in by then, and `SaveChar` writes down.

use crate::calendar::UnixTime;
use crate::save::record::{Abilities, Body, Character, Conditions, Levels, Names, Points, Times};
use crate::save::{LongText, Private, Save, ShortText, Writable};
use crate::session::{Newcomer, Room};

/// Nobody has any armor, and less of the number is more of it.
const NO_ARMOR: i16 = 200;

/// Whoever has this has never played: they have no level, and get all that a beginner has as they
/// come into the game for the first time.
pub fn first(made: &Newcomer, host: &[u8], now: UnixTime) -> Writable {
    let [
        strength,
        intelligence,
        wisdom,
        dexterity,
        constitution,
        charisma,
    ] = made.scores.map(|score| score as i8);
    let name = LongText::cut(made.name.as_bytes()).0;
    let seconds = now.0 as i32;
    let character = Character {
        names: Names {
            short_description: name.clone(),
            name,
            ..Names::default()
        },
        password: Private(ShortText::cut(made.hash.as_bytes()).0),
        times: Times {
            birth: made.born.0 as i32,
            // It counts from the time that is saved, which is none yet.
            played: seconds,
            logon: seconds,
        },
        room: Room::AUTO_SAVED.0 as i32,
        body: Body {
            weight: made.weight as u8,
            height: made.height as u8,
            sex: if made.female { 2 } else { 1 },
        },
        classes: made.classes.0,
        levels: Levels::default(),
        race: made.race.number as i16,
        abilities: Abilities {
            strength,
            more_strength: made.more_strength as i8,
            intelligence,
            wisdom,
            dexterity,
            constitution,
            charisma,
        },
        points: Points {
            armor: NO_ARMOR,
            gold: made.gold,
            ..Points::default()
        },
        alignment: made.alignment,
        conditions: Conditions::default(),
        host: Private(ShortText::cut(host).0),
        ..Character::default()
    };
    Writable::of_the_world(Save {
        character,
        ..Save::default()
    })
}
