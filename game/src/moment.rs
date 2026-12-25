//! Who is in the game at this moment, as a value that is gone when the moment is.
//!
//! Whoever keeps a character or an item keeps its handle, which finds what it was made for or
//! nothing. What is left to forget is to ask, after somebody was struck, or has done something that
//! started who knows what. So whatever needs somebody who is there takes a [`Here`], which only the
//! question gives. It is good for one [`Moment`]:
//!
//! ```
//! use game::moment::{Holds, Moment};
//! fn twice<W: Holds<u32>>(world: &W, moment: &mut Moment, who: u32) {
//!     let _strikes = moment.last(world, who);
//!     // They may be gone since.
//!     let Some(here) = moment.here(world, who) else { return };
//!     assert_eq!(here.id(), who);
//! }
//! ```
//!
//! Something that can make anybody leave takes a [`Last`], which is only there when the moment is
//! over. Nobody of that moment can be used behind it:
//!
//! ```compile_fail,E0502
//! use game::moment::{Holds, Moment};
//! fn once<W: Holds<u32>>(world: &W, moment: &mut Moment, who: u32) {
//!     let Some(here) = moment.here(world, who) else { return };
//!     let _strikes = moment.last(world, who);
//!     assert_eq!(here.id(), who);
//! }
//! ```
//!
//! # For a part of the game that does one thing after the other
//!
//! - It has one [`Moment`], beside the world that it changes, and hands both on to whatever it calls
//!   that can make somebody leave.
//! - Between two things that it does it keeps handles: [`Here::id`].
//! - A function that needs somebody, and cannot make anybody leave, takes a [`Here`]. One that can
//!   takes a [`Last`].

use std::marker::PhantomData;

use crate::world::live::{CharacterId, ItemId, World};

/// Whatever knows whether somebody or something is in the game: the world.
pub trait Holds<T> {
    fn holds(&self, id: T) -> bool;
}

impl Holds<CharacterId> for World {
    fn holds(&self, id: CharacterId) -> bool {
        self.character(id).is_some()
    }
}

impl Holds<ItemId> for World {
    fn holds(&self, id: ItemId) -> bool {
        self.item(id).is_some()
    }
}

/// As long as nobody can leave. It ends with each [`Moment::last`].
#[derive(Debug)]
pub struct Moment(());

/// Somebody or something that is in the game at this moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here<'moment, T> {
    id: T,
    moment: PhantomData<&'moment Moment>,
}

/// Somebody who is in the game, for one thing that can make anybody leave.
#[derive(Debug)]
pub struct Last<'moment, T> {
    id: T,
    moment: PhantomData<&'moment mut Moment>,
}

impl Moment {
    /// There is one at a time: whoever begins it has asked for nobody yet.
    #[expect(dead_code, reason = "the programs are the first to begin one")]
    pub(crate) fn begins() -> Moment {
        Moment(())
    }

    /// None if they are gone.
    pub fn here<T: Copy>(&self, world: &(impl Holds<T> + ?Sized), id: T) -> Option<Here<'_, T>> {
        world.holds(id).then_some(Here {
            id,
            moment: PhantomData,
        })
    }

    /// The same, and this moment is over.
    pub fn last<T: Copy>(
        &mut self,
        world: &(impl Holds<T> + ?Sized),
        id: T,
    ) -> Option<Last<'_, T>> {
        world.holds(id).then_some(Last {
            id,
            moment: PhantomData,
        })
    }
}

impl<T: Copy> Here<'_, T> {
    /// To keep, or to compare.
    pub fn id(self) -> T {
        self.id
    }
}

impl<T: Copy> Last<'_, T> {
    pub fn id(self) -> T {
        self.id
    }
}
