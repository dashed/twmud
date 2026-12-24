//! Players between their save and the [`World`](crate::world::live::World): [`enter`] brings the
//! character of a [`Writable`](crate::save::Writable) save into the world with all that they own,
//! [`save`] writes down what a save keeps of somebody who plays, and [`leave`] does that and takes
//! them out of the world. What is written comes from here only.
//!
//! A save has the numbers of a character without what their race, their effects and the items that
//! they wear add. So has the world: see [`effects`](crate::effects). That leaves for a login the
//! rules that cut a value, and the order in which effects and items come. A login turns both lists
//! round, as in the C++ server.
//!
//! Where a rule changed a value on the way, [`enter`] says so in an [`Adjustment`]. The server only
//! wrote some of them into its log.

mod enter;
mod item;
mod leave;

pub use enter::{Adjustment, AnotherName, Entered, Lore, SkillLore, enter};
pub use leave::{CannotSave, Departed, Saved, leave, save};
