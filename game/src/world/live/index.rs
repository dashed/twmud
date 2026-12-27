//! A room keeps its number and the draw range keeps every number it has seen.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use super::{Arena, NumberTaken, Room, RoomId, RoomNumber, enter};

#[derive(Debug, Default)]
pub(super) struct RoomIndex {
    present: BTreeMap<RoomNumber, RoomId>,
    highest: Option<RoomNumber>,
}

impl RoomIndex {
    pub(super) fn all(&self) -> &BTreeMap<RoomNumber, RoomId> {
        &self.present
    }

    pub(super) fn highest(&self) -> Option<RoomNumber> {
        self.highest
    }

    pub(super) fn add(
        &mut self,
        rooms: &mut Arena<Room>,
        room: Room,
    ) -> Result<RoomId, NumberTaken> {
        self.insert(room.number(), || enter(rooms, room))
    }

    // Only a new number takes a handle. Only this operation can raise the bound.
    fn insert(
        &mut self,
        number: RoomNumber,
        make: impl FnOnce() -> RoomId,
    ) -> Result<RoomId, NumberTaken> {
        let id = match self.present.entry(number) {
            Entry::Occupied(slot) => return Err(NumberTaken(*slot.get())),
            Entry::Vacant(slot) => *slot.insert(make()),
        };
        self.highest = self.highest.max(Some(number));
        Ok(id)
    }

    pub(super) fn remove(&mut self, number: &RoomNumber) {
        self.present.remove(number);
    }
}

#[cfg(kani)]
mod proofs {
    use super::{NumberTaken, RoomId, RoomIndex, RoomNumber};
    use rules::handles::Handles;

    // One insertion, refusal and removal, starting with no rooms left.
    // The highest number previously seen can be any number, or none.
    fn a_room_is_added(forget: bool) {
        let before: Option<i64> = kani::any();
        let number = RoomNumber(kani::any());
        let mut index = RoomIndex {
            highest: before.map(RoomNumber),
            ..RoomIndex::default()
        };
        let id = RoomId::new(Handles::new().insert(()).unwrap());
        let expected = match before {
            Some(old) if old > number.0 => RoomNumber(old),
            _ => number,
        };
        assert!(index.insert(number, || id) == Ok(id));
        assert!(index.all().get(&number) == Some(&id));
        assert!(index.highest() == Some(expected));
        assert!(index.insert(number, || unreachable!()) == Err(NumberTaken(id)));
        assert!(index.highest() == Some(expected));
        index.remove(&number);
        assert!(index.all().is_empty());
        kani::cover!(before.is_none(), "the first room");
        kani::cover!(before == Some(49_999) && number.0 == 0, "a lower number");
        kani::cover!(before == Some(0) && number.0 == 49_999, "a higher number");
        let top = if forget { None } else { index.highest() };
        assert!(top == Some(expected));
    }

    #[kani::proof]
    #[kani::unwind(14)]
    fn room_draws_reach_every_number_seen() {
        a_room_is_added(false);
    }

    #[kani::proof]
    #[kani::unwind(14)]
    #[kani::should_panic]
    fn room_draws_stopping_early_are_noticed() {
        a_room_is_added(true);
    }
}
