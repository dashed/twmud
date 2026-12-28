//! A room keeps its number and the draw range keeps every number it has seen.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use super::{Arena, NumberTaken, Room, RoomId, RoomNumber, enter};

#[derive(Debug, Default)]
pub(super) struct RoomIndex {
    present: BTreeMap<RoomNumber, RoomId>,
    draw: DrawRange,
}

// Removing a room only changes the index of present rooms. A number
// that was drawn yesterday can still be drawn today.
#[derive(Debug, Default)]
struct DrawRange {
    highest: Option<RoomNumber>,
}

impl DrawRange {
    fn include(&mut self, number: RoomNumber) {
        self.highest = self.highest.max(Some(number));
    }
}

impl RoomIndex {
    pub(super) fn all(&self) -> &BTreeMap<RoomNumber, RoomId> {
        &self.present
    }

    pub(super) fn highest(&self) -> Option<RoomNumber> {
        self.draw.highest
    }

    pub(super) fn add(
        &mut self,
        rooms: &mut Arena<Room>,
        room: Room,
    ) -> Result<RoomId, NumberTaken> {
        let number = room.number();
        let id = match self.present.entry(number) {
            Entry::Occupied(slot) => return Err(NumberTaken(*slot.get())),
            Entry::Vacant(slot) => *slot.insert(enter(rooms, room)),
        };
        self.draw.include(number);
        Ok(id)
    }

    pub(super) fn remove(&mut self, number: &RoomNumber) {
        self.present.remove(number);
    }
}

#[cfg(kani)]
mod proofs {
    use super::{DrawRange, RoomNumber};

    // One step from any previous draw range, even if all rooms have gone.
    fn a_room_is_added(forget: bool) {
        let before: Option<i64> = kani::any();
        let number = RoomNumber(kani::any());
        let mut draw = DrawRange {
            highest: before.map(RoomNumber),
        };
        let expected = match before {
            Some(old) if old > number.0 => RoomNumber(old),
            _ => number,
        };
        draw.include(number);
        kani::cover!(before.is_none(), "the first room");
        kani::cover!(before == Some(49_999) && number.0 == 0, "a lower number");
        kani::cover!(before == Some(0) && number.0 == 49_999, "a higher number");
        let top = if forget { None } else { draw.highest };
        assert!(top == Some(expected));
    }

    #[kani::proof]
    fn room_draws_reach_every_number_seen() {
        a_room_is_added(false);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn room_draws_stopping_early_are_noticed() {
        a_room_is_added(true);
    }
}
