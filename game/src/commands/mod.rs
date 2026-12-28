//! From a line to a command: what it means, who gets it first, and whether the character may.
//!
//! The C++ server does all of this in one function, `command_interpreter` in `interpreter.c`,
//! which players' lines, forced and scripted commands all go through. Here it is three questions
//! with an answer each:
//!
//! - What does the line mean? [`Typing`] makes lines of what a player sends, [`Words`] takes one
//!   apart, one of the player's [`Aliases`](crate::world::live::Aliases) may stand for another, and
//!   [`Command::find`] looks the word up.
//! - May this character do it now? [`Actor::may_use`].
//! - Who gets it first? [`interpret`], which asks everybody in the order of the C++ server and
//!   runs the handler only if nobody took the line.
//!
//! `spec/commands.spock` proves the order of that last part for any number of those who are asked,
//! and `spec/command_table.spock` what a word selects in a table of any length.

mod actor;
mod dispatch;
mod line;
mod programs;
mod table;
mod typing;

use crate::world::live::{CharacterId, World};

pub(crate) use crate::world::template::{is_space, number as scan_number};
pub use actor::{Actor, Refusal, Rights, Watched};
pub use dispatch::{
    Audience, Call, Hearers, Holder, Log, Outcome, Scene, Speaker, Taker, answer, ask_specials,
    interpret,
};
pub use line::{Words, first_that_counts, says_nothing, whole};
pub(crate) use line::{
    auto_number, begins, halves, long_number, number, only_a_number, whole_number, without_blanks,
    without_sign,
};
pub use programs::{Argument, MOST_WORDS, starts_at};
pub use table::{Command, CommandNumber, Group, Groups, Handler, Needs};
pub(crate) use typing::is_line_end;
pub use typing::{LONGEST_LINE, Typed, TypedLine, Typing, Whose};

/// A command group of the player in their own body. An assumed shape has none.
pub(crate) fn has(world: &World, who: CharacterId, group: Group) -> bool {
    let player = world.character(who).and_then(|is| is.player());
    player.is_some_and(|player| Groups(player.rank.god.commands.into()).has(group))
}

/// What somebody types at the altar of a clan, and before the emperor.
pub(crate) const BOW: CommandNumber = CommandNumber::of("bow");
/// The dump and the storeroom both hear a drop.
pub(crate) const DROP: CommandNumber = CommandNumber::of("drop");
/// The ring and the storeroom hear get. Take has its own command number.
pub(crate) const GET: CommandNumber = CommandNumber::of("get");
/// An item offered to somebody in the room.
pub(crate) const GIVE: CommandNumber = CommandNumber::of("give");

/// What the character is told when nobody took the line and no command begins with its word, or
/// one does that is not for them.
pub const UNKNOWN: &str = "Wanna try typing that again?\n\r";
/// To whoever is frozen, for an empty line too.
pub const FROZEN: &str = "You can't do anything, you are frozen from head to toe!\n\r";
/// When an alias and what was typed after it are too long together.
pub const ALIAS_TOO_LONG: &str = "alias expansion overflowed internal buffer\n\r";
/// To somebody whose command betrays where they hide, and to those in the room who see them, for
/// `act`.
pub const BETRAYED: [&str; 2] = [
    "Your actions reveal you from hiding.",
    "You notice $n as $s actions reveal $m from hiding.",
];
