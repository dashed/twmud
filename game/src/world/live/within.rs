//! Who is with whom, with the types of the world: [`rules::within`] has the rules, and the proofs.

use std::marker::PhantomData;

use rules::within::{self, Holder};

use super::arena::Id;
use super::places::Place;
use super::{CharacterId, ItemId, RoomId};
use crate::slot::Slot;

pub(super) use rules::within::Circle;

/// What an `M` can be with. Each has a [`Holder`] of its own, from which it can be read again.
pub(super) trait Holds<M>: Copy {
    fn holder(self) -> Holder;
    /// Only for what [`Holds::holder`] gave.
    fn read(holder: Holder) -> Option<Self>;
}

/// Somebody follows or rides somebody.
impl Holds<CharacterId> for CharacterId {
    fn holder(self) -> Holder {
        Holder::Member(self.birth())
    }

    fn read(holder: Holder) -> Option<CharacterId> {
        match holder {
            Holder::Member(birth) => Some(Id::new(birth)),
            Holder::Other(..) => None,
        }
    }
}

/// Somebody is in a room.
impl Holds<CharacterId> for RoomId {
    fn holder(self) -> Holder {
        Holder::Other(0, self.birth())
    }

    fn read(holder: Holder) -> Option<RoomId> {
        match holder {
            Holder::Other(_, birth) => Some(Id::new(birth)),
            Holder::Member(_) => None,
        }
    }
}

const ROOM: u8 = 0;
const CARRIED: u8 = 1;
/// And the slots from here on. Each takes one item.
pub(super) const WORN: u8 = 2;
/// Behind the slots, and so it takes one item as well.
const LOT: u8 = WORN + Slot::ALL.len() as u8;

/// An item is somewhere.
impl Holds<ItemId> for Place {
    fn holder(self) -> Holder {
        match self {
            Place::Room(room) => Holder::Other(ROOM, room.birth()),
            Place::Carried(who) => Holder::Other(CARRIED, who.birth()),
            Place::Worn(who, slot) => Holder::Other(WORN + slot as u8, who.birth()),
            Place::Lot(lot) => Holder::Other(LOT, lot.birth()),
            Place::Inside(container) => Holder::Member(container.birth()),
        }
    }

    fn read(holder: Holder) -> Option<Place> {
        match holder {
            Holder::Member(birth) => Some(Place::Inside(Id::new(birth))),
            Holder::Other(ROOM, birth) => Some(Place::Room(Id::new(birth))),
            Holder::Other(CARRIED, birth) => Some(Place::Carried(Id::new(birth))),
            Holder::Other(LOT, birth) => Some(Place::Lot(Id::new(birth))),
            Holder::Other(kind, birth) => {
                let slot = Slot::from_number(usize::from(kind.checked_sub(WORN)?))?;
                Some(Place::Worn(Id::new(birth), slot))
            }
        }
    }
}

/// Each `M` with one `H` or with none, and the members of an `H` from the last who came to the
/// first.
#[derive(Clone, Debug)]
pub(super) struct Within<M, H> {
    all: within::Within,
    of: PhantomData<fn() -> (M, H)>,
}

impl<M, H> Default for Within<M, H> {
    fn default() -> Within<M, H> {
        Within {
            all: within::Within::new(),
            of: PhantomData,
        }
    }
}

impl<T, H> Within<Id<T>, H>
where
    H: Holds<Id<T>>,
{
    pub(super) fn holder(&self, member: Id<T>) -> Option<H> {
        self.all.holder(member.birth()).and_then(H::read)
    }

    pub(super) fn members(&self, holder: H) -> impl Iterator<Item = Id<T>> {
        let members = self.all.members(holder.holder()).iter();
        members.map(|entry| Id::new(*entry.value()))
    }

    /// All who are with some holder, and whose they are.
    pub(super) fn all(&self) -> impl Iterator<Item = (Id<T>, H)> {
        let seats = self.all.all().iter();
        let members = seats.map(|entry| Id::new(*entry.value()));
        members.filter_map(|member| Some((member, self.holder(member)?)))
    }

    /// The last who came to this holder.
    pub(super) fn first(&self, holder: H) -> Option<Id<T>> {
        self.all.first(holder.holder()).map(Id::new)
    }

    /// Takes the member away from where it was, also if that is the same holder. Says where that
    /// was.
    pub(super) fn put(&mut self, member: Id<T>, holder: H) -> Result<Option<H>, Circle> {
        let before = self.all.put(member.birth(), holder.holder())?;
        Ok(before.and_then(H::read))
    }

    pub(super) fn take(&mut self, member: Id<T>) -> Option<H> {
        self.all.take(member.birth()).and_then(H::read)
    }

    /// Whether there is nobody here but those who are there. That both ends say the same is proved,
    /// and looked at all the same: a proof is no help against a disk or a memory that errs.
    pub(super) fn check(&self, member: impl Fn(Id<T>) -> bool, holder: impl Fn(H) -> bool) -> bool {
        let seats = self.all.all();
        let mut all = seats.iter().map(|entry| Id::new(*entry.value()));
        let right = all.all(|one| {
            let by = self.holder(one);
            by.is_some_and(|by| {
                member(one) && holder(by) && self.members(by).any(|other| other == one)
            })
        });
        right && self.all.len() == seats.len()
    }

    /// Takes away all that a holder has.
    pub(super) fn clear(&mut self, holder: H) -> Vec<Id<T>> {
        let gone = self.all.clear(holder.holder()).into_iter();
        gone.map(Id::new).collect()
    }
}

/// For each thing that can be held, and for each number that a handle can have: what holds it is
/// read as what it was, so no two have the same [`Holder`]. And the slots alone take one item.
#[cfg(kani)]
mod proofs {
    use rules::handles::Handles;

    use super::*;

    /// Any handle that an arena can give.
    fn any_id<T>() -> Id<T> {
        let in_all = kani::any();
        kani::assume(in_all > 0);
        match Handles::limited(in_all).insert(()) {
            Ok(birth) => Id::new(birth),
            Err(()) => unreachable!("one can come"),
        }
    }

    fn any_place() -> Place {
        let slot: usize = kani::any();
        kani::assume(slot < Slot::ALL.len());
        match kani::any() {
            0u8 => Place::Room(any_id()),
            1 => Place::Carried(any_id()),
            2 => Place::Worn(any_id(), Slot::ALL[slot]),
            3 => Place::Lot(any_id()),
            _ => Place::Inside(any_id()),
        }
    }

    #[kani::proof]
    fn every_holder_is_read_as_it_was() {
        let place = any_place();
        assert!(Place::read(place.holder()) == Some(place));
        // `Things` lets one item alone into a place of these kinds.
        let takes_one = matches!(place.holder(), Holder::Other(WORN.., _));
        assert!(takes_one == matches!(place, Place::Worn(..) | Place::Lot(_)));
        let leader: CharacterId = any_id();
        assert!(CharacterId::read(leader.holder()) == Some(leader));
        let room: RoomId = any_id();
        assert!(RoomId::read(room.holder()) == Some(room));
        kani::cover!(matches!(place, Place::Room(_)), "on the floor");
        kani::cover!(matches!(place, Place::Carried(_)), "carried");
        kani::cover!(
            matches!(place, Place::Worn(_, Slot::Light)),
            "the first slot"
        );
        kani::cover!(
            matches!(place, Place::Worn(_, slot) if slot.number() == Slot::ALL.len() - 1),
            "the last slot"
        );
        kani::cover!(matches!(place, Place::Lot(_)), "for sale");
        kani::cover!(matches!(place, Place::Inside(_)), "in an item");
    }

    /// The first slot has the number of what is carried here.
    #[kani::proof]
    #[kani::should_panic]
    fn two_places_with_one_number_are_noticed() {
        let place = any_place();
        let holder = match place {
            Place::Worn(who, slot) => Holder::Other(CARRIED + slot as u8, who.birth()),
            other => other.holder(),
        };
        kani::cover!(matches!(place, Place::Worn(..)), "worn");
        assert!(Place::read(holder) == Some(place));
    }
}
