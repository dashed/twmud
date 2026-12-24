//! The items of a save: which is worn, carried or in another.

use std::collections::BTreeMap;

use super::note::Change;
use super::pass::{Part, Pass};
use super::record::{Item, Place};
use super::slot::Slot;

/// Which item of a save: they are counted from 0, in the order of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemIndex(u16);

/// Who or what has an item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Holder<Index = ItemIndex> {
    #[default]
    Carried,
    Worn(Slot),
    /// It is in another item, which comes before it.
    In(Index),
}

/// All items of a character, in the order of the file: whatever holds others comes before them, so
/// none can be in itself.
///
/// It is a list and no tree: nothing here goes deeper when a damaged file has 30,000 bags, each in
/// the one before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Items(Vec<(Holder, Item)>);

/// Why an item was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotAdded {
    /// There are [`Items::MOST`].
    TooMany,
    /// The item that should hold it is not here.
    NoHolder,
}

impl Items {
    /// The file counts them with 16 bits and a sign.
    pub const MOST: usize = i16::MAX as usize;

    pub fn add(&mut self, holder: Holder, item: Item) -> Result<ItemIndex, NotAdded> {
        if self.0.len() == Items::MOST {
            return Err(NotAdded::TooMany);
        }
        if matches!(holder, Holder::In(ItemIndex(index)) if usize::from(index) >= self.0.len()) {
            return Err(NotAdded::NoHolder);
        }
        let index = ItemIndex(self.0.len() as u16);
        self.0.push((holder, item));
        Ok(index)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (ItemIndex, Holder, &Item)> {
        let all = (0..).zip(&self.0);
        all.map(|(index, (holder, item))| (ItemIndex(index), *holder, item))
    }
}

/// What a file has for "not worn".
const NOT_WORN: i16 = -1;

/// The numbers for the item at `index`, as the server gives them: `putobject` in db.player.c.
pub(super) fn place(holder: Holder, index: ItemIndex) -> Place {
    let number = |ItemIndex(index)| index as i16 + 1; // Below Items::MOST.
    let (position, owner) = match holder {
        Holder::Carried => (NOT_WORN, 0),
        Holder::Worn(slot) => (slot.number() as i16, 0), // Below 19.
        Holder::In(other) => (NOT_WORN, number(other)),
    };
    Place {
        position,
        owner,
        own: number(index),
    }
}

/// Where an item with this number is worn, if that is somewhere.
pub(super) fn slot(position: i16) -> Option<Slot> {
    Slot::from_number(position.try_into().ok()?)
}

/// The items that a file has numbered so far.
#[derive(Default)]
struct Numbered(BTreeMap<i16, ItemIndex>);

impl Numbered {
    /// Who has the item at `index`, if the file says this of it: `getobject` in db.player.c. An
    /// item that is worn nowhere and is in nothing is carried.
    fn holder(&mut self, place: &Place, index: ItemIndex) -> (Holder, Option<Change>) {
        let worn = slot(place.position).map(Holder::Worn);
        if place.own > 0 {
            self.0.insert(place.own, index);
        }
        let other = self.0.get(&place.owner).filter(|other| **other != index);
        let inside = other.copied().map(Holder::In);
        let position = place.position;
        let change = if worn.is_none() && position != NOT_WORN {
            Some(Change::NoSlot { position })
        } else if worn.or(inside).is_none() && place.owner != 0 {
            Some(Change::NoHolder)
        } else {
            None
        };
        (worn.or(inside).unwrap_or(Holder::Carried), change)
    }
}

impl Part for Items {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let mut count = self.0.len() as i16; // At most Items::MOST.
        through.next("count");
        let mark = through.here();
        count.pass(through)?;
        let Ok(items) = u16::try_from(count) else {
            // The server counts from 0 up to it.
            let count = usize::from(count as u16);
            through.change(mark, Change::LeftOut { count });
            return Ok(());
        };
        let mut numbered = Numbered::default();
        for n in 0..items {
            through.nth(n.into());
            let index = ItemIndex(n);
            if usize::from(n) == self.0.len() {
                self.0.push(Default::default());
            }
            let (holder, item) = &mut self.0[usize::from(n)];
            let mut place = place(*holder, index);
            let mark = item.pass_with(&mut place, through)?;
            // One that is written has the numbers that give the same holder again.
            let (found, change) = numbered.holder(&place, index);
            *holder = found;
            if let Some(change) = change {
                through.change(mark, change);
            }
        }
        Ok(())
    }
}
