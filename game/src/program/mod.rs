//! The two languages in which builders have programmed monsters, items, rooms and zones.
//!
//! [`Programs::read`] makes trees of the texts that [`crate::world::template`] has loaded, and
//! says what is wrong in them, with file and line. Whatever happens in the game calls the
//! [`Programs`] by the function for it, such as [`Programs::greet`]. They ask the rest of the game
//! by way of a [`World`].
//!
//! Most programs are in the newer language: functions with variables ([`Script`], `mobprog2.c`).
//! Many monsters still have those of the older one, which are lists of commands ([`OldProgram`],
//! `mobprog.c`).
//!
//! # What a program holds
//!
//! Whatever a program does can start other programs, and can make anybody leave, also whoever the
//! program belongs to. So nothing here holds a character or an item but by a handle, and each time
//! that one is used, the world is asked whether they are still there. If not, they are nobody.
//!
//! # Programs without an end
//!
//! A program can call itself, wait for something that never comes, or say what another one answers,
//! which says what this one answers. So [`MOST_PROGRAMS`] is how many can run inside each other,
//! [`MOST_LEVELS`] how many of their parts can, and [`MOST_STEPS`] how much the first of them and
//! all that it starts can do. Past that they end, and the log has it. No shipped program comes near:
//! in 16 generated scenes or more for each owner of programs, they came to 5 programs inside each
//! other, to 14 levels and to 67 steps.
//!
//! All are counted in one place, in the [`Programs`] themselves, for both languages together. So
//! there are no two of the same [`Programs`], which would each have a limit of their own:
//!
//! ```compile_fail,E0277
//! # use game::program::Programs;
//! fn another(programs: &Programs) -> Programs {
//!     Programs::clone(programs)
//! }
//! ```

mod builtin;
mod calls;
pub mod deeds;
mod head;
mod look;
mod memory;
pub mod old;
#[cfg(kani)]
mod proofs;
mod run;
mod running;
mod script;
mod text;
mod trigger;
mod world;
mod wrong;

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::world::number::{self, MonsterNumber, RoomNumber, ZoneNumber};
use crate::world::template;
pub(crate) use crate::world::variables as value;
use old::OldTrees;
use running::Running;

pub use builtin::{Block, Builtin};
pub use head::Trigger;
pub use memory::{CommandLine, Memory};
pub use old::{Act, OldProgram, OldPrograms, Target};
pub use running::Level;
pub use script::{Function, Literal, MOST_ARGUMENTS, Parameter, Script};
pub(crate) use text::is_number;
pub use trigger::{Handled, OfZone};
pub use value::{Assignment, Bits, Kind, LONGEST_TEXT, Mismatch, OPERATORS, Operator, Text, Value};
pub use world::{
    ActIn, ActingIn, Being, CharacterFlags, CharacterNumber, CharacterText, DIRECTIONS,
    Description, Entry, From, ItemFlags, ItemNumber, ItemText, NOWHERE, Origin, Owner, OwnerHere,
    OwnerIn, PLACES_TO_WEAR, Pile, Time, ValueHere, ValueIn, Variables, VariablesIn, World,
};
pub use wrong::{Problem, Wrong};

/// How many programs can run inside each other, with the functions that they call.
pub const MOST_PROGRAMS: u32 = 40;
/// How many parts of programs can be inside each other, in all programs that run together: the lines
/// between two braces, a value in parentheses, among arguments or behind an operator, and a command
/// ([`Programs::room_for_a_command`]). Each takes room on the stack. No function is read any deeper
/// than this either.
pub const MOST_LEVELS: u32 = 100;
/// How many steps a program can do, and all that it starts: a line, a round of a `While` and a
/// command are one each.
pub const MOST_STEPS: u32 = 100_000;

/// All programs of the game.
#[derive(Debug, Default)]
pub struct Programs {
    old: OldTrees,
    running: Running,
    pub monsters: Scripts<MonsterNumber>,
    pub items: Scripts<number::ItemNumber>,
    pub rooms: Scripts<RoomNumber>,
    pub zones: Scripts<ZoneNumber>,
}

type Scripts<Number> = BTreeMap<Number, Arc<Script>>;

/// What is wrong in the files, in either language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub old: Vec<old::Problem>,
    pub new: Vec<Problem>,
}

/// The two refusals a god receives directly. What happens when reading a
/// file is told instead to the log and the gods who asked to read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotReread {
    Running,
    NoNumberOrName,
}

/// The installed programs. A reader can keep a snapshot during a command.
/// A snapshot cannot replace the functions that the next command runs.
pub struct Current(Rc<Programs>);

impl Current {
    pub fn at_start(texts: &template::Programs) -> (Current, Problems) {
        let (programs, problems) = Programs::read(texts);
        (Current(Rc::new(programs)), problems)
    }

    pub fn snapshot(&self) -> Rc<Programs> {
        Rc::clone(&self.0)
    }

    /// Change the programs between turns. For each new script the listing
    /// and the executable functions with their constants change together.
    /// The older language, live variables and memories of acts stay in place.
    pub fn reread(
        &mut self,
        world: &mut crate::world::live::World,
        file: template::ProgramFile<'_>,
        files: impl FnOnce() -> template::Files,
    ) -> Result<Vec<Vec<u8>>, CannotReread> {
        let current = &mut self.0;
        let between = current.running.between(|| {
            let owners = template::Owners {
                monsters: world.monster_kinds(),
                items: world.item_kinds(),
                rooms: &|number| world.find_room(number).is_some(),
                zones: world.zones(),
            };
            let (texts, log) = owners.reread(file, files, &mut Script::read_definitions())?;
            if texts == template::Programs::default() {
                return Some((None, log));
            }
            let mut next = current.with(&texts);
            world.changes_programs(texts);
            next.rooms
                .retain(|number, _| world.programs().rooms.contains_key(number));
            Some((Some(Rc::new(next)), log))
        });
        let (next, log) = between
            .ok_or(CannotReread::Running)?
            .ok_or(CannotReread::NoNumberOrName)?;
        if let Some(next) = next {
            *current = next;
        }
        Ok(log)
    }
}

impl Programs {
    /// Reads all programs. What is wrong with one is no reason to leave it out: it does what it
    /// did in the C++ server.
    pub fn read(texts: &template::Programs) -> (Programs, Problems) {
        let mut problems = Problems::default();
        let old = old::read_all(&texts.old, &mut problems.old);
        let new = &mut problems.new;
        let programs = Programs {
            running: Running::default(),
            old,
            monsters: read_all(&texts.monsters, new),
            items: read_all(&texts.items, new),
            rooms: read_all(&texts.rooms, new),
            zones: read_all(&texts.zones, new),
        };
        (programs, problems)
    }

    /// These, but others for the monsters, items, rooms and zones that `texts` is about. None of them
    /// runs yet.
    pub fn with(&self, texts: &template::Programs) -> Programs {
        fn both<N: Copy + Ord, P: Clone>(
            these: &BTreeMap<N, P>,
            others: BTreeMap<N, P>,
        ) -> BTreeMap<N, P> {
            let mut all = these.clone();
            all.extend(others);
            all
        }
        let (others, _) = Programs::read(texts);
        Programs {
            running: Running::default(),
            old: both(&self.old, others.old),
            monsters: both(&self.monsters, others.monsters),
            items: both(&self.items, others.items),
            rooms: both(&self.rooms, others.rooms),
            zones: both(&self.zones, others.zones),
        }
    }

    /// Whoever carries out a command, of a program or of a player, keeps this until that is done.
    /// Without one, the command is left out, and the log has it: too much is inside each other
    /// already.
    pub fn room_for_a_command<W: World + ?Sized>(
        &self,
        world: &mut W,
        line: &CommandLine<'_>,
    ) -> Option<Level<'_>> {
        let level = self
            .running
            .commands(matches!(line, CommandLine::Expanded(_)));
        if level.is_none() {
            report(world, Entry::Wrong(&Wrong::TooManyLevels));
        }
        level
    }

    /// Those in the older language.
    pub fn old(&self) -> OldPrograms<'_> {
        OldPrograms {
            all: &self.old,
            running: &self.running,
        }
    }

    /// Every script, with a word for what it belongs to and the number of that.
    pub fn scripts(&self) -> impl Iterator<Item = (&'static str, i64, &Script)> {
        let monsters = self
            .monsters
            .iter()
            .map(|(n, script)| ("monster", n.0.into(), &**script));
        let items = self
            .items
            .iter()
            .map(|(n, script)| ("item", n.0.into(), &**script));
        let rooms = self
            .rooms
            .iter()
            .map(|(n, script)| ("room", n.0, &**script));
        let zones = self
            .zones
            .iter()
            .map(|(n, script)| ("zone", n.0.into(), &**script));
        monsters.chain(items).chain(rooms).chain(zones)
    }
}

/// What the interpreter reports before a function starts.
fn report<W: World + ?Sized>(world: &mut W, entry: Entry<'_>) {
    let nobody = From {
        origin: None,
        actor: None,
        function: None,
        line: 0,
    };
    world.log(&nobody, entry);
}

fn read_all<N: Copy + Ord>(
    texts: &BTreeMap<N, template::Script>,
    problems: &mut Vec<Problem>,
) -> Scripts<N> {
    let read = |(number, text): (&N, &template::Script)| {
        let (script, wrong) = Script::read(text);
        problems.extend(wrong);
        (*number, Arc::new(script))
    };
    texts.iter().map(read).collect()
}
