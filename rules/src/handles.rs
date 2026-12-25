//! Things that come and go, each with a number that is given once.
//!
//! Whoever holds the number of a thing finds that thing, or nothing once it is gone. What comes
//! later has a number of its own, so there is nothing that could be found in its stead.

use crate::table::{Key, Table};

/// The number of a thing: the how manieth it is that came. Only [`Handles`] makes one.
///
/// ```compile_fail,E0603
/// let one = rules::handles::Birth(7);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Birth(u64);

impl Birth {
    /// For a report.
    pub fn number(self) -> u64 {
        self.0
    }

    pub(crate) fn key(self) -> Key {
        self.0 as Key
    }
}

/// The owner of many `T`. Nobody can copy it, or both would give the same number to other things:
///
/// ```compile_fail,E0308
/// # use rules::handles::Handles;
/// fn both(handles: &Handles<u8>) -> Handles<u8> {
///     handles.clone()
/// }
/// ```
#[derive(Debug)]
pub struct Handles<T> {
    things: Table<T>,
    /// What the next thing gets. All that were given are below it.
    next: u64,
}

impl<T> Handles<T> {
    pub const fn new() -> Handles<T> {
        Handles::limited(u64::MAX)
    }

    /// One that takes so many things in all. The game has the most, 2^64 - 1; a test can have one
    /// that is at its end soon.
    pub const fn limited(in_all: u64) -> Handles<T> {
        Handles {
            things: Table::new(),
            next: u64::MAX - in_all,
        }
    }

    /// How many can still come.
    pub fn left(&self) -> u64 {
        u64::MAX - self.next
    }

    /// Takes something in, or gives it back when no number is left. The numbers do not start
    /// again: a handle from before could then find the wrong thing.
    pub fn insert(&mut self, value: T) -> Result<Birth, T> {
        if self.next == u64::MAX {
            return Err(value);
        }
        let birth = Birth(self.next);
        self.things.insert(birth.key(), value);
        self.next += 1;
        Ok(birth)
    }

    pub fn get(&self, birth: Birth) -> Option<&T> {
        self.things.get(birth.key())
    }

    pub fn get_mut(&mut self, birth: Birth) -> Option<&mut T> {
        self.things.get_mut(birth.key())
    }

    /// Takes something out, for good.
    pub fn remove(&mut self, birth: Birth) -> Option<T> {
        self.things.remove(birth.key())
    }

    pub fn len(&self) -> usize {
        self.things.len()
    }

    pub fn is_empty(&self) -> bool {
        self.things.is_empty()
    }

    /// The thing at this place, from the oldest to the newest that are there.
    pub fn at(&self, place: usize) -> Option<(Birth, &T)> {
        match self.things.at(place) {
            Some(entry) => Some((Birth(entry.key as u64), &entry.value)),
            None => None,
        }
    }

    /// The one that came before this one, whether this one is still there or not.
    pub fn before(&self, birth: Birth) -> Option<Birth> {
        match self.things.before(birth.key()) {
            Some(entry) => Some(Birth(entry.key as u64)),
            None => None,
        }
    }
}

impl<T> Default for Handles<T> {
    fn default() -> Handles<T> {
        Handles::new()
    }
}
