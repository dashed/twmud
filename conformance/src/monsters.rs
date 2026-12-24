//! What monsters do in a small land, and whom they hate and fear, in the C++ server
//! (`drive/monsters.c`) and in `game`. What the two say of it must be the same, line for line.

use std::fmt::Write;
use std::path::Path;

use game::feelings;
use game::sight::{Rank, View};
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::flags::{AffectFlags, MonsterFlags};
use game::world::live::{CharacterId, Feeling, RoomId, Things, World};

use crate::commands::hex;
use crate::drive::Program;
use crate::places::set_flags;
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
}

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
}

impl<'a> Ours<'a> {
    pub fn new(scene: &'a Scene) -> Ours<'a> {
        Ours {
            scene,
            inner: telling::Ours::new(scene),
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
        for listener in self.scene.connections.iter().flatten() {
            for event in &read {
                if let Event::Read(who, text) = event
                    && who == listener
                {
                    lines.push(format!("read {who} \"{}\"", hex(text.as_bytes())));
                }
            }
        }
        lines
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
