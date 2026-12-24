//! Whom somebody means who is not in the same room, but in sight: `clearpath` in act.obj1.c, and
//! `get_char_linear` in act.info.c.

use std::iter::successors;

use super::{Wanted, is_named};
use crate::sight::{View, can_see};
use crate::world::flags::DoorFlags;
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::Direction;

/// So many rooms ahead people are still seen.
pub const FURTHEST: usize = 6;

/// Where somebody was seen from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spotted {
    pub who: CharacterId,
    /// Whoever is in the same room is north, as the server has it.
    pub way: Direction,
    /// How many rooms ahead. 0 is the same room.
    pub rooms: usize,
}

/// The rooms that one sees from here in this direction, the nearest first. A closed door ends it, and
/// so does an exit that is only one way, or that leads into another zone.
pub fn rooms_ahead(world: &World, from: RoomId, way: Direction) -> impl Iterator<Item = RoomId> {
    let next = move |room: &RoomId| room_ahead(world, *room, way);
    successors(next(&from), next).take(FURTHEST)
}

fn room_ahead(world: &World, from: RoomId, way: Direction) -> Option<RoomId> {
    let here = world.room(from)?;
    let exit = here.exits[way].as_ref()?;
    let ahead = world.find_room(exit.to)?;
    let there = world.room(ahead)?;
    let back = there.exits[way.opposite()].as_ref()?;
    let is_open = !exit.flags.has(DoorFlags::CLOSED)
        && (exit.flags.has(DoorFlags::ISDOOR) || exit.flags.0 <= 0);
    // For the server an exit to room 0 leads nowhere.
    let leads = |exit: i64, to: i64| exit == to && to > 0;
    let both_ways = leads(back.to.0, here.number().0) && exit.to.0 > 0;
    (is_open && both_ways && here.zone == there.zone).then_some(ahead)
}

/// Somebody whom the finder sees in the same room, or in sight from there. Whoever is north comes
/// before those east, and the nearest first.
pub fn in_sight(view: &impl View, finder: CharacterId, wanted: Wanted) -> Option<Spotted> {
    let world = view.world();
    let here = world.room_of(finder)?;
    let ahead = Direction::ALL.into_iter().flat_map(|way| {
        let rooms = (1..).zip(rooms_ahead(world, here, way));
        rooms.map(move |(rooms, room)| (way, rooms, room))
    });
    let all = [(Direction::North, 0, here)].into_iter().chain(ahead);
    let everybody = all.flat_map(|(way, rooms, room)| {
        let spotted = move |who| Spotted { who, way, rooms };
        world.people(room).map(spotted)
    });
    wanted.among(everybody, |Spotted { who, .. }| {
        let names = world.name_of(who);
        names.is_some_and(|names| is_named(wanted.name(), names)) && can_see(view, finder, who)
    })
}
