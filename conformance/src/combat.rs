//! A fight in the C++ server (`drive/combat.c`): some people and things that a test makes, what
//! happens when they fight, draw by draw and message by message, and what is so then.

use std::fmt::Display;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;

use crate::repo;

/// Numbers of structs.h, spells.h and comm.h, each with its name there.
pub mod number {
    pub const ACT_SCAVENGER: i64 = 1 << 2;
    pub const ACT_ISNPC: i64 = 1 << 3;
    pub const ACT_POLYSELF: i64 = 1 << 14;
    pub const AFF_GROUP: i64 = 1 << 8;
    pub const AFF_PARALYSIS: i64 = 1 << 14;
    pub const AFF_BLIND: i64 = 1 << 0;
    pub const AFF_DODGE: i64 = 1 << 18;
    pub const AFF_SANCTUARY: i64 = 1 << 7;
    pub const AFF2_HASTE: i64 = 1 << 0;
    pub const AFF2_SLOW: i64 = 1 << 1;
    pub const AFF2_TOLERANCE: i64 = 1 << 3;
    pub const PLR_AUTOLOOT: i64 = 1 << 21;
    pub const PLR_AUTOGOLD: i64 = 1 << 23;
    pub const ITEM_NODROP: i64 = 1 << 7;
    pub const ITEM_TAKE: i64 = 1 << 0;
    pub const ITEM_THROW: i64 = 1 << 15;

    pub const ITEM_WEAPON: i64 = 5;
    pub const ITEM_ARMOR: i64 = 9;
    pub const ITEM_TRASH: i64 = 13;
    pub const ITEM_CONTAINER: i64 = 15;

    pub const WEAR_BODY: i64 = 5;
    pub const WEAR_HEAD: i64 = 6;
    pub const WIELD: i64 = 16;
    pub const HOLD: i64 = 17;
    pub const MAX_WEAR: i64 = 19;

    pub const SKILL_DUAL_WIELD: i64 = 188;
    /// Whatever they strike with.
    pub const TYPE_UNDEFINED: i64 = -1;
    pub const TYPE_HIT: i64 = 497;
    /// The only one that comes from another room.
    pub const TYPE_RANGEWEAPON: i64 = 510;
}

/// Somebody, by the order in which they came.
pub type Who = usize;
pub type What = usize;

/// The server on whose functions the test calls. It takes one request on each line.
pub struct Server {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    /// The server's log, and what a sanitizer reports.
    log: File,
}

/// The server has ended: how, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended(pub String);

impl Server {
    /// `program` is `drive/combat.c`, built. It reads the messages of blows in `lib`, and writes
    /// nothing.
    pub fn new(program: &Path) -> Server {
        let log = nameless_file();
        let mut child = Command::new(program)
            .current_dir(repo().join("lib"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log.try_clone().unwrap())
            .spawn()
            .unwrap_or_else(|e| panic!("{}: {e}", program.display()));
        let mut server = Server {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            log,
        };
        server.set("new");
        server
    }

    /// Something that has no answer. If the server ends of it, the next question says so.
    pub fn set(&mut self, request: impl Display) {
        let _ = writeln!(self.input, "{request}");
    }

    pub fn ask(&mut self, request: impl Display) -> Result<Answer, Ended> {
        self.set(&request);
        let mut line = String::new();
        self.output.read_line(&mut line).expect("bytes of ASCII");
        if !line.ends_with('\n') {
            let how = self.child.wait().unwrap();
            return Err(Ended(format!("{how}:\n{}", self.last_words())));
        }
        let answer = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{request}: {e}"));
        Ok(Answer::read(&answer))
    }

    /// The report of a sanitizer, or the end of the log.
    fn last_words(&self) -> String {
        let log = self.log();
        let lines: Vec<&str> = log.lines().collect();
        let report = lines.iter().position(|line| line.contains("ERROR: "));
        let from = report.unwrap_or(lines.len().saturating_sub(5));
        lines[from..]
            .iter()
            .take(12)
            .copied()
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// All that the server has written to its log.
    pub fn log(&self) -> String {
        let mut log = vec![0; self.log.metadata().unwrap().len() as usize];
        self.log.read_exact_at(&mut log, 0).unwrap();
        String::from_utf8_lossy(&log).into_owned()
    }

    /// Something that has to go well.
    pub fn does(&mut self, request: impl Display) -> Answer {
        let answer = self.ask(&request);
        answer.unwrap_or_else(|Ended(how)| panic!("{request}: the server ended with {how}"))
    }
}

/// Nobody else sees it, and it is gone with whoever has it open.
fn nameless_file() -> File {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("tw-combat-{}-{number}", std::process::id());
    let path = std::env::temp_dir().join(name);
    let mut how = File::options();
    let file = how.read(true).append(true).create_new(true).open(&path);
    let file = file.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    std::fs::remove_file(&path).unwrap();
    file
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub events: Vec<Event>,
    /// What the function gave back, or 0.
    pub answer: i64,
    pub seen: Seen,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A random number: how it is drawn, its two bounds or the number of dice and their sides, and
    /// what came.
    Drew(String, [i64; 2], i64),
    Act {
        text: String,
        hidden: bool,
        actor: Option<Who>,
        item: Option<What>,
        other: Option<Who>,
        /// `TO_ROOM` and so on.
        to: i64,
    },
    /// Which function tells whom, or which room, or nobody in particular.
    Told(String, Option<usize>, String),
    /// Anything else, which another part of the server does.
    Part(String, Vec<i64>),
}

/// Everything that is so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// Those who fight, the one who began last first. `None` is somebody who is gone.
    pub combat: Vec<Option<Who>>,
    pub charging: Vec<Option<Who>>,
    /// Those of a round who have not had their turn.
    pub waiting: Vec<Option<Who>>,
    /// Whose turn has just ended, if a round waits (`steps`).
    pub turn: Option<Who>,
    pub rooms: Vec<RoomSeen>,
    /// `None` for whoever is gone.
    pub characters: Vec<Option<Body>>,
    pub items: Vec<Option<Thing>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomSeen {
    pub people: Vec<Option<Who>>,
    pub items: Vec<What>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    pub room: Option<usize>,
    pub fights: Option<Who>,
    pub charges: Option<Who>,
    pub attackers: i64,
    pub position: i64,
    pub hit: i64,
    pub mana: i64,
    pub movement: i64,
    pub most_hit_points: i64,
    pub most_movement: i64,
    pub most_mana: i64,
    pub leader: Option<Who>,
    pub mount: Option<Who>,
    /// `ACT_*`
    pub body: i64,
    /// `AFF_*` and `AFF2_*`
    pub affected: [i64; 2],
    /// The spells and skills that they are under. The last one is first.
    pub spells: Vec<i64>,
    pub hates: Vec<Who>,
    pub holds: Option<Who>,
    /// So many blows more they have in their next turn.
    pub more_blows: i64,
    /// So many pulses pass until a player's next command, and a monster only strikes for so many.
    pub waits: i64,
    /// In hand and in the bank.
    pub gold: [i64; 2],
    /// How drunk, full and quenched they are.
    pub conditions: Vec<i64>,
    pub experience: i64,
    pub alignment: i64,
    /// How many points they have for players whom they have killed, how often one has killed them, and
    /// whether whoever has just killed them was one.
    pub kills: [i64; 3],
    /// `PLR_*`
    pub chosen: i64,
    /// By slot.
    pub worn: Vec<Option<What>>,
    pub carried: Vec<What>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    /// Of a kind with this number, or -1 of none.
    pub kind: i64,
    /// `ITEM_*`
    pub is: i64,
    pub values: Vec<i64>,
    pub wear: i64,
    pub flags: i64,
    pub weight: i64,
    pub beat: i64,
    /// How many hours are left of it, for some.
    pub hours: i64,
    pub name: String,
    pub short: String,
    pub long: String,
    pub room: Option<usize>,
    pub by: Option<Who>,
    pub on: Option<Who>,
    pub within: Option<What>,
    pub items: Vec<What>,
    /// What it costs for a day to keep it, or less than 0 for what cannot be kept.
    pub rent: i64,
    /// Whose corpse it is: their name, their kind and their level.
    pub of: String,
    pub remains: [i64; 2],
}

impl Seen {
    pub fn body(&self, who: Who) -> &Body {
        let body = self.characters[who].as_ref();
        body.unwrap_or_else(|| panic!("{who} is gone"))
    }

    pub fn thing(&self, what: What) -> &Thing {
        let thing = self.items[what].as_ref();
        thing.unwrap_or_else(|| panic!("the item {what} is gone"))
    }
}

fn int(value: &Value) -> i64 {
    match value {
        Value::Bool(yes) => i64::from(*yes),
        _ => value
            .as_i64()
            .unwrap_or_else(|| panic!("a number: {value}")),
    }
}

/// -1 is none.
fn one(value: &Value) -> Option<usize> {
    usize::try_from(int(value)).ok()
}

fn all<T>(value: &Value, read: impl Fn(&Value) -> T) -> Vec<T> {
    let values = value.as_array();
    let values = values.unwrap_or_else(|| panic!("a list: {value}"));
    values.iter().map(read).collect()
}

fn known(value: &Value) -> usize {
    one(value).unwrap_or_else(|| panic!("something that is there: {value}"))
}

/// Two hexadecimal digits for each byte. The texts of the server are ASCII.
fn text(value: &Value) -> String {
    let digits = value.as_str().unwrap_or_else(|| panic!("a text: {value}"));
    let byte = |n: usize| u8::from_str_radix(&digits[n..n + 2], 16).unwrap();
    let bytes = (0..digits.len()).step_by(2).map(byte);
    String::from_utf8(bytes.collect()).unwrap()
}

impl Answer {
    fn read(answer: &Value) -> Answer {
        Answer {
            events: all(&answer["events"], Event::read),
            answer: int(&answer["answer"]),
            seen: Seen::read(answer),
        }
    }

    /// Those events of other parts that have this name, and what they are about.
    pub fn parts(&self, name: &str) -> Vec<&[i64]> {
        let events = self.events.iter();
        let part = events.filter_map(|event| match event {
            Event::Part(part, about) if part == name => Some(&about[..]),
            _ => None,
        });
        part.collect()
    }
}

impl Event {
    fn read(event: &Value) -> Event {
        let parts = event.as_array().unwrap();
        let name = parts[0].as_str().unwrap().to_owned();
        match &*name {
            "number" | "dice" | "range" | "percent" => {
                Event::Drew(name, [int(&parts[1]), int(&parts[2])], int(&parts[3]))
            }
            "act" => Event::Act {
                text: text(&parts[1]),
                hidden: int(&parts[2]) != 0,
                actor: one(&parts[3]),
                item: one(&parts[4]),
                other: one(&parts[5]),
                to: int(&parts[6]),
            },
            _ if parts.get(2).is_some_and(Value::is_string) => {
                Event::Told(name, one(&parts[1]), text(&parts[2]))
            }
            _ => Event::Part(name, parts[1..].iter().map(int).collect()),
        }
    }
}

impl Seen {
    fn read(all_: &Value) -> Seen {
        Seen {
            combat: all(&all_["combat"], one),
            charging: all(&all_["charging"], one),
            waiting: all(&all_["waiting"], one),
            turn: one(&all_["turn"]),
            rooms: all(&all_["rooms"], |room| RoomSeen {
                people: all(&room["people"], one),
                items: all(&room["items"], known),
            }),
            characters: all(&all_["characters"], |body| {
                (!body.is_null()).then(|| Body::read(body))
            }),
            items: all(&all_["items"], |thing| {
                (!thing.is_null()).then(|| Thing::read(thing))
            }),
        }
    }
}

impl Body {
    fn read(body: &Value) -> Body {
        Body {
            room: one(&body["room"]),
            fights: one(&body["fights"]),
            charges: one(&body["charges"]),
            attackers: int(&body["attackers"]),
            position: int(&body["position"]),
            hit: int(&body["hit"]),
            mana: int(&body["mana"]),
            movement: int(&body["move"]),
            most_hit_points: int(&body["most"][0]),
            most_movement: int(&body["most"][1]),
            most_mana: int(&body["most"][2]),
            leader: one(&body["leader"]),
            mount: one(&body["mount"]),
            body: int(&body["body"]),
            affected: [int(&body["affected"][0]), int(&body["affected"][1])],
            spells: all(&body["spells"], int),
            hates: all(&body["hates"], known),
            holds: one(&body["holds"]),
            more_blows: int(&body["bonus"]),
            waits: int(&body["waits"]),
            gold: [int(&body["gold"]), int(&body["bank"])],
            conditions: all(&body["conditions"], int),
            experience: int(&body["experience"]),
            alignment: int(&body["alignment"]),
            kills: [0, 1, 2].map(|which| int(&body["kills"][which])),
            chosen: int(&body["flags"]),
            worn: all(&body["worn"], one),
            carried: all(&body["carried"], known),
        }
    }
}

impl Thing {
    fn read(thing: &Value) -> Thing {
        Thing {
            kind: int(&thing["kind"]),
            is: int(&thing["type"]),
            values: all(&thing["values"], int),
            wear: int(&thing["wear"]),
            flags: int(&thing["extra"]),
            weight: int(&thing["weight"]),
            beat: int(&thing["beat"]),
            hours: int(&thing["timer"]),
            name: text(&thing["name"]),
            short: text(&thing["short"]),
            long: text(&thing["long"]),
            room: one(&thing["room"]),
            by: one(&thing["by"]),
            on: one(&thing["on"]),
            within: one(&thing["in"]),
            items: all(&thing["items"], known),
            rent: int(&thing["rent"]),
            of: text(&thing["of"]),
            remains: [int(&thing["remains"][0]), int(&thing["remains"][1])],
        }
    }
}
