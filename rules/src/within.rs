//! Who is with whom: each member with one holder or with none, the members of a holder from the
//! last who came to the first, and nobody with themselves, over any number of others.

use alloc::vec::Vec;

use crate::handles::Birth;
use crate::table::{Entry, Key, Table, below};

/// What a member can be with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// Another member, such as the item that an item is in, or the leader whom somebody follows.
    Member(Birth),
    /// What is no member: a room, say. Whoever uses this numbers the kinds.
    Other(u8, Birth),
}

/// So many keys has each kind of holder.
const BIRTHS: Key = 1 << 64;

impl Holder {
    /// Every holder has a key of its own.
    fn key(self) -> Key {
        match self {
            Holder::Member(birth) => birth.key(),
            Holder::Other(kind, birth) => (kind as Key + 1) * BIRTHS + birth.key(),
        }
    }
}

/// The member would be with themselves. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Circle;

/// Who is with whom. What a member is with, and who the members of a holder are, change in one
/// call:
///
/// ```
/// use rules::handles::Handles;
/// use rules::within::{Circle, Holder, Within};
/// let mut items = Handles::new();
/// let sack = items.insert("a sack").unwrap();
/// let torch = items.insert("a torch").unwrap();
/// let mut within = Within::new();
/// assert_eq!(within.put(torch, Holder::Member(sack)), Ok(None));
/// assert_eq!(within.holder(torch), Some(Holder::Member(sack)));
/// assert_eq!(within.first(Holder::Member(sack)), Some(torch));
/// assert_eq!(within.put(sack, Holder::Member(torch)), Err(Circle));
/// ```
///
/// Nobody else can write either of them:
///
/// ```compile_fail,E0616
/// let mut within = rules::within::Within::new();
/// within.seats.clear();
/// ```
#[derive(Clone, Debug)]
pub struct Within {
    /// By member.
    holders: Table<Holder>,
    /// The members, in the order of the keys of their holders. Of those with the same holder,
    /// whoever came last is first.
    seats: Vec<Entry<Birth>>,
}

impl Within {
    pub const fn new() -> Within {
        Within {
            holders: Table::new(),
            seats: Vec::new(),
        }
    }

    /// How many members are with somebody.
    pub fn len(&self) -> usize {
        self.holders.len()
    }

    pub fn is_empty(&self) -> bool {
        self.holders.is_empty()
    }

    /// All members who are with somebody, those of one holder together.
    pub fn all(&self) -> &[Entry<Birth>] {
        &self.seats
    }

    pub fn holder(&self, member: Birth) -> Option<Holder> {
        match self.holders.get(member.key()) {
            Some(holder) => Some(*holder),
            None => None,
        }
    }

    /// From the last who came to the first.
    pub fn members(&self, holder: Holder) -> &[Entry<Birth>] {
        let key = holder.key();
        let first = below(&self.seats, key);
        let mut end = first;
        while end < self.seats.len() && self.seats[end].key == key {
            end += 1;
        }
        &self.seats[first..end]
    }

    /// The last who came to this holder.
    pub fn first(&self, holder: Holder) -> Option<Birth> {
        let key = holder.key();
        let place = below(&self.seats, key);
        if place < self.seats.len() && self.seats[place].key == key {
            Some(self.seats[place].value)
        } else {
            None
        }
    }

    /// Whether `member` is `other`, or with somebody who is with `other`, over any number.
    pub fn leads_to(&self, member: Birth, other: Birth) -> bool {
        let mut at = member;
        while at.number() != other.number() {
            match self.holder(at) {
                Some(Holder::Member(next)) => at = next,
                _ => return false,
            }
        }
        true
    }

    /// The member goes from wherever they are to this holder, and is the first of those there, also
    /// if they were there before. Says where they were.
    pub fn put(&mut self, member: Birth, holder: Holder) -> Result<Option<Holder>, Circle> {
        let circle = match holder {
            Holder::Member(other) => self.leads_to(other, member),
            Holder::Other(..) => false,
        };
        if circle {
            return Err(Circle);
        }
        let before = self.take(member);
        self.holders.insert(member.key(), holder);
        let key = holder.key();
        let place = below(&self.seats, key);
        self.seats.insert(place, Entry { key, value: member });
        Ok(before)
    }

    /// The member is with nobody any more. Says where they were.
    pub fn take(&mut self, member: Birth) -> Option<Holder> {
        match self.holders.remove(member.key()) {
            Some(holder) => {
                let seat = self.seat(member, holder);
                self.seats.remove(seat);
                Some(holder)
            }
            None => None,
        }
    }

    /// Where the member sits, who is with this holder.
    fn seat(&self, member: Birth, holder: Holder) -> usize {
        let mut seat = below(&self.seats, holder.key());
        while self.seats[seat].value.number() != member.number() {
            seat += 1;
        }
        seat
    }

    /// Takes away all that a holder has: these, from the last who came to the first.
    pub fn clear(&mut self, holder: Holder) -> Vec<Birth> {
        let mut gone = Vec::new();
        while let Some(member) = self.first(holder) {
            self.take(member);
            gone.push(member);
        }
        gone
    }
}

impl Default for Within {
    fn default() -> Within {
        Within::new()
    }
}
