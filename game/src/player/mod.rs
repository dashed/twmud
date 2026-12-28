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
//! How many there are of a kind of item decides whether a zone makes more of it. The items of somebody
//! who plays count in the world, and those in the save of somebody who does not count there:
//! [`enter`] and [`leave`] see to it, and [`away`] is for what happens to a save meanwhile. Only from
//! here comes a [`ToWrite`], without which no file is written.
//!
//! Where a rule changed a value on the way, [`enter`] says so in an [`Adjustment`]. The server only
//! wrote some of them into its log.

mod account;
pub mod away;
mod enter;
mod equipment;
mod first;
pub(crate) mod item;
mod leave;
pub mod readings;
pub mod renaming;
pub mod saving;

pub(crate) use crate::world::trust::MOST_TRUST;
pub(crate) use account::level;
pub use account::{account, at_menu, reader, standing};
pub use away::{NotInstalled, ToWrite};
pub use enter::{Adjustment, Entered, as_if_here, brought, enter, reading_notice, warnings};
pub use first::first;
pub use item::equipment_notices;
pub(crate) use leave::pack;
pub use leave::{CannotSave, NotPacked, Saved, save, standing_of};
