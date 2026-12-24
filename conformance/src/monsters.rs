//! What monsters do in a small land, and whom they hate and fear, in the C++ server
//! (`drive/monsters.c`) and in `game`. What the two say of it must be the same, line for line.

use std::fmt::Write;
use std::path::Path;

use game::peace::Peace;
use game::sight::{Rank, View};
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::flags::{AffectFlags, DoorFlags, MonsterFlags};
use game::world::live::trail::{Goal, Quarry, Range, Ways};
use game::world::live::{CharacterId, Feeling, RoomId, Things, World};
use game::world::number::{Direction, ZoneNumber};
use game::zones::Sweeps;
use game::{feelings, hunt, looking, movement};

use crate::commands::hex;
use crate::drive::Program;
use crate::land;
use crate::places::set_flags;
use crate::random::Prepared;
use crate::telling::{self, Event, Scene};

/// Something that happens. Characters count from 0. Who is not there at the time, or there already
/// when they should return, does nothing.
#[derive(Clone, Copy, Debug)]
pub enum Happens {
    Feels(usize, Feeling, usize),
    Forgets(usize, Feeling, usize),
    /// About all who are like that: `OP_*`, and the number for it.
    Dislikes(usize, Feeling, i32, i32),
    Forgiven(usize),
    Paralysed(usize, bool),
    Leaves(usize),
    Returns(usize),
    /// Begins to hunt this one, if it hunts nobody.
    Hunts(usize, usize),
    /// Follows a trail to this room, for so many turns.
    Seeks(usize, usize, i16),
    /// Has a turn, in which it may hunt.
    Turn(usize),
    /// Is in this room from now on.
    Moves(usize, usize),
    /// Fights this one from now on, or nobody.
    Fights(usize, Option<usize>),
    /// The way out of this room is like that now.
    Shut(usize, Direction, DoorFlags),
    /// Whether peaceful rooms are peaceful.
    Peace(bool),
}

const MAX_ROOMS: i32 = 10_000;

fn word(feeling: Feeling) -> &'static str {
    match feeling {
        Feeling::Hate => "hate",
        Feeling::Fear => "fear",
    }
}

fn affected(paralysed: bool) -> AffectFlags {
    if paralysed {
        AffectFlags::PARALYSIS
    } else {
        AffectFlags(0)
    }
}

pub struct Server(Program);

impl Server {
    pub fn new(program: &Path) -> Server {
        Server(Program::new(program))
    }

    pub fn lay_out(&mut self, scene: &Scene) {
        let mut requests = scene.land.requests();
        requests.push(format!("kinds {}", scene.land.characters.len()));
        requests.push("peace 1".to_string());
        let numbers = 0..scene.land.characters.len();
        requests.extend(numbers.flat_map(|who| comes(scene, who)));
        self.0.tell_all(&requests);
    }

    pub fn happens(&mut self, scene: &Scene, what: Happens) {
        let request = match what {
            Happens::Feels(who, feeling, whom) => format!("feels {who} {} {whom}", word(feeling)),
            Happens::Forgets(who, feeling, whom) => {
                format!("forgets {who} {} {whom}", word(feeling))
            }
            Happens::Dislikes(who, feeling, what, which) => {
                format!("dislikes {who} {} {what} {which}", word(feeling))
            }
            Happens::Forgiven(who) => format!("forgiven {who}"),
            Happens::Paralysed(who, is) => format!("be {who} affected {}", affected(is).0),
            Happens::Leaves(who) => format!("leaves {who}"),
            Happens::Hunts(who, whom) => format!("hunts {who} {whom}"),
            Happens::Seeks(who, room, turns) => format!("seeks {who} {room} {turns}"),
            Happens::Turn(who) => format!("turn {who}"),
            Happens::Moves(who, room) => format!("moves {who} {room}"),
            Happens::Fights(who, whom) => format!("fights {who} {}", land::or_none(whom)),
            Happens::Shut(room, go, flags) => format!("shut {room} {} {}", go.number(), flags.0),
            Happens::Peace(is) => format!("peace {}", i32::from(is)),
            Happens::Returns(who) => {
                let mut requests = scene.land.characters[who].returns(who);
                requests.extend(comes(scene, who));
                return self.0.tell_all(&requests);
            }
        };
        self.0.tell(&request);
    }

    pub fn feelings(&mut self) -> Vec<String> {
        self.0.lines("feelings")
    }

    pub fn hunters(&mut self) -> Vec<String> {
        self.0.lines("hunters")
    }

    pub fn is_humanoid(&mut self, who: usize) -> bool {
        self.0.ask(&format!("humanoid {who}")) != "0"
    }

    /// The pulse ends, and with it the memory of whoever left in it goes back.
    pub fn over(&mut self) {
        self.0.tell("over");
    }

    /// The procedure of a mage has its turn. Whether it did something.
    pub fn casts(&mut self, who: usize) -> bool {
        self.0.ask(&format!("casts {who}")) != "0"
    }
}

/// Each monster is of a kind of its own, and the server has place 0 for a player.
fn comes(scene: &Scene, who: usize) -> Vec<String> {
    let is_monster = scene.land.characters[who].is_monster();
    let mut requests = vec![format!(
        "be {who} kind {}",
        if is_monster { who } else { 0 }
    )];
    if scene.connections.contains(&Some(who)) {
        requests.push(format!("connect {who}"));
    }
    requests
}

/// The same in the world of `game`.
pub struct Ours<'a> {
    scene: &'a Scene,
    inner: telling::Ours<'a>,
    has_peace: bool,
    /// Who struck whom since the last time.
    struck: Vec<(usize, usize)>,
}

impl<'a> Ours<'a> {
    pub fn new(scene: &'a Scene) -> Ours<'a> {
        Ours {
            scene,
            inner: telling::Ours::new(scene),
            has_peace: true,
            struck: Vec::new(),
        }
    }

    pub fn is_there(&self, who: usize) -> bool {
        let id = self.inner.land.characters[who];
        self.world().character(id).is_some()
    }

    pub fn happens(&mut self, what: Happens) {
        let id = |who: usize| self.inner.land.characters[who];
        match what {
            Happens::Feels(who, feeling, whom) => {
                let (who, whom) = (id(who), id(whom));
                feelings::begin(self, feeling, who, whom);
            }
            Happens::Forgets(who, feeling, whom) => {
                let (who, whom) = (id(who), id(whom));
                self.world_mut().stops_feeling(feeling, who, whom);
            }
            Happens::Dislikes(who, feeling, what, which) => {
                let who = id(who);
                let learns = match feeling {
                    Feeling::Hate => World::learns_to_hate,
                    Feeling::Fear => World::learns_to_fear,
                };
                assert!(learns(self.world_mut(), who, what, which));
            }
            Happens::Forgiven(who) => {
                let who = id(who);
                self.world_mut().is_forgiven(who);
            }
            Happens::Paralysed(who, is) => {
                let who = id(who);
                set_flags(self.world_mut(), who, affected(is));
            }
            Happens::Leaves(who) => {
                let who = id(who);
                let left = self.world_mut().extract_character(who, Things::Go);
                assert!(left.is_ok());
            }
            Happens::Returns(who) => self.inner.land.returns(who),
            Happens::Hunts(who, whom) => hunt::begin(self, id(who), id(whom)),
            Happens::Seeks(who, room, turns) => {
                let (who, room) = (id(who), self.inner.land.rooms[room]);
                let range = Range {
                    ways: Ways {
                        closed_doors: true,
                        other_zones: true,
                    },
                    rooms: MAX_ROOMS,
                };
                let quarry = Quarry::Room(room);
                self.world_mut().begins_to_hunt(who, quarry, range, turns);
            }
            Happens::Turn(who) => hunt::turn(self, id(who)),
            Happens::Moves(who, room) => {
                let (who, room) = (id(who), self.inner.land.rooms[room]);
                // Nobody here has a magic light or darkness that could fade.
                let _ = self.world_mut().enter(who, room).unwrap();
            }
            Happens::Fights(who, whom) => {
                let (who, whom) = (id(who), whom.map(id));
                self.world_mut().stop_fight(who);
                if let Some(whom) = whom {
                    self.world_mut().start_fight(who, whom).unwrap();
                }
            }
            Happens::Shut(room, go, flags) => {
                let room = self.inner.land.rooms[room];
                let room = self.world_mut().room_mut(room).unwrap();
                room.exits[go].as_mut().unwrap().flags = flags;
            }
            Happens::Peace(is) => self.has_peace = is,
        }
    }

    /// Whether `who` would attack or flee from `whom` now.
    pub fn feels(&self, who: usize, feeling: Feeling, whom: usize) -> bool {
        let id = |who: usize| self.inner.land.characters[who];
        self.world().feels(feeling, id(who), id(whom))
    }

    pub fn feelings(&mut self) -> Vec<String> {
        let read = self.inner.happened();
        let all = self.scene.land.characters.len();
        let there: Vec<_> = (0..all).filter(|who| self.is_there(*who)).collect();
        let mut lines: Vec<_> = there.iter().map(|who| self.line(*who, &there)).collect();
        lines.extend(self.read(&read));
        lines
    }

    /// What everybody has read, in the order in which they are connected.
    fn read(&self, events: &[Event]) -> Vec<String> {
        let mut lines = Vec::new();
        for listener in self.scene.connections.iter().flatten() {
            for event in events {
                if let Event::Read(who, text) = event
                    && who == listener
                {
                    lines.push(format!("read {who} \"{}\"", hex(text.as_bytes())));
                }
            }
        }
        lines
    }

    pub fn hunters(&mut self) -> Vec<String> {
        let read = self.inner.happened();
        let all = 0..self.scene.land.characters.len();
        let there = all.filter(|who| self.is_there(*who));
        let mut lines: Vec<_> = there.map(|who| self.hunter(who)).collect();
        for (n, room) in self.inner.land.rooms.iter().enumerate() {
            let room = self.world().room(*room).expect("no room goes away");
            for (go, exit) in room.exits.iter() {
                if let Some(exit) = exit {
                    lines.push(format!("door {n} {} {}", go.number(), exit.flags.0));
                }
            }
        }
        for (who, whom) in self.struck.drain(..) {
            lines.push(format!("struck {who} {whom}"));
        }
        lines.extend(self.read(&read));
        lines
    }

    fn hunter(&self, who: usize) -> String {
        let id = self.inner.land.characters[who];
        let number = |room| self.inner.land.room_number(room);
        let room = number(self.world().room_of(id).expect("everybody is somewhere"));
        let is = self.world().character(id).expect("they are there");
        let roams = i32::from(is.traits().flags.has(MonsterFlags::ROAM));
        let mut line = format!("{who} in {room} roams {roams}");
        if let Some(hunt) = self.world().hunt_of(id) {
            let (trail, patience) = (hunt.trail(), hunt.patience());
            let Goal { quarry, end } = trail.goal();
            let whom = match quarry {
                Quarry::Somebody(whom) => self.inner.land.number(whom) as i64,
                Quarry::Room(_) => -1,
            };
            write!(line, " hunts {whom} to {} for {patience} by", number(end)).unwrap();
            for (room, go) in trail.steps() {
                write!(line, " {} {}", number(room), go.number()).unwrap();
            }
        }
        line
    }

    pub fn is_humanoid(&self, who: usize) -> bool {
        let id = self.inner.land.characters[who];
        self.world().character(id).unwrap().is_humanoid()
    }

    fn line(&self, who: usize, there: &[usize]) -> String {
        let id = self.inner.land.characters[who];
        let is = self.world().character(id).expect("they are there");
        let mut line = who.to_string();
        for (word, dislikes, flag) in [
            ("hateful", is.feelings().hates(), MonsterFlags::HATEFUL),
            ("afraid", is.feelings().fears(), MonsterFlags::AFRAID),
        ] {
            write!(line, " {word} {}", i32::from(is.traits().flags.has(flag))).unwrap();
            for (name, whom) in dislikes.people() {
                let whom = whom.map_or(-1, |whom| self.inner.land.number(whom) as i64);
                write!(line, " {whom}:\"{}\"", hex(name)).unwrap();
            }
        }
        for whom in there {
            let [hates, fears] = Feeling::ALL.map(|feeling| self.feels(who, feeling, *whom));
            write!(line, " {}{}", i32::from(hates), i32::from(fears)).unwrap();
        }
        line
    }
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        self.inner.world()
    }

    fn rank(&self, who: CharacterId) -> Rank {
        self.inner.rank(who)
    }

    fn night(&self, room: RoomId) -> bool {
        self.inner.night(room)
    }
}

impl Connections for Ours<'_> {
    fn attention(&self, who: CharacterId) -> Attention {
        self.inner.attention(who)
    }

    fn sees_colors(&self, who: CharacterId) -> bool {
        self.inner.sees_colors(who)
    }

    fn playing(&self) -> Vec<CharacterId> {
        self.inner.playing()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        self.inner.send(who, text);
    }

    fn watches(&self, who: CharacterId) -> bool {
        self.inner.watches(who)
    }

    fn noticed(&mut self, who: CharacterId, what: Noticed) {
        self.inner.noticed(who, what);
    }

    fn log(&mut self, text: &[u8]) {
        self.inner.log(text);
    }
}

impl Stage for Ours<'_> {
    fn world_mut(&mut self) -> &mut World {
        &mut self.inner.land.world
    }
}

impl Sweeps for Ours<'_> {
    fn wake(&mut self, zone: ZoneNumber) {
        self.inner.wake(zone);
    }
}

/// Only what a hunter meets on the way: they are neither drunk nor in a web, and nobody rides.
impl movement::Scene for Ours<'_> {
    fn special(&mut self, _: CharacterId, _: Direction) -> bool {
        false
    }

    fn trap(&mut self, _: CharacterId, _: Direction) -> bool {
        false
    }

    fn breaks_free(&mut self, _: CharacterId) -> bool {
        unreachable!("nobody is in a web");
    }

    fn stays_mounted(&mut self, _: CharacterId) -> bool {
        unreachable!("nobody rides");
    }

    fn stumble(&mut self) -> Direction {
        unreachable!("nobody is drunk");
    }

    fn fall_off(&mut self, _: CharacterId, _: CharacterId) {
        unreachable!("nobody rides");
    }

    fn look(&mut self, who: CharacterId) {
        // Only somebody who searches for hidden doors as they look needs a number.
        looking::look(&mut self.inner, &mut Prepared::new(&[]), who, b"");
    }

    fn die(&mut self, _: CharacterId) {
        unreachable!("no trail leads into a room that kills");
    }

    fn run_entry(&mut self, _: CharacterId) {}

    fn run_greetings(&mut self, _: CharacterId) {}

    fn wait(&mut self, _: CharacterId) {}
}

impl Peace for Ours<'_> {
    fn has_peace(&self) -> bool {
        self.has_peace
    }
}

impl hunt::Scene for Ours<'_> {
    fn strikes(&mut self, who: CharacterId, whom: CharacterId) {
        let [who, whom] = [who, whom].map(|who| self.inner.land.number(who));
        self.struck.push((who, whom));
    }
}
