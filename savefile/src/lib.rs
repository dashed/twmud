//! The file that a player's character is saved in: [`read`] makes a [`Save`] of its bytes, and
//! [`write`] makes the bytes of the next one. No file is opened here, and nothing here knows the
//! game: what the numbers do to a character is another question, and so is who may write over a file.
//! `game::save` answers that one for the server, and `tw::saves` for `tw`. Nobody else uses this.
//!
//! # The format
//!
//! It is version 33, which `write_player`, `putobjects` and `putaliases` in `db.player.c` write.
//! Numbers have 8, 16 or 32 bits, their lowest byte first. A short text has a byte for its length
//! before it, and a long one too, or a byte 255 and then a length of 16 bits.
//!
//! | Part | What it has |
//! |---|---|
//! | header | the number `0x1badc0de`, the version, and where the three others begin |
//! | character | [`Character`], without what effects and worn items add |
//! | items | how many, and then each with a number of its own, the place where it is worn or the number of the item that it is in: [`Items`] |
//! | aliases | how many, and then a word and a line for each: [`Aliases`] |
//!
//! [`record`] has every field in its place, once for the reader and the writer.
//!
//! The C++ server can still read the versions 0 to 32, and writes none of them. No save that came
//! with the game is of one, and `tw` takes them for damaged. So [`read`] refuses them and says
//! which version it is. Such a file stays as it is, for whoever has one.
//!
//! # What can be written
//!
//! Every [`Save`], and what is written of it is read as the same again. This has rules, such as that
//! no text has a 0 in it. The types own them, here and nowhere else: the fields that they are about
//! are private, and each function that makes a part keeps them. [`write`] has only one thing left to
//! refuse, a save of more than [`LONGEST`] bytes. All of this is proved, for every save:
//! `proofs/Claims/Save.lean` has the rules and the theorems in plain words.
//!
//! Who may write a save over the last one is not decided here, but by `game::save::Writable`, and by
//! `tw::saves::Whole` while no server runs.
//!
//! # Damaged files
//!
//! What the C++ server refuses is refused here too, as [`Damage`], which says where it is. What
//! the C++ server takes, and then writes back otherwise, is read in the same way, and each such
//! place has a [`Note`]. Without any, the same save written again is the same file.
//!
//! The largest counts that a file can have do no harm: a text, a list and the whole file are read
//! only as far as there are bytes, and only what a [`Save`] can hold is kept.
//!
//! | What the file says | What both servers do |
//! |---|---|
//! | less than 0 tongues, or a part that begins below 0 or after the end | refuse it |
//! | more bytes, in a text or a list, than are left | refuse it |
//! | another number of tongues than 21 | keep the first 20, and write 21 |
//! | more than 490 skills | read them all, and keep the first 490 |
//! | 32,768 items or more | take the number for one below 0, and read none |
//! | more than 20 aliases | read and keep the first 20 |
//! | more than 4,095 bytes in a long text | keep the first 4,095, and go on after the text |

#![expect(
    clippy::disallowed_methods,
    reason = "the reader looks at what the writer makes"
)]

mod alone;
mod corpse;
mod items;
pub mod mail;
mod note;
mod pass;
#[cfg(kani)]
mod proofs;
mod read;
pub mod record;
pub mod slot;
mod text;
mod whole;
mod write;

pub use alone::{read_item, write_item};
pub use corpse::{Corpse, NotWhole, read_corpse, write_corpse};
pub use items::{Holder, InOrder, ItemIndex, Items, NotAdded};
pub use note::{At, Change, Damage, Note, Problem, Section};
pub use read::read;
pub use record::{Alias, Aliases, Character, Effect, Effects, Item, Skill, Skills};
pub use slot::Slot;
pub use text::{Bounded, LongText, Private, ShortText, Unfit};
pub use whole::{Begun, Broken, CutAt, CutOff, Seen, cut_off, inspect, read_whole};
pub use write::{TooLong, write};

use pass::{Part, Pass, fields, record, then};

/// The most bytes that a save can have. Those of the game have a few thousand.
pub const LONGEST: usize = 16 << 20;

const MAGIC: u32 = 0x1bad_c0de;
/// The one that is read and written.
pub const VERSION: i32 = 33;

/// Everything that is kept of a player while they are not in the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Save {
    pub character: Character,
    pub items: Items,
    pub aliases: Aliases,
}

record! {
    struct Header {
        pub magic: u32,
        pub version: i32,
        /// Where the other parts begin, in bytes from the beginning of the file.
        pub character: i32,
        pub items: i32,
        pub aliases: i32,
    }
}

impl Header {
    fn new(character: i32, items: i32, aliases: i32) -> Header {
        Header {
            magic: MAGIC,
            version: VERSION,
            character,
            items,
            aliases,
        }
    }
}
