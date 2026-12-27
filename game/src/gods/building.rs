//! The rooms and zones that a god builds.

use std::ops::RangeInclusive;

use crate::commands::long_number;
use crate::telling::{Telling, padded};
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::{Direction, RoomNumber, ZoneNumber};
use crate::world::template::LAST_ROOM;

/// The number of the zone in the list. Its label in the file plays no part.
fn zone(world: &World, number: i64) -> Option<ZoneNumber> {
    let n = u16::try_from(number).ok()?;
    world.zones().get(usize::from(n))?;
    Some(ZoneNumber(n))
}

/// A zone begins after the last room of the previous one, or at zero.
fn room_numbers(before: Option<RoomNumber>, last: RoomNumber) -> RangeInclusive<i64> {
    let bottom = before.map_or(0, |room| room.0.saturating_add(1));
    bottom..=last.0
}

/// Show also uses these numbers for things and monsters, which may have other limits.
pub(super) fn bounds(world: &World, zone: i32) -> Option<RangeInclusive<i64>> {
    let place = usize::try_from(zone).ok()?;
    let top = world.zones().get(place)?.last_room;
    let before = world.zones()[..place].last().map(|one| one.last_room);
    Some(room_numbers(before, top))
}

fn includes(before: Option<RoomNumber>, last: RoomNumber, number: RoomNumber) -> bool {
    (RoomNumber::VOID..=LAST_ROOM).contains(&number)
        && room_numbers(before, last).contains(&number.0)
}

/// One way into a different zone. Even a hidden or closed door counts.
fn way_out(world: &World, from: RoomId, way: Direction, here: ZoneNumber) -> Option<Vec<u8>> {
    let room = world.room(from)?;
    let to = room.exits[way].as_ref()?.to;
    let there = world.room(world.find_room(to)?)?.zone;
    if here == there {
        return None;
    }
    let name = world.zones().get(usize::from(there.0))?.name.as_bytes();
    let mut line = format!("{:15} {:15} ", room.number().0, to.0).into_bytes();
    padded(&mut line, &name[..name.len().min(26)], 26);
    line.extend(b"\n\r");
    Some(line)
}

/// `zexit NUMBER` in act.wizard.c, in room order and then direction order.
pub fn zexit(game: &mut impl Telling, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let Some(here) = long_number(argument).and_then(|n| zone(world, n)) else {
        return game.tell(who, "That is not a valid zone number\n\r");
    };
    let index = usize::from(here.0);
    let last = world.zones()[index].last_room;
    let before = world.zones()[..index].last().map(|one| one.last_room);
    let rooms = world
        .rooms()
        .filter(|(_, room)| includes(before, last, room.number()));
    let rooms: Vec<_> = rooms.map(|(id, _)| id).collect();
    game.tell(
        who,
        "          From  |         To    | Zone Connected To\n\r",
    );
    for from in rooms {
        for way in Direction::ALL {
            if let Some(line) = way_out(game.world(), from, way, here) {
                game.tell(who, &line);
            }
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::{LAST_ROOM, RoomNumber, includes};

    #[kani::proof]
    fn neighbouring_zones_share_no_room_and_leave_no_gap() {
        let middle = RoomNumber(kani::any());
        let last = RoomNumber(kani::any());
        let room = RoomNumber(kani::any());
        let first = includes(None, middle, room);
        let second = includes(Some(middle), last, room);
        let possible = (RoomNumber::VOID..=LAST_ROOM).contains(&room);
        assert!(!(first && second));
        assert!((first || second) == (possible && room <= middle.max(last)));
        if possible && room == middle {
            assert!(first);
        }
        if possible && room == last && middle < last {
            assert!(second);
        }
        kani::cover!(room == RoomNumber::VOID && first, "the first room of all");
        kani::cover!(room == last && second, "the last room of the second zone");
        kani::cover!(room == LAST_ROOM && second, "the last possible room");
        kani::cover!(middle.0 == i64::MAX && first, "a boundary beyond the world");
        kani::cover!(middle > last && !second, "a zone with no rooms");
    }

    #[kani::proof]
    #[kani::should_panic]
    fn stopping_before_the_last_room_loses_its_exits() {
        let top = RoomNumber(399);
        let shown = includes(Some(RoomNumber(180)), top, top);
        kani::cover!(shown, "a way out in the last room");
        assert!(!shown);
    }
}
