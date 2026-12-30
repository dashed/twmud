//! What was read of a player's file, and what may go into it.
//!
//! [`savefile`] knows the format: it makes a [`Save`] of the bytes of a file, and bytes of a [`Save`].
//! This is the one door to it. [`read`] gives a [`Reading`], which does not let go of the save without
//! what was lost of the file, and only a [`Writable`] can become the next one, once the world has counted
//! it ([`player::ToWrite`](crate::player::ToWrite)). Clippy refuses
//! both functions of [`savefile`] everywhere else: see `clippy.toml`.
//!
//! No file is opened here.

mod digest;
mod install;
mod reading;
mod writable;

pub(crate) use digest::Digest;
pub(crate) use install::Route;
pub use install::{FileName, InFile, Installed, Why};
pub(crate) use reading::inspect;
pub use reading::{Reading, read};
pub use savefile::record;
pub use savefile::{Alias, Aliases, Character, Effect, Effects, Item, Skill, Skills};
pub use savefile::{At, Change, Damage, Note, Problem, Section};
pub use savefile::{Bounded, LongText, Private, ShortText, Unfit};
pub use savefile::{Corpse, NotWhole, read_corpse, write_corpse};
pub use savefile::{Holder, ItemIndex, Items, NotAdded};
pub use savefile::{LONGEST, Save, TooLong, VERSION};
pub use savefile::{read_item, write_item};
pub use writable::Writable;
