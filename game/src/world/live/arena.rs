//! Things that come and go, and the handles by which the rest of the game holds them.
//!
//! The C++ server holds a pointer, and when a monster or an item goes away it walks through all
//! others to clear those that point to it (`extract_char` in handler.c). One that it forgets
//! points to whatever is in that memory next. Here a handle is a number that is given once.
//!
//! The rules are those of [`rules::handles`], which are proved for any number of things. This
//! gives them types: the handle of a character is none of an item.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use rules::handles::{Birth, Handles};

/// A handle to a `T` in an [`Arena`]. It finds nothing once that is gone.
///
/// Those of one arena are in the order in which their things came.
///
/// The world makes these from the birth numbers in its tables. A handle carries the type
/// of what it finds. It only has meaning within the table that gave it out.
///
/// ```
/// use game::world::live::Arena;
/// let mut arena = Arena::default();
/// let id = arena.insert("a sword").unwrap();
/// assert_eq!(arena.get(id), Some(&"a sword"));
/// ```
/// ```compile_fail,E0451
/// use game::world::live::Id;
/// let one: Id<u8> = Id { birth: todo!(), of: std::marker::PhantomData };
/// ```
/// ```compile_fail,E0624
/// use game::world::live::Id;
/// let one: Id<u8> = Id::new(todo!());
/// ```
pub struct Id<T> {
    birth: Birth,
    of: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// Only for a number that was a handle of a `T` before.
    pub(super) fn new(birth: Birth) -> Id<T> {
        Id {
            birth,
            of: PhantomData,
        }
    }

    pub fn birth(self) -> Birth {
        self.birth
    }
}

// Derived ones would ask the same of T.
impl<T> Clone for Id<T> {
    fn clone(&self) -> Id<T> {
        *self
    }
}
impl<T> Copy for Id<T> {}
impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Id<T>) -> bool {
        self.birth == other.birth
    }
}
impl<T> Eq for Id<T> {}
impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Id<T>) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Id<T>) -> Ordering {
        self.birth.cmp(&other.birth)
    }
}
impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.birth.hash(state);
    }
}
impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.birth.number())
    }
}

/// The owner of many `T`.
///
/// Each is in a box of its own, so that little moves when one of many goes.
#[derive(Debug)]
pub struct Arena<T> {
    things: Handles<Box<T>>,
}

/// An [`Arena`] that takes nothing any more, and what it did not take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full<T>(pub T);

impl<T> Default for Arena<T> {
    fn default() -> Arena<T> {
        Arena {
            things: Handles::new(),
        }
    }
}

impl<T> Arena<T> {
    /// One that takes `in_all` things in all. The game has the default, which takes 2^64 - 1; a
    /// test can have one that is at its end soon.
    pub fn limited(in_all: u64) -> Arena<T> {
        Arena {
            things: Handles::limited(in_all),
        }
    }

    /// How many can still come.
    pub fn left(&self) -> u64 {
        self.things.left()
    }

    /// Takes something in, unless too many things came before.
    pub fn insert(&mut self, value: T) -> Result<Id<T>, Full<T>> {
        let inserted = self.things.insert(Box::new(value));
        inserted.map(Id::new).map_err(|value| Full(*value))
    }

    /// Takes something out, for good.
    pub fn remove(&mut self, id: Id<T>) -> Option<T> {
        self.things.remove(id.birth).map(|value| *value)
    }

    pub fn get(&self, id: Id<T>) -> Option<&T> {
        self.things.get(id.birth).map(|value| &**value)
    }

    pub fn get_mut(&mut self, id: Id<T>) -> Option<&mut T> {
        self.things.get_mut(id.birth).map(|value| &mut **value)
    }

    pub fn len(&self) -> usize {
        self.things.len()
    }

    pub fn is_empty(&self) -> bool {
        self.things.is_empty()
    }

    /// All of them, from the oldest to the newest.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (Id<T>, &T)> {
        let all = (0..self.len()).filter_map(|place| self.things.at(place));
        all.map(|(birth, value)| (Id::new(birth), &**value))
    }

    /// The one that came before `id`, whether `id` is still there or not. With this one can go
    /// through all of them, from the newest on, while they come and go.
    pub fn before(&self, id: Id<T>) -> Option<Id<T>> {
        self.things.before(id.birth).map(Id::new)
    }
}

/// Distinct handles for proofs that need no bodies.
#[cfg(kani)]
mod proofs {
    use super::*;

    impl super::super::CharacterId {
        fn next_for_proof() -> impl FnMut() -> Self {
            let mut ids = Handles::new();
            move || Id::new(ids.insert(()).unwrap_or_else(|()| unreachable!()))
        }

        pub(crate) fn two_for_proof() -> (Self, Self) {
            let mut next = Self::next_for_proof();
            (next(), next())
        }

        pub(crate) fn three_for_proof() -> (Self, Self, Self) {
            let mut next = Self::next_for_proof();
            (next(), next(), next())
        }

        pub(crate) fn for_proof() -> Self {
            let first = Handles::new().insert(());
            Id::new(first.unwrap_or_else(|()| unreachable!()))
        }
    }
}
