//! All items that are in the world, each in one place, with the types of the world:
//! [`rules::things`] has the rules, and the proofs.

use rules::things::{self, Refused, Things};

use super::arena::Id;
use super::copied::Copied;
use super::places::{CannotPut, Place};
use super::within::{Holds, WORN};
use super::{At, Item, ItemId};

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
///
/// Whatever leaves a corpse of which a file has a copy is noted here, as nothing changes its place anywhere
/// else.
#[derive(Debug, Default)]
pub(super) struct AllItems {
    all: Things<Box<Item>, WORN>,
    copied: Copied,
}

impl AllItems {
    /// The item comes to this place, and is the first of those there.
    pub(super) fn add(&mut self, item: Item, place: Place) -> Result<ItemId, CannotPut> {
        let added = self.all.add(Box::new(item), place.holder());
        Ok(added.map(Id::new)?)
    }

    /// The item goes to this place, with all that is in it. Says where it was.
    pub(super) fn put(&mut self, item: ItemId, place: Place) -> Result<Place, CannotPut> {
        let before = self.all.put(item.birth(), place.holder());
        let before = before.map(Place::read)?;
        self.something_has_left(before);
        Ok(before)
    }

    /// The item is no more, nor is what is in it: itself first, and each after what it was in.
    pub(super) fn remove(&mut self, item: ItemId) -> impl Iterator<Item = (ItemId, Item)> {
        let before = self.place(item);
        let gone = self.all.remove(item.birth());
        if let Some(before) = before {
            self.something_has_left(before);
        }
        if let Copied::Of(corpse) = self.copied
            && gone.iter().any(|(birth, _)| *birth == corpse.birth())
        {
            self.copied = Copied::Stale;
        }
        let gone = gone.into_iter();
        gone.map(|(birth, item)| (Id::new(birth), *item))
    }

    /// All that is in these places goes to this one, in this order, or nothing does.
    pub(super) fn hand_over(&mut self, from: &[Place], to: Place) -> Result<(), CannotPut> {
        let has_something = |place: &Place| self.first(*place).is_some();
        let left: Vec<_> = from.iter().copied().filter(has_something).collect();
        let from: Vec<_> = from.iter().map(|place| place.holder()).collect();
        self.all.hand_over(&from, to.holder())?;
        for place in left {
            self.something_has_left(place);
        }
        Ok(())
    }

    /// If this place is the corpse of which there is a copy, or anything in it, however deep, the copy has
    /// to go: `corpse_has_changed` in db.player.c, for each thing that something was in.
    fn something_has_left(&mut self, mut place: Place) {
        let Copied::Of(corpse) = self.copied else {
            return;
        };
        while let Place::Inside(item) = place {
            if item == corpse {
                self.copied = Copied::Stale;
                return;
            }
            let Some(around) = self.place(item) else {
                return;
            };
            place = around;
        }
    }

    /// The file has a copy of this one now. The one before is gone with that.
    pub(super) fn is_copied(&mut self, corpse: ItemId) {
        self.copied = Copied::Of(corpse);
    }

    /// Whether the copy has to go, once.
    pub(super) fn stale_copy(&mut self) -> bool {
        let is_stale = self.copied == Copied::Stale;
        if is_stale {
            self.copied = Copied::Nothing;
        }
        is_stale
    }

    pub(super) fn get(&self, item: ItemId) -> Option<&Item> {
        self.all.get(item.birth()).map(|item| &**item)
    }

    pub(super) fn get_mut(&mut self, item: ItemId) -> Option<&mut Item> {
        self.all.get_mut(item.birth()).map(|item| &mut **item)
    }

    /// None if it is gone: each that is there has a place.
    pub(super) fn place(&self, item: ItemId) -> Option<Place> {
        self.all.place(item.birth()).map(Place::read)
    }

    /// From the last that came to the first.
    pub(super) fn members(&self, place: Place) -> impl Iterator<Item = ItemId> {
        let members = self.all.members(place.holder()).iter();
        members.map(|entry| Id::new(*entry.value()))
    }

    pub(super) fn first(&self, place: Place) -> Option<ItemId> {
        self.all.first(place.holder()).map(Id::new)
    }

    /// All that is in these places, each followed by what is in it, if somebody `opens` it.
    pub(super) fn listed(
        &self,
        places: impl Iterator<Item = Place>,
        opens: impl Fn(&Item) -> bool,
    ) -> impl Iterator<Item = (ItemId, At)> {
        let places: Vec<_> = places.map(|place| place.holder()).collect();
        let listed = self.all.listed(&places, |item| opens(item)).into_iter();
        listed.map(|one| {
            let at = match one.at {
                things::At::Place(place) => At::Place(Place::read(place)),
                things::At::Inside(number) => At::Inside(number),
            };
            (Id::new(one.thing), at)
        })
    }

    /// From the oldest to the newest.
    pub(super) fn iter(&self) -> impl DoubleEndedIterator<Item = (ItemId, &Item)> {
        let all = (0..self.all.len()).filter_map(|nth| self.all.at(nth));
        all.map(|(birth, item)| (Id::new(birth), &**item))
    }

    /// The one that came before this one, whether this one is still there or not.
    pub(super) fn before(&self, item: ItemId) -> Option<ItemId> {
        self.all.before(item.birth()).map(Id::new)
    }
}
