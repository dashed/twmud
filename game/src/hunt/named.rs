//! Following a name. The first room reached decides which of several is meant.

use super::AS_FAR_AS_IT_GETS;
use crate::class::Class;
use crate::commands::whole;
use crate::effects::race;
use crate::find::{Wanted, is_named, unseen};
use crate::telling::{Stage, Telling};
use crate::world::live::trail::{self, Quarry, Range, Ways};
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::Direction;

/// The zone has a say each time somebody there answers to the name.
pub trait Tracking: Stage {
    /// A program may also do things to them, or take them out of the game.
    fn keeps_from_hunters(&mut self, whom: CharacterId) -> bool;
}

/// The whole argument, as far as the server takes it into name[256].
fn typed(argument: &[u8]) -> &[u8] {
    let name = whole(argument);
    name.get(..255).unwrap_or(name)
}

/// How far they are able to look by race. A fraction of a room is lost.
fn by_race(rooms: i32, race: i16) -> i32 {
    match race {
        race::CANIS | race::FELIS => rooms * 5 / 2,
        race::ELF => rooms * 2,
        race::UNDERWORLD => AS_FAR_AS_IT_GETS,
        _ => rooms,
    }
}

fn through_doors(rooms: i32, other_zones: bool) -> Range {
    Range {
        rooms,
        ways: Ways {
            closed_doors: true,
            other_zones,
        },
    }
}

/// The skill called track is used by the command hunt, even by a bard.
fn hunting(level: u8, race: i16, god: bool) -> Range {
    let rooms = if god {
        AS_FAR_AS_IT_GETS
    } else {
        by_race(i32::from(level) * 10, race)
    };
    through_doors(rooms, true)
}

/// As in named_char_in_room, the program is asked before the flag. Keep no
/// borrowed names or places across a program, and check where they are again.
fn named(game: &mut impl Tracking, room: RoomId, name: &[u8]) -> Option<Quarry> {
    let answers = |world: &World, who| {
        world.room_of(who) == Some(room)
            && world
                .name_of(who)
                .is_some_and(|words| is_named(name, words))
    };
    let candidates: Vec<_> = game.world().people(room).collect();
    candidates
        .into_iter()
        .find(|who| {
            answers(game.world(), *who)
                && !game.keeps_from_hunters(*who)
                && game.world().room_of(*who).is_some()
                && trail::trackable(game.world(), *who)
        })
        .map(Quarry::Somebody)
}

/// Only somebody who has really looked for a trail must wait, even if they found none.
#[must_use]
pub(crate) struct Traces {
    who: CharacterId,
    way: Option<Direction>,
}

const NO_TRACE: &str = "You are unable to find traces of one.\n\r";

impl Traces {
    pub(crate) fn report(self, game: &mut impl Stage) {
        let Some(way) = self.way else {
            return game.tell(self.who, NO_TRACE);
        };
        let text = format!("You see traces of your quarry to the {}\n\r", way.name());
        game.tell(self.who, &text);
    }
}

/// do_hunt. A name that nobody has leaves an old trail alone. Darkness ends it.
pub(crate) fn seek(game: &mut impl Tracking, who: CharacterId, argument: &[u8]) -> Option<Traces> {
    let name = typed(argument);
    let world = game.world();
    if unseen::person(world, Wanted::read(name)).is_none() {
        game.tell(who, NO_TRACE);
        return None;
    }
    let here = world.room_of(who)?;
    if !game.light(here).shows_items() {
        game.world_mut().stops_hunting(who);
        game.tell(who, "It's too dark in here to track...\n\r");
        return None;
    }
    let classes = world.classes_of(who)?;
    let race = world.character(who)?.traits().race;
    let range = hunting(
        classes.levels.of(Class::Ranger),
        race,
        world.rank(who).trust.is_god(),
    );
    let trail = trail::search(
        game,
        |s| s.world(),
        here,
        range,
        |s, room| named(s, room, name),
    );
    game.world().room_of(who)?;
    let way = game.world_mut().follows_trail(who, trail);
    Some(Traces { who, way })
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    fn hunting_counts_only_levels_as_a_ranger() {
        let (level, race, god) = (kani::any(), kani::any(), kani::any());
        let range = hunting(level, race, god);
        kani::cover!(range.rooms == 0, "a bard without a ranger level");
        kani::cover!(level == 5 && range.rooms == 125, "a young Canis or Felis");
        kani::cover!(!god && range.rooms == 10_000, "as far as a god");
        assert!(range.ways.closed_doors && range.ways.other_zones);
        let rooms = match race {
            _ if god || race == 26 => 10_000,
            1 => i32::from(level) * 20,
            6 | 7 => i32::from(level) * 25,
            _ => i32::from(level) * 10,
        };
        assert_eq!(range.rooms, rooms);
    }
}
