//! Whom somebody means who is not in the same room, but in sight: `clearpath` in act.obj1.c, and
//! `get_char_linear`, `get_char_dir` and `can_see_linear` in act.info.c.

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
    pub there: Distance,
}

/// How far away somebody was seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distance {
    /// In the same room.
    Here,
    /// With so many rooms between, fewer than [`FURTHEST`]: 0 is next door.
    Ahead { way: Direction, between: usize },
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
    let ahead = Direction::ALL.into_iter();
    let ahead = ahead.flat_map(|way| distances(world, here, way));
    let all = [(Distance::Here, here)].into_iter().chain(ahead);
    first_of(view, finder, wanted, all)
}

/// The same, but only in this direction, and not in the same room.
pub fn in_sight_there(
    view: &impl View,
    finder: CharacterId,
    wanted: Wanted,
    way: Direction,
) -> Option<Spotted> {
    let world = view.world();
    let here = world.room_of(finder)?;
    first_of(view, finder, wanted, distances(world, here, way))
}

/// The first direction in which somebody sees this one, who is in another room.
pub fn seen_ahead(view: &impl View, finder: CharacterId, whom: CharacterId) -> Option<Direction> {
    let world = view.world();
    let (here, there) = (world.room_of(finder)?, world.room_of(whom)?);
    let mut ways = Direction::ALL.into_iter();
    let way = ways.find(|way| rooms_ahead(world, here, *way).any(|room| room == there))?;
    can_see(view, finder, whom).then_some(way)
}

fn distances(
    world: &World,
    here: RoomId,
    way: Direction,
) -> impl Iterator<Item = (Distance, RoomId)> {
    let rooms = (0..).zip(rooms_ahead(world, here, way));
    rooms.map(move |(between, room)| (Distance::Ahead { way, between }, room))
}

fn first_of(
    view: &impl View,
    finder: CharacterId,
    wanted: Wanted,
    rooms: impl Iterator<Item = (Distance, RoomId)>,
) -> Option<Spotted> {
    let world = view.world();
    let everybody = rooms.flat_map(|(there, room)| {
        let spotted = move |who| Spotted { who, there };
        world.people(room).map(spotted)
    });
    wanted.among(everybody, |Spotted { who, .. }| {
        let names = world.name_of(who);
        names.is_some_and(|names| is_named(wanted.name(), names)) && can_see(view, finder, who)
    })
}
