//! Somebody who walks through an exit, in the C++ server (`drive/movement.c`): a small
//! land that a test makes, all that happens there, and what is so then.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use rules::position::Position;
use serde_json::Value;

/// The flags of structs.h that matter here, each with its name there.
pub mod flag {
    pub const DARK: i64 = 1;
    pub const DEATH: i64 = 1 << 1;
    pub const INDOORS: i64 = 1 << 3;
    pub const TUNNEL: i64 = 1 << 8;
    pub const IMMORT_RM: i64 = 1 << 12;
    pub const GOD_RM: i64 = 1 << 13;
    pub const NO_SNEAK: i64 = 1 << 16;
    pub const BRUJAH_RM: i64 = 1 << 18;
    pub const ROOM: [i64; 8] = [
        DARK, DEATH, INDOORS, TUNNEL, IMMORT_RM, GOD_RM, NO_SNEAK, BRUJAH_RM,
    ];

    pub const EX_ISDOOR: i64 = 1;
    pub const EX_CLOSED: i64 = 2;
    pub const EX_SECRET: i64 = 8;

    pub const ACT_ISNPC: i64 = 1 << 3;
    pub const ACT_STAY_ZONE: i64 = 1 << 6;
    pub const ACT_IMMORTAL: i64 = 1 << 11;
    pub const ACT_ROAM: i64 = 1 << 12;
    pub const ACT_POLYSELF: i64 = 1 << 14;
    pub const ACT_LIQUID: i64 = 1 << 19;
    pub const ACT_HUGE: i64 = 1 << 22;
    pub const BODY: [i64; 7] = [
        ACT_ISNPC,
        ACT_STAY_ZONE,
        ACT_IMMORTAL,
        ACT_ROAM,
        ACT_POLYSELF,
        ACT_LIQUID,
        ACT_HUGE,
    ];

    pub const PLR_STEALTH: i64 = 1 << 6;
    pub const PLR_MASK: i64 = 1 << 13;
    pub const PLR_BRUJAH: i64 = 1 << 27;
    pub const PLAYER: [i64; 3] = [PLR_STEALTH, PLR_MASK, PLR_BRUJAH];

    pub const AFF_BLIND: i64 = 1;
    pub const AFF_INVISIBLE: i64 = 1 << 1;
    pub const AFF_DETECT_INVISIBLE: i64 = 1 << 3;
    pub const AFF_FLYING: i64 = 1 << 11;
    pub const AFF_PARALYSIS: i64 = 1 << 14;
    pub const AFF_INFRAVISION: i64 = 1 << 15;
    pub const AFF_WATERBREATH: i64 = 1 << 16;
    pub const AFF_SNEAK: i64 = 1 << 19;
    pub const AFF_HIDE: i64 = 1 << 20;
    pub const AFF_CHARM: i64 = 1 << 22;
    pub const AFF_TRUE_SIGHT: i64 = 1 << 25;
    pub const AFF_CONTINUAL_DARK: i64 = 1 << 28;
    pub const AFF_GREAT_SIGHT: i64 = 1 << 30;
    pub const AFF_CONTINUAL_LIGHT: i64 = 1 << 31;
    /// All but the last two, which end each other when they meet.
    pub const AFFECTED: [i64; 12] = [
        AFF_BLIND,
        AFF_INVISIBLE,
        AFF_DETECT_INVISIBLE,
        AFF_FLYING,
        AFF_PARALYSIS,
        AFF_INFRAVISION,
        AFF_WATERBREATH,
        AFF_SNEAK,
        AFF_HIDE,
        AFF_CHARM,
        AFF_TRUE_SIGHT,
        AFF_GREAT_SIGHT,
    ];

    pub const CLASS_THIEF: i64 = 8;
    pub const CLASS_PSI: i64 = 64;
}
/// Rooms and characters count from 0. The world's number of a room is [`FIRST_ROOM`] more.
#[derive(Clone, Debug, Default)]
pub struct Land {
    pub rooms: Vec<Room>,
    /// Each comes into its room after those before it.
    pub characters: Vec<Character>,
    /// Who follows whom, and who rides whom, in the order in which they began.
    pub follow: Vec<(usize, usize)>,
    pub mount: Vec<(usize, usize)>,
    /// What a program does after so many events.
    pub then: Vec<(usize, Then)>,
    /// Mazes are looked for, as the server does when it starts.
    pub mazes: bool,
}

pub const FIRST_ROOM: usize = 3001;

#[derive(Clone, Copy, Debug)]
pub enum Then {
    Go(usize, usize),
    Gone(usize),
}

#[derive(Clone, Debug, Default)]
pub struct Room {
    pub flags: i64,
    pub sector: usize,
    pub zone: i64,
    /// `moblim`
    pub limit: usize,
    pub night: bool,
    /// Rooms with the same one have the same name.
    pub name: usize,
    pub exits: [Option<Way>; 6],
}

#[derive(Clone, Debug)]
pub struct Way {
    pub to: Leads,
    pub flags: i64,
    pub keyword: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leads {
    To(usize),
    /// `NOWHERE`
    Nowhere,
    /// To the number of a room that is not there.
    Astray,
}

/// The words of flags are the server's own.
#[derive(Clone, Debug, Default)]
pub struct Character {
    pub room: usize,
    pub body: i64,
    pub flags: i64,
    pub affected: i64,
    pub trust: i64,
    pub sees_everybody: bool,
    pub invisible: i64,
    pub sees: i64,
    pub classes: i64,
    pub level: i64,
    pub position: i64,
    pub moves: i64,
    pub drunk: i64,
    pub attackers: i64,
    /// The kind of a monster, and its keywords.
    pub kind: i64,
    pub name: usize,
    pub hunting: bool,
    pub connected: bool,
    pub webbed: bool,
    pub shielded: bool,
    pub camouflaged: bool,
    pub chameleon: bool,
    pub has_boat: bool,
    pub has_lift: bool,
    pub fate: Fate,
}

/// What other parts of the game answer about somebody.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fate {
    pub special: bool,
    pub trap: bool,
    pub saves: bool,
    pub rides: bool,
    /// From 0 to 3.
    pub stumbles: usize,
}

/// What happened, in its order. `do_look` and the like are told by the name that the driver has for
/// them.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Another part of the game does something for somebody, or is asked about them.
    Part(String, usize, i64),
    Fall {
        rider: usize,
        mount: usize,
    },
    Tell(usize, String),
    Act {
        text: String,
        hide: bool,
        who: usize,
        other: Option<usize>,
        to: String,
    },
}

/// What is so in the end.
#[derive(Clone, Debug, PartialEq)]
pub struct After {
    pub people: Vec<Vec<usize>>,
    /// None are those who are gone.
    pub characters: Vec<Option<Now>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub leader: Option<usize>,
    pub mount: Option<usize>,
    pub rider: Option<usize>,
    pub position: i64,
    pub moves: i64,
    pub affected: i64,
    /// `web`, `shield` and `camouflage`.
    pub effects: Vec<String>,
    /// Room.Info.
    pub map: Value,
}

impl Character {
    /// A player who can walk some way.
    pub fn new(room: usize) -> Character {
        Character {
            room,
            position: Position::Standing as i64,
            moves: 100,
            kind: -1,
            ..Character::default()
        }
    }
}

impl Land {
    /// What the driver is told to make.
    fn requests(&self) -> Vec<String> {
        let mut all = vec!["new".to_string()];
        for room in &self.rooms {
            let Room {
                flags,
                sector,
                zone,
                limit,
                night,
                name,
                ..
            } = room;
            let night = i32::from(*night);
            all.push(format!(
                "room {flags} {sector} {zone} {limit} {night} {name}"
            ));
        }
        for (n, room) in self.rooms.iter().enumerate() {
            for (direction, way) in room.exits.iter().enumerate() {
                let Some(way) = way else { continue };
                let to = match way.to {
                    Leads::To(room) => room as i64,
                    Leads::Nowhere => -1,
                    Leads::Astray => -2,
                };
                let keyword = way.keyword.as_deref().unwrap_or_default();
                all.push(format!("exit {n} {direction} {to} {} {keyword}", way.flags));
            }
        }
        for (n, who) in self.characters.iter().enumerate() {
            all.push(format!("character {}", who.room));
            let kinds = [who.webbed, who.shielded, who.camouflaged, who.chameleon];
            let effects = (0..).zip(kinds).filter(|(_, has)| *has);
            let mut be = |what: &str, value: i64| all.push(format!("be {n} {what} {value}"));
            be("body", who.body);
            be("flags", who.flags);
            be("affected", who.affected);
            be("trust", who.trust);
            be("all_seeing", who.sees_everybody.into());
            be("invisible", who.invisible);
            be("sees", who.sees);
            be("classes", who.classes);
            be("level", who.level);
            be("position", who.position);
            be("moves", who.moves);
            be("drunk", who.drunk);
            be("attackers", who.attackers);
            be("kind", who.kind);
            be("name", who.name as i64);
            be("hunting", who.hunting.into());
            be("connected", who.connected.into());
            effects.for_each(|(effect, _)| be("effect", effect));
            let carried = [(who.has_boat, 22), (who.has_lift, 26)];
            let carried = carried.into_iter().filter(|(has, _)| *has);
            carried.for_each(|(_, kind)| be("carries", kind));
            be("special", who.fate.special.into());
            be("trap", who.fate.trap.into());
            be("saves", who.fate.saves.into());
            be("rides", who.fate.rides.into());
            be("stumbles", who.fate.stumbles as i64 + 1);
        }
        all.extend(
            self.follow
                .iter()
                .map(|(who, leader)| format!("follow {who} {leader}")),
        );
        all.extend(
            self.mount
                .iter()
                .map(|(who, mount)| format!("mount {who} {mount}")),
        );
        all.extend(self.then.iter().map(|(after, then)| match then {
            Then::Go(who, room) => format!("then {after} go {who} {room}"),
            Then::Gone(who) => format!("then {after} gone {who}"),
        }));
        all
    }
}

/// The C++ server's own functions.
pub struct Server {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Server {
    /// `program` is `drive/movement.c`, built.
    pub fn new(program: &Path) -> Server {
        let mut process = Command::new(program)
            .env("ASAN_OPTIONS", "detect_leaks=0:alloc_dealloc_mismatch=0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Server {
            input: process.stdin.take().unwrap(),
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
        }
    }

    /// `do_move`. An error says how the server ended.
    pub fn walk(&mut self, land: &Land, who: usize, way: usize) -> Result<Walked, String> {
        let mut requests = land.requests();
        if land.mazes {
            requests.push("mazes".to_string());
        }
        requests.push(format!("move {who} {}", way + 1));
        self.ask(&requests)?;
        if land.mazes {
            self.answer()?;
        }
        let answer = self.answer()?;
        let events = answer["events"].as_array().unwrap().iter().map(event);
        let characters = answer["characters"].as_array().unwrap().iter().map(now);
        Ok(Walked {
            events: events.collect(),
            after: After {
                people: answer["people"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(numbers)
                    .collect(),
                characters: characters.collect(),
            },
        })
    }

    /// For each, whether they see each, and whether they see the room that they are in.
    pub fn sights(&mut self, land: &Land) -> Sights {
        let mut requests = land.requests();
        requests.push("sees".to_string());
        self.ask(&requests).unwrap();
        let answer = self.answer().unwrap();
        let all: Vec<_> = numbers(&answer["sees"])
            .into_iter()
            .map(|n| n != 0)
            .collect();
        Sights {
            sees: all
                .chunks(land.characters.len())
                .map(<[bool]>::to_vec)
                .collect(),
            room: numbers(&answer["room"])
                .into_iter()
                .map(|n| n != 0)
                .collect(),
        }
    }

    pub fn mazes(&mut self, land: &Land) -> Vec<usize> {
        let mut requests = land.requests();
        requests.push("mazes".to_string());
        self.ask(&requests).unwrap();
        numbers(&self.answer().unwrap())
    }

    fn ask(&mut self, requests: &[String]) -> Result<(), String> {
        let text = requests.join("\n") + "\n";
        self.input
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string())
    }

    fn answer(&mut self) -> Result<Value, String> {
        let mut line = String::new();
        if self.output.read_line(&mut line).unwrap() == 0 || !line.ends_with('\n') {
            return Err(self.process.wait().unwrap().to_string());
        }
        Ok(serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}")))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Walked {
    pub events: Vec<Event>,
    pub after: After,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sights {
    pub sees: Vec<Vec<bool>>,
    pub room: Vec<bool>,
}

fn one(value: &Value) -> Option<usize> {
    let number = value.as_i64().unwrap();
    (number >= 0).then_some(number as usize)
}

fn numbers(list: &Value) -> Vec<usize> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|n| one(n).unwrap())
        .collect()
}

fn text(hex: &Value) -> Vec<u8> {
    crate::commands::unhex(hex.as_str().unwrap())
}

fn event(event: &Value) -> Event {
    let name = event[0].as_str().unwrap();
    let who = one(&event[1]).unwrap_or(usize::MAX);
    let read = |hex| String::from_utf8(text(hex)).unwrap();
    match name {
        "tell" => Event::Tell(who, read(&event[2])),
        "act" => Event::Act {
            text: read(&event[2]),
            hide: event[3].as_bool().unwrap(),
            who,
            other: one(&event[4]),
            to: event[5].as_str().unwrap().to_string(),
        },
        "fall" => Event::Fall {
            rider: who,
            mount: one(&event[2]).unwrap(),
        },
        _ => Event::Part(name.to_string(), who, event[2].as_i64().unwrap_or(0)),
    }
}

fn now(character: &Value) -> Option<Now> {
    if character.is_null() {
        return None;
    }
    let number = |name: &str| character[name].as_i64().unwrap();
    let effects = character["effects"].as_array().unwrap().iter();
    let map = text(&character["map"]);
    let map = map.strip_prefix(b"Room.Info ").unwrap();
    Some(Now {
        leader: one(&character["leader"]),
        mount: one(&character["mount"]),
        rider: one(&character["rider"]),
        position: number("position"),
        moves: number("moves"),
        affected: number("affected"),
        effects: effects.map(|e| e.as_str().unwrap().to_string()).collect(),
        map: serde_json::from_slice(map).unwrap(),
    })
}
