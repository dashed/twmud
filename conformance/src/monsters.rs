//! What monsters do in a small land, and whom they hate and fear, in the C++ server
//! (`drive/monsters.c`) and in `game`. What the two say of it must be the same, line for line.

use std::borrow::Cow;
use std::fmt::Write;
use std::path::Path;

use game::calendar::{Clock, UnixTime};
use game::channels::log::LogLine;
use game::commands::Command;
use game::fight::{Blow, Flees, Missile, Strikes};
use game::hunt::Tracked;
use game::monsters::Procedure;
use game::pulse::Tick;
use game::random::{Chances, Random};
use game::sight::View;
use game::skills::Skill;
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::flags::{AffectFlags, DoorFlags, MonsterFlags};
use game::world::live::trail::{Goal, Quarry, Range, Ways};
use game::world::live::{CharacterId, Feeling, Gone, Here, RoomId, Things, World};
use game::world::number::{Direction, RoomNumber, ZoneNumber};
use game::zones::Sweeps;
use game::{feelings, following, hunt, looking, monsters, movement, recovery};

use crate::commands::hex;
use crate::drive::Program;
use crate::land;
use crate::movement::flag::ACT_ISNPC;
use crate::places::set_flags;
use crate::telling::{self, Event, Scene};

use abilities::Weather;

pub mod abilities;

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
    /// The program names a room by number or an item by its word.
    SentTo(usize, i64),
    SentFor(usize, usize, &'static str),
    /// A program has it look for a trail to what has this name.
    Tracks(usize, Tracked, &'static str),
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
    /// Follows this one from now on, and nobody is told.
    Follows(usize, usize),
    /// Obeys this one from now on, if it can: a spell.
    Charms(usize, usize),
    /// All monsters whose turn it is in this pulse have one.
    Turns(u16),
}

impl Happens {
    /// Those who have to be there for it.
    pub fn people(self) -> Vec<usize> {
        match self {
            Happens::Feels(who, _, whom)
            | Happens::Forgets(who, _, whom)
            | Happens::Hunts(who, whom)
            | Happens::Fights(who, Some(whom))
            | Happens::Follows(who, whom)
            | Happens::Charms(who, whom) => vec![who, whom],
            Happens::Dislikes(who, ..)
            | Happens::Forgiven(who)
            | Happens::Paralysed(who, _)
            | Happens::Leaves(who)
            | Happens::Seeks(who, ..)
            | Happens::SentTo(who, ..)
            | Happens::SentFor(who, ..)
            | Happens::Tracks(who, ..)
            | Happens::Turn(who)
            | Happens::Moves(who, _)
            | Happens::Fights(who, None) => vec![who],
            Happens::Returns(_) | Happens::Shut(..) | Happens::Peace(_) | Happens::Turns(_) => {
                vec![]
            }
        }
    }
}

/// What a monster does in its turn that is up to other parts of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Strikes,
    /// From behind.
    Stabs,
    Flees,
    /// Its procedure has its turn.
    Procedure,
    /// Its programs have theirs.
    Programs,
    /// Its programs hear of what it has seen.
    Remembers,
    /// It has gone to another room by itself: whoever follows somebody does not count. This is only for
    /// what comes of it, and where everybody is, is said anyway.
    Arrives,
    /// In a room that kills.
    Dies,
    /// It uses a spell or a skill, and what comes of that is not what this is about.
    SetsOff(Skill),
    /// Its procedure has said that this was its turn.
    Acts,
}

impl Deed {
    /// As the driver calls it.
    pub fn word(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Deed::Strikes => "struck",
            Deed::Stabs => "stabbed",
            Deed::Flees => "fled",
            Deed::Procedure => "procedure",
            Deed::Programs => "programs",
            Deed::Remembers => "remembered",
            Deed::Arrives => "arrived",
            Deed::Dies => "died",
            Deed::Acts => "acted",
            Deed::SetsOff(what) => return format!("sets-off-{}", what.number()).into(),
        })
    }
}

/// What comes of it the next time that somebody does this, if everybody whom it needs is still there.
#[derive(Clone, Copy, Debug)]
pub struct Consequence {
    pub of: Deed,
    pub by: usize,
    pub is: Happens,
}

/// What a scene has besides for the turns of its monsters.
#[derive(Clone, Debug, Default)]
pub struct Turns {
    /// For each character: what the procedure for its kind returns, if there is one. That of the first
    /// of a kind counts for all.
    pub procedures: Vec<Option<bool>>,
    /// Whoever strikes fights from then on, and so does whoever is struck, if they are awake.
    pub blows_land: bool,
    pub seed: u32,
    pub consequences: Vec<Consequence>,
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

    /// After [`Server::lay_out`].
    pub fn prepare(&mut self, scene: &Scene, turns: &Turns) {
        let mut requests = vec![
            "unplanned".to_string(),
            format!("seed {}", turns.seed),
            format!("blows {}", i32::from(turns.blows_land)),
        ];
        for (who, procedure) in turns.procedures.iter().enumerate() {
            let is_first = scene.land.characters[who].like.is_none();
            let answer = procedure.filter(|_| is_first).map(i32::from);
            requests.extend(answer.map(|answer| format!("procedure {who} {answer}")));
        }
        for Consequence { of, by, is } in &turns.consequences {
            let people = is.people();
            let needs: String = people.iter().map(|who| format!(" {who}")).collect();
            let (count, what) = (people.len(), self::requests(scene, *is).join(";"));
            requests.push(format!("when {} {by} {count}{needs} {what}", of.word()));
        }
        self.0.tell_all(&requests);
    }

    /// The next random number.
    pub fn draw(&mut self) -> i32 {
        self.0.ask("draw").parse().expect("a number")
    }

    pub fn kneels(&mut self, who: usize, name: &str) {
        self.0
            .tell(&format!("kneels {who} {}", hex(name.as_bytes())));
    }

    pub fn stops(&mut self, who: usize) {
        self.0.tell(&format!("stops {who}"));
    }

    pub fn happens(&mut self, scene: &Scene, what: Happens) {
        self.0.tell_all(&requests(scene, what));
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

/// What the driver is asked for.
fn requests(scene: &Scene, what: Happens) -> Vec<String> {
    let order = |who, line: String| {
        let words = format!("{line}\nreturn 1");
        format!("sends {who} {}", hex(words.as_bytes()))
    };
    vec![match what {
        Happens::Feels(who, feeling, whom) => format!("feels {who} {} {whom}", word(feeling)),
        Happens::Forgets(who, feeling, whom) => format!("forgets {who} {} {whom}", word(feeling)),
        Happens::Dislikes(who, feeling, what, which) => {
            format!("dislikes {who} {} {what} {which}", word(feeling))
        }
        Happens::Forgiven(who) => format!("forgiven {who}"),
        Happens::Paralysed(who, is) => format!("be {who} affected {}", affected(is).0),
        Happens::Leaves(who) => format!("leaves {who}"),
        Happens::Hunts(who, whom) => format!("hunts {who} {whom}"),
        Happens::Seeks(who, room, turns) => format!("seeks {who} {room} {turns}"),
        Happens::SentTo(who, room) => order(who, format!("SetHuntRoom(hunter, {room})")),
        Happens::SentFor(who, _, name) => {
            order(who, format!("SetHuntObj(hunter, GetObj(\"{name}\"))"))
        }
        Happens::Tracks(who, tracked, name) => {
            let command = match tracked {
                Tracked::Somebody => "mptrack",
                Tracked::Something => "mpotrack",
            };
            let command = Command::find(command.as_bytes()).expect("a command");
            let number = command.number().0;
            format!("tracks {who} {number} {}", hex(name.as_bytes()))
        }
        Happens::Turn(who) => format!("turn {who}"),
        Happens::Moves(who, room) => format!("moves {who} {room}"),
        Happens::Fights(who, whom) => format!("fights {who} {}", land::or_none(whom)),
        Happens::Shut(room, go, flags) => format!("shut {room} {} {}", go.number(), flags.0),
        Happens::Peace(is) => format!("peace {}", i32::from(is)),
        Happens::Follows(who, leader) => format!("follow {who} {leader}"),
        Happens::Charms(who, leader) => format!("charm {who} {leader}"),
        Happens::Turns(pulse) => format!("activity {pulse}"),
        Happens::Returns(who) => {
            let mut requests = scene.land.characters[who].returns(who);
            requests.extend(comes(scene, who));
            return requests;
        }
    }]
}

/// Each monster is of the kind of the one whom it is like, or of its own, and the server has place 0
/// for a player.
fn comes(scene: &Scene, who: usize) -> Vec<String> {
    let is = &scene.land.characters[who];
    let kind = match is.is_monster() {
        true => is.like.unwrap_or(who),
        false => 0,
    };
    let mut requests = vec![format!("be {who} kind {kind}")];
    if scene.connections.contains(&Some(who)) {
        requests.push(format!("connect {who}"));
    }
    requests
}

/// The same in the world of `game`.
pub struct Ours<'a> {
    scene: &'a Scene,
    inner: telling::Ours<'a>,
    weather: Weather,
    turns: Turns,
    /// Who did what to whom since the last time.
    deeds: Vec<(Deed, usize, Option<usize>)>,
}

impl<'a> Ours<'a> {
    pub fn new(scene: &'a Scene) -> Ours<'a> {
        Ours {
            scene,
            inner: telling::Ours::new(scene),
            weather: Weather::default(),
            turns: Turns::default(),
            deeds: Vec::new(),
        }
    }

    pub fn prepare(&mut self, turns: &Turns) {
        self.inner.random = telling::seeded(turns.seed);
        self.turns = turns.clone();
    }

    /// The next random number.
    pub fn draw(&mut self) -> i32 {
        self.inner.random.number(0, 1023)
    }

    /// Somebody does this, and what comes of it happens at once.
    fn does(
        &mut self,
        deed: Deed,
        who: CharacterId,
        whom: Option<CharacterId>,
    ) -> Result<Here, Gone> {
        let by = self.inner.land.number(who);
        let whom = whom.map(|whom| self.inner.land.number(whom));
        self.deeds.push((deed, by, whom));
        self.comes_of(deed, by);
        self.world().still_there(who)
    }

    fn comes_of(&mut self, deed: Deed, by: usize) {
        let comes = |all: &[Consequence]| all.iter().position(|one| (one.of, one.by) == (deed, by));
        while let Some(next) = comes(&self.turns.consequences) {
            let Consequence { is, .. } = self.turns.consequences.remove(next);
            if is.people().into_iter().all(|who| self.is_there(who)) {
                self.happens(is);
            }
        }
    }

    /// Whoever strikes fights from now on, if that is so here.
    fn lands(&mut self, who: CharacterId, whom: CharacterId) {
        if !self.turns.blows_land || who == whom {
            return;
        }
        for (one, other) in [(who, whom), (whom, who)] {
            let world = self.world_mut();
            if world.opponent(one).is_none() && (one == who || world.is_awake(one)) {
                world.start_fight(one, other).expect("both are there");
            }
        }
    }

    pub fn is_there(&self, who: usize) -> bool {
        let id = self.inner.land.characters[who];
        self.world().character(id).is_some()
    }

    pub fn kneels(&mut self, who: usize, name: &str) {
        let hunter = self.inner.land.characters[who];
        hunt::kneel(self, hunter, name.as_bytes());
    }

    pub fn stops(&mut self, who: usize) {
        let hunter = self.inner.land.characters[who];
        hunt::end(self.world_mut(), hunter, hunt::End::Tracking);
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
                following::part(self, who);
                let left = self.world_mut().extract_unsaved(who, Things::Go);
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
            Happens::SentTo(who, number) => {
                let (who, to) = (id(who), hunt::Destination::Room(RoomNumber(number)));
                hunt::is_sent_to(self.world_mut(), who, to);
            }
            Happens::SentFor(who, item, _) => {
                let to = hunt::Destination::Item(self.inner.land.items[item]);
                let who = id(who);
                hunt::is_sent_to(self.world_mut(), who, to);
            }
            Happens::Tracks(who, tracked, name) => {
                hunt::track(self, id(who), tracked, name.as_bytes());
            }
            Happens::Turn(who) => {
                // Nobody asks here whether they are gone.
                let _ = hunt::turn(self, id(who));
            }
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
            Happens::Peace(is) => self.world_mut().keeps_peace(is),
            Happens::Follows(who, leader) => {
                let (who, leader) = (id(who), id(leader));
                self.world_mut().follow(who, leader).expect("no circle");
            }
            Happens::Charms(who, leader) => {
                let (who, leader) = (id(who), id(leader));
                let charm = following::by_magic(self.world(), who, leader, Skill::Charm, 0);
                // Whoever cannot follow is not charmed.
                let _ = following::charm(self, who, leader, charm.expect("both are there"));
            }
            Happens::Turns(pulse) => monsters::turns(self, Tick(pulse.into())),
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
        let there: Vec<_> = there.collect();
        let mut lines: Vec<_> = there.iter().map(|who| self.hunter(*who)).collect();
        lines.extend(there.iter().map(|who| self.how(*who)));
        for (n, room) in self.inner.land.rooms.iter().enumerate() {
            let room = self.world().room(*room).expect("no room goes away");
            for (go, exit) in room.exits.iter() {
                if let Some(exit) = exit {
                    lines.push(format!("door {n} {} {}", go.number(), exit.flags.0));
                }
            }
        }
        for (deed, who, whom) in self.deeds.drain(..) {
            lines.push(format!("{} {who} {}", deed.word(), land::or_none(whom)));
        }
        for event in &read {
            if let Event::Log(text) = event {
                lines.push(format!("log \"{}\"", hex(text.as_bytes())));
            }
        }
        lines.extend(self.read(&read));
        lines
    }

    fn how(&self, who: usize) -> String {
        let id = self.inner.land.characters[who];
        let world = self.world();
        let is = world.character(id).expect("they are there");
        let (position, traits) = (is.life().position().number(), is.traits());
        let (alignment, ways) = (
            traits.alignment,
            traits.flags.0 & !ACT_ISNPC.cast_unsigned(),
        );
        let number =
            |who: Option<CharacterId>| land::or_none(who.map(|who| self.inner.land.number(who)));
        let (fights, follows) = (number(world.opponent(id)), number(world.leader(id)));
        format!(
            "{who} is {position} alignment {alignment} ways {ways} fights {fights} follows {follows}"
        )
    }

    fn hunter(&self, who: usize) -> String {
        let id = self.inner.land.characters[who];
        let number = |room| self.inner.land.room_number(room);
        // Whoever waits while they have a shape may be nowhere.
        let room = land::or_none(self.world().room_of(id).map(number));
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
        } else {
            let left = self.world().patience_left(id).expect("they are there");
            write!(line, " idle {left}").unwrap();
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

    fn night(&self, room: RoomId) -> bool {
        self.inner.night(room)
    }
}

impl Connections for Ours<'_> {
    fn attention(&self, who: CharacterId) -> Attention {
        self.inner.attention(who)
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

    fn keep(&mut self, line: LogLine<'_>) {
        self.inner.keep(line);
    }
}

impl Chances for Ours<'_> {
    fn random(&mut self) -> &mut impl Random {
        &mut self.inner.random
    }
}

// The ordinary names here all answer. A real zone refuses one in stories.
impl hunt::Tracking for Ours<'_> {
    fn keeps_from_hunters(&mut self, _: CharacterId) -> bool {
        false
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

impl movement::Arrives for Ours<'_> {
    fn look(&mut self, who: CharacterId) {
        looking::look(&mut self.inner, who, b"");
    }

    fn die(&mut self, who: CharacterId) {
        let _: Result<Here, Gone> = self.does(Deed::Dies, who, None);
        self.happens(Happens::Leaves(self.inner.land.number(who)));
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

    fn stumble(&mut self) -> Direction {
        unreachable!("nobody is drunk");
    }

    fn run_entry(&mut self, _: CharacterId) {}

    fn run_greetings(&mut self, who: CharacterId) {
        if self.world().leader(who).is_none() {
            self.comes_of(Deed::Arrives, self.inner.land.number(who));
        }
    }
}

impl Strikes for Ours<'_> {
    fn strikes(&mut self, who: CharacterId, whom: CharacterId, blow: Blow) -> Result<Here, Gone> {
        let deed = match blow {
            Blow::Plain => Deed::Strikes,
            Blow::Backstab => Deed::Stabs,
            Blow::OffHand | Blow::Missile => unreachable!("{blow:?} begins no fight"),
        };
        self.lands(who, whom);
        self.does(deed, who, Some(whom))
    }

    fn reaches(&mut self, _: CharacterId, _: CharacterId, _: Missile) {
        unreachable!("nobody throws anything");
    }
}

impl Flees for Ours<'_> {
    fn flees(&mut self, who: CharacterId) -> Result<Here, Gone> {
        self.does(Deed::Flees, who, None)
    }
}

impl Clock for Ours<'_> {
    fn now(&self) -> UnixTime {
        crate::world::NOW
    }
}

impl recovery::Scene for Ours<'_> {
    fn idles(&mut self, _: CharacterId) {
        unreachable!("no hour passes");
    }
}

impl monsters::Scene for Ours<'_> {
    fn procedure(&mut self, who: CharacterId) -> Result<Procedure, Gone> {
        let land = &self.scene.land;
        let number = self.inner.land.number(who);
        let kind = land.characters[number].like.unwrap_or(number);
        let Some(is_all) = self.turns.procedures[kind] else {
            return Ok(Procedure::Missing);
        };
        let here = self.does(Deed::Procedure, who, None)?;
        Ok(match is_all {
            true => Procedure::Everything(here),
            false => Procedure::GoesOn(here),
        })
    }

    fn runs_programs(&mut self, who: CharacterId) -> Result<Here, Gone> {
        self.does(Deed::Programs, who, None)
    }

    fn remembers(&mut self, who: CharacterId) -> Result<Here, Gone> {
        self.does(Deed::Remembers, who, None)
    }
}
