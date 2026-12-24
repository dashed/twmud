//! The items of a save: which is worn, carried or in another.

use super::note::Change;
use super::pass::{List, Part, Pass, pass_all};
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
///
/// ```compile_fail,E0423
/// let items = savefile::Items(Vec::new());
/// ```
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

    pub fn iter(&self) -> InOrder<'_> {
        InOrder { items: self, n: 0 }
    }
}

/// The items one after the other, each with its place in the file and who or what has it.
pub struct InOrder<'a> {
    items: &'a Items,
    n: usize,
}

impl<'a> Iterator for InOrder<'a> {
    type Item = (ItemIndex, Holder, &'a Item);

    fn next(&mut self) -> Option<Self::Item> {
        if self.n == self.items.0.len() {
            return None;
        }
        let (holder, item) = &self.items.0[self.n];
        let index = ItemIndex(self.n as u16); // Below Items::MOST.
        self.n += 1;
        Some((index, *holder, item))
    }
}

/// What a file has for "not worn".
const NOT_WORN: i16 = -1;

/// The numbers for the item at `index`, as the server gives them: `putobject` in db.player.c.
pub(super) fn place(holder: Holder, index: ItemIndex) -> Place {
    let (position, owner) = match holder {
        Holder::Carried => (NOT_WORN, 0),
        Holder::Worn(worn) => (worn.number() as i16, 0), // Below 19.
        Holder::In(other) => (NOT_WORN, other.number()),
    };
    Place {
        position,
        owner,
        own: index.number(),
    }
}

impl ItemIndex {
    /// The one that the server gives it in the file.
    fn number(self) -> i16 {
        self.0 as i16 + 1 // Below Items::MOST.
    }
}

/// Where an item with this number is worn, if that is somewhere.
pub(super) fn slot(position: i16) -> Option<Slot> {
    if position < 0 {
        return None;
    }
    Slot::from_number(position as usize)
}

/// The items that a file has numbered so far. At each number is one more than the index of the last
/// item that had it, or 0.
#[derive(Default)]
struct Numbered(Vec<u16>);

impl Numbered {
    /// Only a number above 0 is one.
    fn set(&mut self, number: i16, ItemIndex(index): ItemIndex) {
        if number <= 0 {
            return;
        }
        let number = number as usize;
        if number >= self.0.len() {
            self.0.resize(number + 1, 0);
        }
        self.0[number] = index + 1; // Below Items::MOST.
    }

    fn get(&self, number: i16) -> Option<ItemIndex> {
        if number <= 0 || number as usize >= self.0.len() {
            return None;
        }
        match self.0[number as usize] {
            0 => None,
            next => Some(ItemIndex(next - 1)),
        }
    }

    /// Who has the item at `index`, if the file says this of it: `getobject` in db.player.c. An
    /// item that is worn nowhere and is in nothing is carried.
    fn holder(&mut self, place: &Place, index: ItemIndex) -> (Holder, Option<Change>) {
        self.set(place.own, index);
        if let Some(worn) = slot(place.position) {
            return (Holder::Worn(worn), None);
        }
        let holder = match self.get(place.owner) {
            Some(other) if other.0 != index.0 => Holder::In(other),
            _ => Holder::Carried,
        };
        let position = place.position;
        let change = if position != NOT_WORN {
            Some(Change::NoSlot { position })
        } else if place.owner != 0 && matches!(holder, Holder::Carried) {
            Some(Change::NoHolder)
        } else {
            None
        };
        (holder, change)
    }
}

/// The items while they pass. (Aeneas cannot read a [`List`] that only borrows them.)
#[derive(Default)]
struct Passing {
    all: Vec<(Holder, Item)>,
    numbered: Numbered,
}

impl List for Passing {
    fn pass_nth<P: Pass>(&mut self, n: usize, through: &mut P) -> Result<(), P::Stop> {
        through.nth(n);
        let index = ItemIndex(n as u16); // Below Items::MOST.
        if n == self.all.len() {
            self.all.push((Holder::Carried, Item::default()));
        }
        let mut place = place(self.all[n].0, index);
        let mark = self.all[n].1.pass_with(&mut place, through)?;
        // One that is written has the numbers that give the same holder again.
        let (holder, change) = self.numbered.holder(&place, index);
        self.all[n].0 = holder;
        if let Some(change) = change {
            through.change(mark, change);
        }
        Ok(())
    }
}

impl Part for Items {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let mut count = self.0.len() as i16; // At most Items::MOST.
        through.next("count");
        let mark = through.here();
        count.pass(through)?;
        if count < 0 {
            // The server counts from 0 up to it.
            let count = usize::from(count as u16);
            through.change(mark, Change::LeftOut { count });
            return Ok(());
        }
        let mut passing = Passing::default();
        std::mem::swap(&mut self.0, &mut passing.all);
        let so_far = pass_all(&mut passing, count as usize, through);
        std::mem::swap(&mut self.0, &mut passing.all);
        so_far
    }
}
