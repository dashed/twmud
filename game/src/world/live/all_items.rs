//! All items that are in the world, each in one place, with the types of the world:
//! [`rules::things`] has the rules, and the proofs.

use rules::things::{Refused, Things};

use super::arena::Id;
use super::places::{CannotPut, Place};
use super::within::{Holds, WORN};
use super::{Item, ItemId};

impl From<Refused> for CannotPut {
    fn from(why: Refused) -> CannotPut {
        match why {
            Refused::Gone => CannotPut::Gone,
            Refused::InItself => CannotPut::InItself,
            Refused::Taken => CannotPut::SlotTaken,
            Refused::Full => CannotPut::Full,
        }
    }
}

/// Each is in a box of its own, so that little moves when one of many goes.
///
/// Whether the room or the character of a place is there, only the [`World`](super::World) knows.
#[derive(Debug, Default)]
pub(super) struct AllItems(Things<Box<Item>, WORN>);

impl AllItems {
    /// The item comes to this place, and is the first of those there.
    pub(super) fn add(&mut self, item: Item, place: Place) -> Result<ItemId, CannotPut> {
        Ok(self.0.add(Box::new(item), place.holder()).map(Id::new)?)
    }

    /// The item goes to this place, with all that is in it. Says where it was.
    pub(super) fn put(&mut self, item: ItemId, place: Place) -> Result<Place, CannotPut> {
        Ok(self.0.put(item.birth(), place.holder()).map(Place::read)?)
    }

    /// The item is no more, nor is what is in it: itself first, and each after what it was in.
    pub(super) fn remove(&mut self, item: ItemId) -> impl Iterator<Item = (ItemId, Item)> {
        let gone = self.0.remove(item.birth()).into_iter();
        gone.map(|(birth, item)| (Id::new(birth), *item))
    }

    /// All that is in these places goes to this one, in this order, or nothing does.
    pub(super) fn hand_over(&mut self, from: &[Place], to: Place) -> Result<(), CannotPut> {
        let from: Vec<_> = from.iter().map(|place| place.holder()).collect();
        Ok(self.0.hand_over(&from, to.holder())?)
    }

    pub(super) fn get(&self, item: ItemId) -> Option<&Item> {
        self.0.get(item.birth()).map(|item| &**item)
    }

    pub(super) fn get_mut(&mut self, item: ItemId) -> Option<&mut Item> {
        self.0.get_mut(item.birth()).map(|item| &mut **item)
    }

    /// None if it is gone: each that is there has a place.
    pub(super) fn place(&self, item: ItemId) -> Option<Place> {
        self.0.place(item.birth()).map(Place::read)
    }

    /// From the last that came to the first.
    pub(super) fn members(&self, place: Place) -> impl Iterator<Item = ItemId> {
        let members = self.0.members(place.holder()).iter();
        members.map(|entry| Id::new(*entry.value()))
    }

    pub(super) fn first(&self, place: Place) -> Option<ItemId> {
        self.0.first(place.holder()).map(Id::new)
    }

    /// From the oldest to the newest.
    pub(super) fn iter(&self) -> impl DoubleEndedIterator<Item = (ItemId, &Item)> {
        let all = (0..self.0.len()).filter_map(|nth| self.0.at(nth));
        all.map(|(birth, item)| (Id::new(birth), &**item))
    }

    /// The one that came before this one, whether this one is still there or not.
    pub(super) fn before(&self, item: ItemId) -> Option<ItemId> {
        self.0.before(item.birth()).map(Id::new)
    }
}
