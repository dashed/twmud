//! Things that come and go, and the handles by which the rest of the game holds them.
//!
//! The C++ server holds a pointer, and when a monster or an item goes away it walks through all
//! others to clear those that point to it (`extract_char` in handler.c). One that it forgets
//! points to whatever is in that memory next. Here a handle is a place and a number that is given
//! once: `spec/handles.spock` has the proof that it never finds anything but the thing that it
//! was made for.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// The how manieth thing it is that an [`Arena`] got. No two get the same, and later ones are
/// above earlier ones.
///
/// ```compile_fail,E0423
/// let one = game::world::live::Birth(7);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Birth(u64);

impl Birth {
    pub const FIRST: Birth = Birth(0);
    /// Nothing gets this one: when it is next, the arena takes nothing any more.
    pub const NEVER: Birth = Birth(u64::MAX);

    /// How many can still come, with this one.
    pub fn left(self) -> u64 {
        Birth::NEVER.0 - self.0
    }
}

/// A handle to a `T` in an [`Arena`]. It finds nothing once that is gone, also when something
/// else has taken its place.
///
/// Those of one arena are in the order in which their things came.
///
/// Only the arena makes one, and only from what it was given:
///
/// ```
/// use game::world::live::Arena;
/// let mut arena = Arena::default();
/// let id = arena.insert("a sword").unwrap();
/// assert_eq!(arena.get(id), Some(&"a sword"));
/// ```
/// ```compile_fail,E0451
/// use game::world::live::{Birth, Id};
/// let one: Id<u8> = Id { place: 0, birth: Birth::FIRST, of: std::marker::PhantomData };
/// ```
/// ```compile_fail,E0624
/// use game::world::live::{Birth, Id};
/// let one: Id<u8> = Id::new(0, Birth::FIRST);
/// ```
pub struct Id<T> {
    place: u32,
    birth: Birth,
    of: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    fn new(place: u32, birth: Birth) -> Id<T> {
        Id {
            place,
            birth,
            of: PhantomData,
        }
    }

    /// Where it is, or was, in the arena: for a report, and for tests that need a place to be
    /// taken again.
    pub fn place(self) -> u32 {
        self.place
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
        write!(f, "{}#{}", self.place, self.birth.0)
    }
}

/// The owner of many `T`.
#[derive(Clone, Debug)]
pub struct Arena<T> {
    places: Vec<Option<(Birth, T)>>,
    /// The empty places. The last one is taken next.
    free: Vec<u32>,
    /// Where each thing is, from the oldest to the newest.
    by_birth: BTreeMap<Birth, u32>,
    next: Birth,
    /// So many can be here at a time.
    most: u32,
}

/// An [`Arena`] that takes nothing any more, and what it did not take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full<T>(pub T);

impl<T> Default for Arena<T> {
    fn default() -> Arena<T> {
        Arena::limited(u32::MAX, Birth::FIRST.left())
    }
}

impl<T> Arena<T> {
    /// One that takes `most` things at a time, and `in_all` in all. The game has the default, which
    /// takes 2^32 - 1 and 2^64 - 1; a test can have one that is full soon.
    pub fn limited(most: u32, in_all: u64) -> Arena<T> {
        Arena {
            places: Vec::new(),
            free: Vec::new(),
            by_birth: BTreeMap::new(),
            next: Birth(Birth::NEVER.0 - in_all),
            most,
        }
    }

    /// The one that the next thing gets.
    pub fn next_birth(&self) -> Birth {
        self.next
    }

    /// Takes something in, unless too many things are here now or were here before. The numbers do
    /// not start again: a handle from before could then find the wrong thing.
    pub fn insert(&mut self, value: T) -> Result<Id<T>, Full<T>> {
        let birth = self.next;
        if birth == Birth::NEVER {
            return Err(Full(value));
        }
        let place = match self.free.pop() {
            Some(place) => {
                self.places[place as usize] = Some((birth, value));
                place
            }
            None => match u32::try_from(self.places.len()) {
                Ok(place) if place < self.most => {
                    self.places.push(Some((birth, value)));
                    place
                }
                _ => return Err(Full(value)),
            },
        };
        self.by_birth.insert(birth, place);
        self.next = Birth(birth.0 + 1);
        Ok(Id::new(place, birth))
    }

    /// Takes something out, for good.
    pub fn remove(&mut self, id: Id<T>) -> Option<T> {
        self.get(id)?;
        let (birth, value) = self.places[id.place as usize].take()?;
        self.free.push(id.place);
        self.by_birth.remove(&birth);
        Some(value)
    }

    pub fn get(&self, id: Id<T>) -> Option<&T> {
        match self.places.get(id.place as usize)? {
            Some((birth, value)) if *birth == id.birth => Some(value),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, id: Id<T>) -> Option<&mut T> {
        match self.places.get_mut(id.place as usize)? {
            Some((birth, value)) if *birth == id.birth => Some(value),
            _ => None,
        }
    }

    pub fn len(&self) -> usize {
        self.by_birth.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_birth.is_empty()
    }

    /// All of them, from the oldest to the newest.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (Id<T>, &T)> {
        self.by_birth.iter().filter_map(|(birth, place)| {
            let id = Id::new(*place, *birth);
            Some((id, self.get(id)?))
        })
    }

    /// The one that came before `id`, whether `id` is still there or not. With this one can go
    /// through all of them, from the newest on, while they come and go.
    pub fn before(&self, id: Id<T>) -> Option<Id<T>> {
        let last = self.by_birth.range(..id.birth).next_back();
        last.map(|(birth, place)| Id::new(*place, *birth))
    }

    /// Whether the places, the empty ones and the order say the same: what is wrong, if anything
    /// is.
    pub fn check(&self) -> Result<(), String> {
        for (birth, place) in &self.by_birth {
            match self.places.get(*place as usize) {
                Some(Some((there, _))) if there == birth => {}
                _ => return Err(format!("{birth:?} is not in place {place}")),
            }
            if *birth >= self.next {
                return Err(format!("{birth:?} is yet to come"));
            }
        }
        for place in &self.free {
            if !matches!(self.places.get(*place as usize), Some(None)) {
                return Err(format!("place {place} is not empty"));
            }
        }
        let mut free = self.free.clone();
        free.sort_unstable();
        free.dedup();
        if free.len() != self.free.len() {
            return Err("a place is empty twice".to_owned());
        }
        if self.by_birth.len() + free.len() != self.places.len() {
            return Err("a place is neither empty nor in use".to_owned());
        }
        Ok(())
    }
}
