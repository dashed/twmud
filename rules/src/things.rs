//! Things that come and go, each in one place: in another thing, or with something that is no
//! thing, such as a floor.
//!
//! [`Handles`] knows which things there are, and [`Within`] where each is. Here the two are one, so
//! that nobody can do half a step: a thing comes with its place, and goes with its place and with
//! all that is in it.

use alloc::vec::Vec;

use crate::handles::{Birth, Handles};
use crate::table::Entry;
use crate::within::{Holder, Within};

/// Why a thing stays where it is, or does not come. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The thing is not there any more, or the one that it should be in.
    Gone,
    /// It would be in itself, or in something that is in it.
    InItself,
    /// The place takes one thing, and has one.
    Taken,
    /// As many things came as there are numbers.
    Full,
}

/// One thing of those that [`Things::listed`] gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    pub thing: Birth,
    pub at: At,
}

/// Where a thing is that is on a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    /// In one of the places that the list is about.
    Place(Holder),
    /// In the thing that is the one of this number on the same list, from 0. It stands before.
    Inside(usize),
}

/// The owner of many `T`, and of where each is.
///
/// Of the places that are no things ([`Holder::Other`]) this knows only the kind and the number.
/// Whoever uses it sees to it that they are there. Those of a kind from `ONES_FROM` on take one thing
/// each, as a slot does:
///
/// ```
/// use rules::things::{Refused, Things};
/// use rules::within::Holder;
/// # let mut rooms = rules::handles::Handles::new();
/// # let room = rooms.insert(()).unwrap();
/// const FLOOR: u8 = 0;
/// const HOOK: u8 = 1;
/// let mut things = Things::<&str, HOOK>::new();
/// let sack = things.add("a sack", Holder::Other(HOOK, room)).unwrap();
/// let torch = things.add("a torch", Holder::Member(sack)).unwrap();
/// assert_eq!(things.put(sack, Holder::Member(torch)), Err(Refused::InItself));
/// assert_eq!(things.put(torch, Holder::Other(HOOK, room)), Err(Refused::Taken));
/// assert_eq!(things.remove(sack), [(sack, "a sack"), (torch, "a torch")]);
/// assert_eq!(things.get(torch), None);
/// ```
///
/// Nobody else can write either of the two that it has:
///
/// ```compile_fail,E0616
/// # use rules::{handles::Birth, things::Things};
/// fn nowhere(things: &mut Things<&str, 1>, thing: Birth) {
///     things.within.take(thing);
/// }
/// ```
#[derive(Debug)]
pub struct Things<T, const ONES_FROM: u8> {
    things: Handles<T>,
    within: Within,
}

impl<T, const ONES_FROM: u8> Things<T, ONES_FROM> {
    pub const fn new() -> Things<T, ONES_FROM> {
        Things {
            things: Handles::new(),
            within: Within::new(),
        }
    }

    /// Something new comes to this place, and is the first of those there.
    pub fn add(&mut self, value: T, place: Holder) -> Result<Birth, Refused> {
        if let Some(why) = self.refuses(place) {
            return Err(why);
        }
        match self.things.insert(value) {
            Ok(thing) => match self.within.put(thing, place) {
                Ok(_) => Ok(thing),
                // Never: nothing is in what is new.
                Err(_) => Err(Refused::InItself),
            },
            Err(_) => Err(Refused::Full),
        }
    }

    /// The thing goes from where it is to this place, with all that is in it, and is the first of
    /// those there, also if it was there before. Says where it was.
    pub fn put(&mut self, thing: Birth, place: Holder) -> Result<Holder, Refused> {
        let before = match self.within.holder(thing) {
            Some(before) => before,
            None => return Err(Refused::Gone),
        };
        let refused = if before == place {
            None
        } else {
            self.refuses(place)
        };
        if let Some(why) = refused {
            return Err(why);
        }
        match self.within.put(thing, place) {
            Ok(_) => Ok(before),
            Err(_) => Err(Refused::InItself),
        }
    }

    /// The thing goes for good, and all that is in it. These are the ones: the thing itself, then
    /// what was in it, from the last that came to the first, then what was in each of those, and so
    /// on. None if it is gone already.
    pub fn remove(&mut self, thing: Birth) -> Vec<(Birth, T)> {
        let mut gone = Vec::new();
        self.goes(thing, &mut gone);
        let mut next = 0;
        while next < gone.len() {
            match self.within.first(Holder::Member(gone[next].0)) {
                Some(inside) => self.goes(inside, &mut gone),
                None => next += 1,
            }
        }
        gone
    }

    /// One thing alone. What is in it is in nothing that is there, and has to go next.
    fn goes(&mut self, thing: Birth, gone: &mut Vec<(Birth, T)>) {
        self.within.take(thing);
        if let Some(value) = self.things.remove(thing) {
            gone.push((thing, value));
        }
    }

    /// All that is in these places goes to this one, or nothing does. They come there in the order of
    /// the places, and from each the last that came goes first.
    ///
    /// A place that takes one is refused, whatever there is to go.
    pub fn hand_over(&mut self, from: &[Holder], to: Holder) -> Result<(), Refused> {
        if let Some(why) = self.refuses(to) {
            return Err(why);
        }
        if takes_one(to, ONES_FROM) {
            return Err(Refused::Taken);
        }
        if self.is_with(to, from) {
            return Err(Refused::InItself);
        }
        self.all_go(from, to);
        Ok(())
    }

    fn all_go(&mut self, from: &[Holder], to: Holder) {
        let mut next = 0;
        while next < from.len() {
            match self.within.first(from[next]) {
                Some(thing) => match self.within.put(thing, to) {
                    Ok(_) => {}
                    // Never: `to` is in none of them.
                    Err(_) => next += 1,
                },
                None => next += 1,
            }
        }
    }

    /// Whether this place is one of these, or in a thing that is there, over any number of things.
    fn is_with(&self, place: Holder, places: &[Holder]) -> bool {
        let mut at = place;
        while !is_one_of(at, places) {
            match at {
                Holder::Member(thing) => match self.within.holder(thing) {
                    Some(around) => at = around,
                    None => return false,
                },
                Holder::Other(..) => return false,
            }
        }
        true
    }

    /// Why this place takes nothing more, if it does not.
    fn refuses(&self, place: Holder) -> Option<Refused> {
        match place {
            Holder::Member(thing) => match self.things.get(thing) {
                Some(_) => None,
                None => Some(Refused::Gone),
            },
            Holder::Other(..) => match self.within.first(place) {
                Some(_) if takes_one(place, ONES_FROM) => Some(Refused::Taken),
                _ => None,
            },
        }
    }

    pub fn get(&self, thing: Birth) -> Option<&T> {
        self.things.get(thing)
    }

    pub fn get_mut(&mut self, thing: Birth) -> Option<&mut T> {
        self.things.get_mut(thing)
    }

    /// All that is in these places, one after the other, and each followed by all that is in it, from
    /// the last that came to the first. Only `opens` says whether to look into one. If not, nobody hears
    /// of what is in it.
    ///
    /// Each place is given once, and none that is in another one of them, or things would be on the list
    /// twice.
    ///
    /// ```
    /// # use rules::{things::{At, Listed, Things}, within::Holder};
    /// # let mut rooms = rules::handles::Handles::new();
    /// let floor = Holder::Other(0, rooms.insert(()).unwrap());
    /// let mut things = Things::<&str, 1>::new();
    /// let sack = things.add("a sack", floor).unwrap();
    /// let torch = things.add("a torch", Holder::Member(sack)).unwrap();
    /// let key = things.add("a key", floor).unwrap();
    /// let list = [(key, At::Place(floor)), (sack, At::Place(floor)), (torch, At::Inside(1))];
    /// assert_eq!(things.listed(&[floor], |_| true), list.map(|(thing, at)| Listed { thing, at }));
    /// assert_eq!(things.listed(&[floor], |what| *what != "a sack").len(), 2);
    /// ```
    pub fn listed(&self, places: &[Holder], opens: impl Fn(&T) -> bool) -> Vec<Listed> {
        // The next one is the last. This goes no deeper itself: there may be 30,000 sacks, each in the
        // one before.
        let mut left = Vec::new();
        let mut next = places.len();
        while next > 0 {
            next -= 1;
            self.wait(places[next], At::Place(places[next]), &mut left);
        }
        let mut listed = Vec::new();
        while !left.is_empty() {
            let one: Listed = left.remove(left.len() - 1);
            let is_open = match self.things.get(one.thing) {
                Some(value) => opens(value),
                None => false,
            };
            if is_open {
                self.wait(
                    Holder::Member(one.thing),
                    At::Inside(listed.len()),
                    &mut left,
                );
            }
            listed.push(one);
        }
        listed
    }

    /// What is in this place itself is next, the last that came before the others.
    fn wait(&self, place: Holder, at: At, left: &mut Vec<Listed>) {
        let members = self.within.members(place);
        let mut next = members.len();
        while next > 0 {
            next -= 1;
            left.push(Listed {
                thing: *members[next].value(),
                at,
            });
        }
    }

    /// None if it is gone: each that is there has a place.
    pub fn place(&self, thing: Birth) -> Option<Holder> {
        self.within.holder(thing)
    }

    /// What is in this place itself, from the last that came to the first.
    pub fn members(&self, place: Holder) -> &[Entry<Birth>] {
        self.within.members(place)
    }

    /// The last that came to this place.
    pub fn first(&self, place: Holder) -> Option<Birth> {
        self.within.first(place)
    }

    pub fn len(&self) -> usize {
        self.things.len()
    }

    pub fn is_empty(&self) -> bool {
        self.things.is_empty()
    }

    /// One after the other, from the oldest to the newest that are there.
    pub fn at(&self, nth: usize) -> Option<(Birth, &T)> {
        self.things.at(nth)
    }

    /// The one that came before this one, whether this one is still there or not.
    pub fn before(&self, thing: Birth) -> Option<Birth> {
        self.things.before(thing)
    }
}

impl<T, const ONES_FROM: u8> Default for Things<T, ONES_FROM> {
    fn default() -> Things<T, ONES_FROM> {
        Things::new()
    }
}

fn takes_one(place: Holder, ones_from: u8) -> bool {
    match place {
        Holder::Member(_) => false,
        Holder::Other(kind, _) => kind >= ones_from,
    }
}

fn is_one_of(place: Holder, places: &[Holder]) -> bool {
    let mut next = 0;
    while next < places.len() {
        if places[next] == place {
            return true;
        }
        next += 1;
    }
    false
}
