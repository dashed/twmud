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
//! in 16 generated scenes for each owner of programs, they came to 4 programs inside each other, to
//! LEVELS levels and to 65 steps.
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
pub mod old;
mod run;
mod running;
mod script;
mod text;
mod trigger;
mod value;
mod world;
mod wrong;

pub use builtin::{Block, Builtin};
pub use old::{Act, OldProgram, OldPrograms, SpellKind};
pub use script::{Function, Literal, MOST_ARGUMENTS, Parameter, Script};
pub use text::is_named;
pub use trigger::{Handled, Line, OfZone, Problems, Programs, Trigger};
pub use value::{Assignment, Bits, Kind, LONGEST_TEXT, Mismatch, OPERATORS, Operator, Text, Value};
pub use world::{
    ActIn, Being, CharacterFlags, CharacterNumber, CharacterText, DIRECTIONS, Description, Entry,
    From, ItemFlags, ItemNumber, ItemText, NOWHERE, Owner, PLACES_TO_WEAR, Pile, Time, ValueIn,
    Variables, VariablesIn, World,
};
pub use wrong::{Problem, Wrong};

/// How many programs can run inside each other, with the functions that they call.
pub const MOST_PROGRAMS: u32 = 40;
/// How many parts of programs can be inside each other, in all programs that run together: the lines
/// between two braces, and a value in parentheses, among arguments or behind an operator. Each takes
/// room on the stack. No function is read any deeper than this either.
pub const MOST_LEVELS: u32 = 100;
/// How many steps a program can do, and all that it starts: a line, a round of a `While` and a
/// command are one each.
pub const MOST_STEPS: u32 = 100_000;
