//! The languages in which builders have programmed monsters, items, rooms and zones.
//!
//! [`Programs::read`] makes trees of the texts that [`crate::world::template`] has loaded, and
//! says what is wrong in them, with file and line. Nothing here runs them yet.
//!
//! Only the older language is here so far: lists of commands, which many monsters have
//! ([`OldProgram`], `mobprog.c`).

pub mod old;
mod text;
mod world;

use crate::world::number::MonsterNumber;
use crate::world::template;
use old::OldTrees;

pub use old::OldProgram;
pub use world::{CharacterNumber, ItemNumber};

/// How many ifs can be inside each other. The C++ server has the same limit for all programs that
/// run together (patch 0209), as each takes room on the stack. So it never comes to what is further
/// inside, and here it is wrong.
pub const MOST_LEVELS: u32 = 100;

/// All programs of the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Programs {
    old: OldTrees,
}

/// What is wrong in the files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub old: Vec<old::Problem>,
}

impl Programs {
    /// Reads all programs. What is wrong with one is no reason to leave it out: it does what it
    /// did in the C++ server.
    pub fn read(texts: &template::Programs) -> (Programs, Problems) {
        let mut problems = Problems::default();
        let old = old::read_all(&texts.old, &mut problems.old);
        (Programs { old }, problems)
    }

    /// Those in the older language, the last in a file first.
    pub fn old(&self) -> impl Iterator<Item = (MonsterNumber, &OldProgram)> {
        let programs = self.old.iter();
        programs.flat_map(|(monster, programs)| programs.iter().map(|program| (*monster, program)))
    }
}
