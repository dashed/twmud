//! The way from a room to somebody or somewhere in a small land, in the C++ server
//! (`drive/monsters.c`) and in `game`. What the two say of it must be the same.

use std::path::Path;

use game::world::flags::DoorFlags;
use game::world::live::trail::{Quarry, Range, Trail};
use game::world::number::Direction;

use crate::drive::Program;
use crate::land::{self, Land};

const HUNT_GLOBAL: i32 = 1;
const HUNT_THRU_DOORS: i32 = 2;

/// What a trail leads to. Rooms and characters count from 0.
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    Somebody(usize),
    Room(usize),
}

pub struct Server(Program);

impl Server {
    pub fn new(program: &Path) -> Server {
        Server(Program::new(program))
    }

    pub fn lay_out(&mut self, land: &Land) {
        self.0.tell_all(&land.requests());
    }

    pub fn shut(&mut self, room: usize, go: Direction, door: DoorFlags) {
        self.0
            .tell(&format!("shut {room} {} {}", go.number(), door.0));
    }

    pub fn moves(&mut self, who: usize, room: usize) {
        self.0.tell(&format!("moves {who} {room}"));
    }

    /// Where it leads, and every step of it. The same trail is used until there is another.
    pub fn trail(&mut self, from: usize, goal: Goal, range: Range) -> String {
        let goal = match goal {
            Goal::Somebody(who) => format!("who {who}"),
            Goal::Room(room) => format!("to {room}"),
        };
        let mut flags = 0;
        if range.ways.other_zones {
            flags |= HUNT_GLOBAL;
        }
        if range.ways.closed_doors {
            flags |= HUNT_THRU_DOORS;
        }
        self.0
            .ask(&format!("trail {from} {goal} {} {flags}", range.rooms))
    }

    pub fn next(&mut self, room: usize) -> Option<Direction> {
        let go = self.0.ask(&format!("next {room}")).parse().unwrap();
        Direction::from_number(go)
    }
}

/// The same in the world of `game`.
pub struct Ours<'a> {
    land: land::Ours<'a>,
    trail: Option<Trail>,
}

impl<'a> Ours<'a> {
    pub fn new(land: &'a Land) -> Ours<'a> {
        Ours {
            land: land::Ours::new(land),
            trail: None,
        }
    }

    pub fn shut(&mut self, room: usize, go: Direction, door: DoorFlags) {
        let room = self.land.world.room_mut(self.land.rooms[room]).unwrap();
        room.exits[go].as_mut().unwrap().flags = door;
    }

    pub fn moves(&mut self, who: usize, room: usize) {
        let (who, room) = (self.land.characters[who], self.land.rooms[room]);
        // Nobody here has a magic light or darkness that could fade.
        let _ = self.land.world.enter(who, room).unwrap();
    }

    pub fn trail(&mut self, from: usize, goal: Goal, range: Range) -> String {
        let quarry = match goal {
            Goal::Somebody(who) => Quarry::Somebody(self.land.characters[who]),
            Goal::Room(room) => Quarry::Room(self.land.rooms[room]),
        };
        self.trail = Trail::find(&self.land.world, self.land.rooms[from], quarry, range);
        let Some(trail) = &self.trail else {
            return "none".to_string();
        };
        let mut line = self.land.room_number(trail.goal().end).to_string();
        for (room, go) in trail.steps() {
            line += &format!(" {} {}", self.land.room_number(room), go.number());
        }
        line
    }

    pub fn next(&mut self, room: usize) -> Option<Direction> {
        let here = self.land.rooms[room];
        let go = self.trail.as_mut()?.next(&self.land.world, here);
        if go.is_none() {
            self.trail = None;
        }
        go
    }
}
