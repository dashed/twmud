//! The two languages in which builders have programmed monsters, items, rooms and zones.
//!
//! [`Programs::read`] makes trees of the texts that [`crate::world::template`] has loaded, and
//! says what is wrong in them, with file and line. Nothing here runs them yet.
//!
//! Most programs are in the newer language: functions with variables ([`Script`], `mobprog2.c`).
//! Many monsters still have those of the older one, which are lists of commands ([`OldProgram`],
//! `mobprog.c`).

mod builtin;
mod head;
pub mod old;
mod script;
mod text;
mod value;
mod world;
mod wrong;

use std::collections::BTreeMap;

use crate::world::number::{self, MonsterNumber, RoomNumber, ZoneNumber};
use crate::world::template;
use old::OldTrees;

pub use builtin::{Block, Builtin};
pub use head::Trigger;
pub use old::OldProgram;
pub use script::{Function, Literal, MOST_ARGUMENTS, Parameter, Script};
pub use value::{Assignment, Bits, Kind, LONGEST_TEXT, Mismatch, OPERATORS, Operator, Text, Value};
pub use world::{CharacterNumber, ItemNumber};
pub use wrong::{Problem, Wrong};

/// How many parts of a program can be inside each other: the lines between two braces, and a value
/// in parentheses, among arguments or behind an operator. The C++ server has the same limit for all
/// programs that run together (patch 0209), as each takes room on the stack. So it never comes to
/// what is further inside, and here it is wrong. The deepest shipped function has 8.
pub const MOST_LEVELS: u32 = 100;

/// All programs of the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Programs {
    old: OldTrees,
    pub monsters: BTreeMap<MonsterNumber, Script>,
    pub items: BTreeMap<number::ItemNumber, Script>,
    pub rooms: BTreeMap<RoomNumber, Script>,
    pub zones: BTreeMap<ZoneNumber, Script>,
}

/// What is wrong in the files, in either language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub old: Vec<old::Problem>,
    pub new: Vec<Problem>,
}

impl Programs {
    /// Reads all programs. What is wrong with one is no reason to leave it out: it does what it
    /// did in the C++ server.
    pub fn read(texts: &template::Programs) -> (Programs, Problems) {
        let mut problems = Problems::default();
        let old = old::read_all(&texts.old, &mut problems.old);
        let new = &mut problems.new;
        let programs = Programs {
            old,
            monsters: read_all(&texts.monsters, new),
            items: read_all(&texts.items, new),
            rooms: read_all(&texts.rooms, new),
            zones: read_all(&texts.zones, new),
        };
        (programs, problems)
    }

    /// Those in the older language, the last in a file first.
    pub fn old(&self) -> impl Iterator<Item = (MonsterNumber, &OldProgram)> {
        let programs = self.old.iter();
        programs.flat_map(|(monster, programs)| programs.iter().map(|program| (*monster, program)))
    }

    /// Every script, with a word for what it belongs to and the number of that.
    pub fn scripts(&self) -> impl Iterator<Item = (&'static str, i64, &Script)> {
        let monsters = self
            .monsters
            .iter()
            .map(|(n, script)| ("monster", n.0.into(), script));
        let items = self
            .items
            .iter()
            .map(|(n, script)| ("item", n.0.into(), script));
        let rooms = self.rooms.iter().map(|(n, script)| ("room", n.0, script));
        let zones = self
            .zones
            .iter()
            .map(|(n, script)| ("zone", n.0.into(), script));
        monsters.chain(items).chain(rooms).chain(zones)
    }
}

fn read_all<N: Copy + Ord>(
    texts: &BTreeMap<N, template::Script>,
    problems: &mut Vec<Problem>,
) -> BTreeMap<N, Script> {
    let read = |(number, text): (&N, &template::Script)| {
        let (script, wrong) = Script::read(text);
        problems.extend(wrong);
        (*number, script)
    };
    texts.iter().map(read).collect()
}
