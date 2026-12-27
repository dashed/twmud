//! Following a name. The first room reached decides which of several is meant.

use super::AS_FAR_AS_IT_GETS;
use crate::class::{Class, Classes};
use crate::commands::whole;
use crate::effects::race;
use crate::find::{Wanted, is_named, unseen};
use crate::pulse::ROUND;
use crate::skills::Skill;
use crate::spells::working::is_under;
use crate::telling::{Act, Line, Stage, Telling, To};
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

/// The track command works even for somebody without the skill. A monster
/// without a skill list gets ten instead of the zero a beginner has.
struct Tracker {
    classes: Classes,
    known: Option<u8>,
    level: u8,
    race: i16,
    god: bool,
    minor: bool,
    major: bool,
}

impl Tracker {
    fn range(&self) -> Range {
        // A spell replaces what class and race give. Minor comes first.
        let level = i32::from(self.level);
        let rooms = if self.god {
            AS_FAR_AS_IT_GETS
        } else if self.minor {
            level * 50
        } else if self.major {
            level * 100
        } else {
            by_race(self.by_class(), self.race)
        };
        // MIN_GLOB_TRACK_LEV also applies to a young god.
        through_doors(rooms, level >= 31 || self.minor || self.major)
    }

    fn by_class(&self) -> i32 {
        let n = i32::from(self.known.unwrap_or(10));
        let Classes { set, levels } = self.classes;
        if set.has(Class::Thief) {
            n * 3
        } else if set.has(Class::Ranger) {
            n * 10
        } else if set.has(Class::Warrior) {
            n * 2
        } else if set.has(Class::Mage) {
            n + i32::from(levels.of(Class::Mage))
        } else if set.has(Class::Druid) {
            n + i32::from(levels.of(Class::Druid))
        } else {
            n
        }
    }
}

enum Pursuit {
    Hunt,
    Track,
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

/// do_hunt. The skill has already been asked for.
pub(crate) fn seek(game: &mut impl Tracking, who: CharacterId, argument: &[u8]) -> Option<Traces> {
    traces(game, who, argument, Pursuit::Hunt)
}

/// do_track. Even when they name nobody they kneel, in sight of the room.
pub fn kneel(game: &mut impl Tracking, who: CharacterId, argument: &[u8]) {
    let said = "$n kneels upon one knee and looks for traces of $s quarry.";
    game.act(&Act::new(said, who).hidden(), To::Room);
    game.tell(
        who,
        "You kneel upon one knee and look for traces of your quarry.\n\r",
    );
    if let Some(traces) = traces(game, who, argument, Pursuit::Track) {
        traces.report(game);
        game.world_mut().holds_back(who, ROUND * 3 / 5);
    }
}

/// A name that nobody has leaves an old trail alone. Darkness ends it only for Hunt.
fn traces(
    game: &mut impl Tracking,
    who: CharacterId,
    argument: &[u8],
    command: Pursuit,
) -> Option<Traces> {
    let name = typed(argument);
    let world = game.world();
    if unseen::person(world, Wanted::read(name)).is_none() {
        game.tell(who, NO_TRACE);
        return None;
    }
    let here = world.room_of(who)?;
    if !game.light(here).shows_items() {
        match command {
            Pursuit::Hunt => {
                super::end(game.world_mut(), who, super::End::Trail);
                game.tell(who, "It's too dark in here to track...\n\r");
            }
            Pursuit::Track => game.tell(who, "It's much too dark in here to track...\n\r"),
        }
        return None;
    }
    let classes = world.classes_of(who)?;
    let actor = world.character(who)?;
    let race = actor.traits().race;
    let god = world.rank(who).trust.is_god();
    let range = match command {
        Pursuit::Hunt => hunting(classes.levels.of(Class::Ranger), race, god),
        Pursuit::Track => Tracker {
            classes,
            race,
            god,
            level: actor.life().level(),
            known: if world.can_know(who) {
                world.skill_of(who, Skill::Track)
            } else {
                None
            },
            minor: is_under(world, who, Skill::MinorTrack),
            major: is_under(world, who, Skill::MajorTrack),
        }
        .range(),
    };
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

/// The shortest route a god asks for. Only an initial dot looks outside the
/// zone. Then the entire name has to match, even in the case of each letter.
pub fn path(game: &mut impl Tracking, who: CharacterId, argument: &[u8]) {
    const NO_PATH: &str = "can't find 'em\n\r";
    let name = typed(argument);
    if name.is_empty() {
        return game.tell(who, "find path to who?\n\r");
    }
    let Some(here) = game.world().room_of(who) else {
        return;
    };
    let exact = name.strip_prefix(b".");
    let range = through_doors(200, exact.is_some());
    let path = trail::search(
        game,
        |s| s.world(),
        here,
        range,
        |s, room| {
            let Some(full) = exact else {
                return named(s, room, name);
            };
            // full_name_in_room checks only the name, even for one the zone conceals.
            let world = s.world();
            world
                .people(room)
                .find(|whom| world.name_of(*whom) == Some(full))
                .map(Quarry::Somebody)
        },
    );
    if game.world().room_of(who).is_none() {
        return;
    }
    let Some(path) = path else {
        return game.tell(who, NO_PATH);
    };
    let Quarry::Somebody(whom) = path.goal().quarry else {
        return;
    };
    let Some(one) = game.world().character(whom) else {
        return game.tell(who, NO_PATH);
    };
    let title = [
        b"shortest route to " as &[u8],
        one.about().short_description.as_bytes(),
        b"\n\r",
    ]
    .concat();
    let mut letters = Vec::new();
    for go in path.directions() {
        // Each digit and the line end are formatted separately by cprintf.
        game.tell(who, Line::Colored(&[b'0' + go.number()]));
        letters.push(go.name().as_bytes()[0]);
    }
    letters.extend_from_slice(b"\n\r");
    game.tell(who, Line::Colored(b"\n"));
    game.tell(who, title.get(..255).unwrap_or(&title));
    game.tell(who, &letters);
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    fn tracking_obeys_the_first_class_and_the_first_spell() {
        use crate::class::{ClassSet, Levels};
        let set: u16 = kani::any();
        let levels: [u8; 11] = kani::any();
        let tracker = Tracker {
            level: kani::any(),
            known: kani::any(),
            classes: Classes {
                set: ClassSet(set),
                levels: Levels(levels),
            },
            race: kani::any(),
            god: kani::any(),
            minor: kani::any(),
            major: kani::any(),
        };
        let range = tracker.range();
        let spell = tracker.minor || tracker.major;
        assert!(range.ways.closed_doors);
        assert!(range.ways.other_zones == (spell || tracker.level > 30));
        let base = u16::from(tracker.known.unwrap_or(10));
        // Original class bits and the precedence of the checks in skills.c.
        let by_class = match set {
            x if x & 8 != 0 => base * 3,
            x if x & 128 != 0 => base * 10,
            x if x & 4 != 0 => base * 2,
            x if x & 1 != 0 => base + u16::from(levels[0]),
            x if x & 32 != 0 => base + u16::from(levels[5]),
            _ => base,
        };
        let rooms = match tracker.race {
            _ if tracker.god => 10_000,
            _ if spell => u16::from(tracker.level) * if tracker.minor { 50 } else { 100 },
            1 => 2 * by_class,
            6 | 7 => 2 * by_class + by_class / 2,
            26 => 10_000,
            _ => by_class,
        };
        assert_eq!(range.rooms, i32::from(rooms));
        kani::cover!(
            tracker.god && !range.ways.other_zones,
            "a god below level 31"
        );
        kani::cover!(
            tracker.minor && tracker.major && rooms == 1500,
            "both spells"
        );
        kani::cover!(
            set == 136 && tracker.race == 6 && rooms == 7,
            "a Felis thief and ranger"
        );
        kani::cover!(
            tracker.known.is_none() && set == 0 && !spell && rooms == 10,
            "a monster without skills"
        );
    }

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
