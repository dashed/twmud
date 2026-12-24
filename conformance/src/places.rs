//! Who and what is where, in the C++ server (`drive/places.c`): what a test has happen, and all
//! that there is after it, from both ends.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::Value;

// structs.h
pub const LIGHT: i64 = 1; // ITEM_LIGHT
pub const WEAPON: i64 = 5; // ITEM_WEAPON
pub const WORN: i64 = 11; // ITEM_WORN
pub const CONTAINER: i64 = 15; // ITEM_CONTAINER
pub const HITNDAM: i64 = 40; // APPLY_HITNDAM
pub const ARMOR_CLASS: i64 = 17; // APPLY_AC
pub const FLAGS: i64 = 29; // APPLY_SPELL
pub const CONTINUAL_DARK: i64 = 1 << 28; // AFF_CONTINUAL_DARK
pub const CONTINUAL_LIGHT: i64 = 1 << 31; // AFF_CONTINUAL_LIGHT
pub const SLOT_LIGHT: usize = 0; // WEAR_LIGHT
pub const SLOT_HEAD: usize = 6; // WEAR_HEAD
pub const SLOT_WIELD: usize = 16; // WIELD

/// Rooms count from 0, characters and items in the order in which they came.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Nowhere,
    Room(usize),
    Carried(usize),
    Worn(usize, usize),
    Inside(usize),
}

/// What the driver is asked for; the head of `drive/places.c` says which function does it.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Character { monster: bool, room: Option<usize> },
    Item(Item),
    Flags(usize, i64),
    Go(usize, Option<usize>),
    Put(usize, Place),
    Weigh(usize, i64),
    Used(usize),
    Dissolve(usize),
    Drop(usize, usize),
    Gone(usize),
    Follow(usize, usize),
    Stop(usize),
    Mount(usize, usize),
    Dismount(usize),
}

/// An item to make.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub weight: i64,
    pub kind: i64,
    /// How long it burns, if it is a light.
    pub burns: i64,
    /// Up to five: which one, and by how much or with which flags.
    pub effects: Vec<(i64, i64)>,
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let number = |room: Option<usize>| room.map_or(-1, |room| room as i64);
        match *self {
            Step::Character { monster, room } => {
                write!(f, "character {} {}", i32::from(monster), number(room))
            }
            Step::Item(ref item) => {
                write!(f, "item {} {} {}", item.weight, item.kind, item.burns)?;
                let mut effects = item.effects.iter();
                effects.try_for_each(|(which, by)| write!(f, " {which} {by}"))
            }
            Step::Flags(who, flags) => write!(f, "flags {who} {flags}"),
            Step::Go(who, room) => write!(f, "go {who} {}", number(room)),
            Step::Put(what, Place::Nowhere) => write!(f, "put {what} nowhere 0"),
            Step::Put(what, Place::Room(room)) => write!(f, "put {what} room {room}"),
            Step::Put(what, Place::Carried(who)) => write!(f, "put {what} carried {who}"),
            Step::Put(what, Place::Worn(who, slot)) => write!(f, "put {what} worn {who} {slot}"),
            Step::Put(what, Place::Inside(other)) => write!(f, "put {what} inside {other}"),
            Step::Weigh(what, by) => write!(f, "weigh {what} {by}"),
            Step::Used(what) => write!(f, "used {what}"),
            Step::Dissolve(what) => write!(f, "dissolve {what}"),
            Step::Drop(who, room) => write!(f, "drop {who} {room}"),
            Step::Gone(who) => write!(f, "gone {who}"),
            Step::Follow(who, leader) => write!(f, "follow {who} {leader}"),
            Step::Stop(who) => write!(f, "stop {who}"),
            Step::Mount(who, mount) => write!(f, "mount {who} {mount}"),
            Step::Dismount(who) => write!(f, "dismount {who}"),
        }
    }
}

/// All there is. Each list is in the server's order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub rooms: Vec<RoomSeen>,
    pub characters: BTreeMap<usize, CharacterSeen>,
    pub items: BTreeMap<usize, ItemSeen>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomSeen {
    pub people: Vec<usize>,
    pub items: Vec<usize>,
    /// `IS_DARK`: whoever is there is not seen.
    pub dark: bool,
    /// `IS_LIGHT`: what lies there is seen. In a room that is always dark, both hold by day.
    pub bright: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterSeen {
    pub room: Option<usize>,
    pub carried: Vec<usize>,
    /// By slot.
    pub worn: BTreeMap<usize, usize>,
    /// Of what is carried, not of what is worn.
    pub weight: i64,
    pub count: i64,
    pub leader: Option<usize>,
    pub followers: Vec<usize>,
    pub mount: Option<usize>,
    pub rider: Option<usize>,
    pub flags: i64,
    pub armor: i64,
    pub hitroll: i64,
    pub position: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemSeen {
    pub place: Place,
    pub items: Vec<usize>,
    pub own_weight: i64,
    /// With all that is inside.
    pub weight: i64,
    /// The first place in the list that is free is 0.
    pub effects: Vec<(i64, i64)>,
}

impl Seen {
    fn new(line: &str) -> Seen {
        let all: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
        Seen {
            rooms: array(&all["rooms"]).iter().map(RoomSeen::new).collect(),
            characters: entries(&all["characters"], CharacterSeen::new),
            items: entries(&all["items"], ItemSeen::new),
        }
    }
}

impl RoomSeen {
    fn new(room: &Value) -> RoomSeen {
        RoomSeen {
            people: numbers(&room["people"]),
            items: numbers(&room["items"]),
            dark: room["dark"].as_bool().unwrap(),
            bright: room["bright"].as_bool().unwrap(),
        }
    }
}

impl CharacterSeen {
    fn new(character: &Value) -> CharacterSeen {
        let number = |name: &str| character[name].as_i64().unwrap();
        CharacterSeen {
            room: one(&character["room"]),
            carried: numbers(&character["carried"]),
            worn: pairs(&character["worn"])
                .into_iter()
                .map(|(slot, item)| (slot as usize, there(item)))
                .collect(),
            weight: number("weight"),
            count: number("count"),
            leader: one(&character["leader"]),
            followers: numbers(&character["followers"]),
            mount: one(&character["mount"]),
            rider: one(&character["rider"]),
            flags: number("flags"),
            armor: number("armor"),
            hitroll: number("hitroll"),
            position: number("position"),
        }
    }
}

impl ItemSeen {
    /// Panics if the item says that it is in two places.
    fn new(item: &Value) -> ItemSeen {
        let slot = one(&item["slot"]);
        let worn = one(&item["worn_by"]);
        assert_eq!(slot.is_some(), worn.is_some(), "a slot and nobody: {item}");
        let places: Vec<_> = [
            one(&item["room"]).map(Place::Room),
            one(&item["carried_by"]).map(Place::Carried),
            worn.map(|who| Place::Worn(who, slot.unwrap())),
            one(&item["inside"]).map(Place::Inside),
        ]
        .into_iter()
        .flatten()
        .collect();
        assert!(places.len() <= 1, "in {places:?}: {item}");
        let mut effects = pairs(&item["effects"]);
        while effects.last() == Some(&(0, 0)) {
            effects.pop();
        }
        ItemSeen {
            place: places.first().copied().unwrap_or(Place::Nowhere),
            items: numbers(&item["items"]),
            own_weight: item["own_weight"].as_i64().unwrap(),
            weight: item["weight"].as_i64().unwrap(),
            effects,
        }
    }
}

fn array(value: &Value) -> &[Value] {
    value.as_array().unwrap()
}

/// Panics for a pointer to somebody or something that the server has freed.
fn there(number: i64) -> usize {
    usize::try_from(number).expect("somebody or something that is gone is still pointed to")
}

fn one(value: &Value) -> Option<usize> {
    let number = value.as_i64().unwrap();
    (number != -1).then(|| there(number))
}

fn numbers(value: &Value) -> Vec<usize> {
    let numbers = array(value).iter();
    numbers.map(|n| there(n.as_i64().unwrap())).collect()
}

fn pairs(value: &Value) -> Vec<(i64, i64)> {
    let pairs = array(value).iter();
    pairs
        .map(|pair| (pair[0].as_i64().unwrap(), pair[1].as_i64().unwrap()))
        .collect()
}

fn entries<T>(value: &Value, read: impl Fn(&Value) -> T) -> BTreeMap<usize, T> {
    let entries = value.as_object().unwrap().iter();
    entries
        .map(|(number, value)| (number.parse().unwrap(), read(value)))
        .collect()
}

/// The C++ server's own functions, in a process of their own.
pub struct Server {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Server {
    /// `program` is `drive/places.c`, built.
    pub fn new(program: &Path) -> Server {
        let mut process = Command::new(program)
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

    /// Nobody and nothing, in new rooms: for each, whether it is always dark, and whether it is
    /// night there.
    pub fn begin(&mut self, rooms: &[(bool, bool)]) -> Seen {
        let flags = rooms
            .iter()
            .map(|&(dark, night)| format!(" {}", i32::from(dark) + 2 * i32::from(night)));
        self.ask(&format!("new{}", flags.collect::<String>()))
    }

    pub fn step(&mut self, step: &Step) -> Seen {
        self.ask(&step.to_string())
    }

    fn ask(&mut self, request: &str) -> Seen {
        writeln!(self.input, "{request}").unwrap();
        let mut line = String::new();
        if self.output.read_line(&mut line).unwrap() == 0 {
            let status = self.process.wait().unwrap();
            panic!("the server ended with {status} at {request}");
        }
        Seen::new(&line)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
