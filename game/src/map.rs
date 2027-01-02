//! What the map of a player's client may show of a room: `Room.Info` of GMCP, in `gmcp.c`. It is no
//! more than `look`, `exits`, `terrain`, `time` and `weather` tell. Whether they see the room at all is up to
//! [`crate::sight::sees_room`]; if not, the map shows nothing.
//!
//! The map gives the number and terrain of a maze room to gods only.

use std::collections::BTreeSet;

use crate::calendar::weather::Report;
use crate::find::first_letters;
use crate::sight::{View, can_see_room, is_immortal};
use crate::world::code::Sector;
use crate::world::flags::DoorFlags;
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::{Direction, RoomNumber};
use crate::world::template::{Exit, Room};

/// The map knows the mazes found at boot and what the sky is doing now.
/// The clock is independent of the light by which a player can see.
pub trait Survey: View {
    fn mazes(&self) -> &BTreeSet<RoomNumber>;
    fn weather_report(&self) -> Report;
}

/// What the map shows of the room that somebody is in, besides its name and its zone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub place: Option<Place>,
    pub exits: Vec<(Direction, ShownExit)>,
}

/// Only a room that can be placed on the map carries terrain. A sector
/// called Inside and a room marked indoors are independent in this world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub number: RoomNumber,
    pub sector: Option<Sector>,
    pub outdoors: Option<Report>,
}

/// An exit as the map has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownExit {
    /// The number of the room behind it, if that may be told.
    pub to: Option<RoomNumber>,
    /// What the door is called.
    pub door: Option<Vec<u8>>,
    pub closed: bool,
}

/// What somebody's map shows now, or nothing if they do not see where they are.
pub fn shown(view: &impl Survey, who: CharacterId) -> Option<Shown> {
    if !can_see_room(view, who) {
        return None;
    }
    let world = view.world();
    let at = world.room_of(who)?;
    let room = world.room(at)?;
    let immortal = is_immortal(world.character(who)?, &view.world().rank(who));
    let exit = |exit: &Exit| {
        let has = |flag| exit.flags.has(flag);
        let closed = has(DoorFlags::CLOSED);
        let name = exit
            .keyword
            .present()
            .map(|name| first_letters(name).to_vec());
        if closed && !immortal {
            // What `look` in this direction calls closed.
            let door = name.filter(|name| name != b"secret" && !has(DoorFlags::SECRET))?;
            return Some(ShownExit {
                to: None,
                door: Some(door),
                closed,
            });
        }
        let door = match name {
            None if closed => Some(Vec::new()),
            name => name.filter(|_| closed || has(DoorFlags::ISDOOR)),
        };
        let to = world.find_room(exit.to).filter(|to| {
            immortal || (view.light(*to).shows_people() && !view.mazes().contains(&exit.to))
        });
        Some(ShownExit {
            to: to.map(|_| exit.to),
            door,
            closed,
        })
    };
    let exits = room.exits.iter();
    let exits = exits.filter_map(|(direction, way)| {
        let way = way.as_ref().filter(|way| way.to != RoomNumber::NOWHERE)?;
        Some((direction, exit(way)?))
    });
    Some(Shown {
        place: number(view, who).map(|number| Place {
            number,
            sector: room.sector.known(),
            outdoors: world.outdoors(who).then(|| view.weather_report()),
        }),
        exits: exits.collect(),
    })
}

/// The number that may go in a map or a notice of death. A death can be
/// reported even to somebody who could no longer see the room.
pub fn number(view: &impl Survey, who: CharacterId) -> Option<RoomNumber> {
    let world = view.world();
    let at = world.room(world.room_of(who)?)?.number();
    let immortal = is_immortal(world.character(who)?, &world.rank(who));
    (immortal || !view.mazes().contains(&at)).then_some(at)
}

/// The rooms of all mazes: `gmcp_boot`. A maze is a group of rooms with the same name and
/// description that lead into each other, in which some exit does not lead back the opposite way.
pub fn mazes(world: &World) -> BTreeSet<RoomNumber> {
    let rooms: Vec<(RoomId, &Room)> = world.rooms().collect();
    let place = |to| {
        rooms
            .binary_search_by_key(&to, |(_, room)| room.number())
            .ok()
    };
    let look = |i: usize| (&rooms[i].1.name, &rooms[i].1.description);
    // Each exit of a room that leads to one with the same look, or back to itself.
    let alike = |i: usize| {
        let exits = rooms[i].1.exits.iter();
        let to = exits.filter_map(move |(way, exit)| Some((way, place(exit.as_ref()?.to)?)));
        to.filter(move |(_, j)| look(*j) == look(i))
    };

    let mut neighbours = vec![Vec::new(); rooms.len()];
    for i in 0..rooms.len() {
        for (_, j) in alike(i) {
            neighbours[i].push(j);
            neighbours[j].push(i);
        }
    }
    let mut mazes = BTreeSet::new();
    let mut seen = vec![false; rooms.len()];
    for first in 0..rooms.len() {
        if seen[first] {
            continue;
        }
        seen[first] = true;
        let mut group = vec![first];
        let mut next = 0;
        while let Some(i) = group.get(next).copied() {
            next += 1;
            for j in neighbours[i].iter().copied() {
                if !std::mem::replace(&mut seen[j], true) {
                    group.push(j);
                }
            }
        }
        let leads_back = |i: usize| {
            alike(i).all(|(way, j)| {
                let back = rooms[j].1.exits[way.opposite()].as_ref();
                back.is_some_and(|back| back.to == rooms[i].1.number())
            })
        };
        if group.len() > 1 && !group.iter().all(|i| leads_back(*i)) {
            mazes.extend(group.iter().map(|i| rooms[*i].1.number()));
        }
    }
    mazes
}
