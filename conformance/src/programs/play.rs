//! Histories of programs, and the C++ server that plays them: `drive/programs.c` says what each
//! request does and what comes back.

use std::fmt::{self, Display};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use crate::server::WOULD;
use crate::{repo, scratch_for_process};

/// A character or an item, by the how manieth it is in its history.
pub type Known = i64;

/// Bytes in hexadecimal, as the driver takes and gives them.
pub struct Hex<'a>(pub &'a [u8]);

impl Display for Hex<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return write!(f, "-");
        }
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// `none`, a text that the server does not have at all, is an empty one.
pub fn from_hex(text: &str) -> Vec<u8> {
    if text == "-" || text == "none" {
        return Vec::new();
    }
    let (digits, _) = text.as_bytes().as_chunks::<2>();
    let byte = |pair: &[u8; 2]| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16);
    let bytes = digits.iter().map(byte);
    let bytes: Result<Vec<u8>, _> = bytes.collect();
    bytes.unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Mob,
    Object,
    Room,
    /// With the place of the zone in the server's table.
    Zone,
}

impl Owner {
    const ALL: [(Owner, &str); 4] = [
        (Owner::Mob, "mob"),
        (Owner::Object, "object"),
        (Owner::Room, "room"),
        (Owner::Zone, "zone"),
    ];

    pub fn named(name: &str) -> Owner {
        let found = Owner::ALL.iter().find(|(_, other)| *other == name);
        found.unwrap_or_else(|| panic!("{name}?")).0
    }

    pub(super) fn name(self) -> &'static str {
        Owner::ALL[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub enum Request {
    /// A file with functions, in the place of those that this one has.
    Program(Owner, i64, String),
    /// This monster has none of its programs, in either language.
    Bare(i64),
    /// One more program in the older language: the trigger, its argument and the commands.
    Old(i64, &'static str, String, String),
    /// A monster with this number in this room.
    Mob(i64, i64),
    Player {
        name: &'static str,
        room: i64,
        sex: i64,
        level: i64,
    },
    Item(i64, Place),
    /// What an item is called from now on.
    Names(Known, &'static str),
    Set(Known, &'static str, String),
    /// A variable that a program has left with a character (`c5`), an item (`i5`) or a room, and
    /// its value as the driver has it.
    Variable(String, String, String),
    /// The room is described from now on.
    Watch(i64),
    /// The hour, day, month and year.
    Time(i64, i64, i64, i64),
    Pulse(i64),
    /// What happens while this command is carried out, the first being 1.
    When(usize, Event),
    Fire(Fire),
}

#[derive(Clone, Copy, Debug)]
pub enum Place {
    Room(i64),
    Held(Known),
    Worn(Known, i64),
    Inside(Known),
}

#[derive(Clone, Debug)]
pub enum Event {
    /// Somebody leaves the game.
    Gone(Known),
    /// An item does.
    Lost(Known),
    Move(Known, i64),
    /// They follow this one from now on, or nobody if it is 0.
    Follow(Known, Known),
    /// A monster leaves, and another one of its kind comes.
    Again(Known),
    /// The same, but of this kind.
    Instead(Known, i64),
    Fire(Fire),
}

/// Something that starts programs. The first word is the driver's name for it.
#[derive(Clone, Debug)]
pub enum Fire {
    Who(&'static str, Known),
    Two(&'static str, Known, Known),
    Three(&'static str, Known, Known, i64),
    /// Somebody says something.
    Said(&'static str, Known, String),
    /// Somebody types a command and an argument.
    Typed(&'static str, Known, String, String),
    /// A monster sees somebody do something with an item to a character (`c5`) or an item (`i5`).
    Act {
        mob: Known,
        actor: Known,
        item: Known,
        target: String,
        text: String,
    },
    /// Those that need nobody: `orandom` and `rrandom`.
    All(&'static str),
}

impl Fire {
    pub fn name(&self) -> &'static str {
        match self {
            Fire::Who(name, ..)
            | Fire::Two(name, ..)
            | Fire::Three(name, ..)
            | Fire::Said(name, ..)
            | Fire::Typed(name, ..)
            | Fire::All(name) => name,
            Fire::Act { .. } => "act",
        }
    }
}

/// Somebody or something that has to be there for a trigger to start.
#[derive(Clone, Copy, Debug)]
pub enum About {
    Character(Known),
    Item(Known),
}

impl Fire {
    /// The driver has the same rule: the server never starts a trigger for whoever has left.
    pub fn about(&self) -> Vec<About> {
        use About::{Character, Item};
        match *self {
            Fire::Who(_, who) | Fire::Said(_, who, _) | Fire::Typed(_, who, ..) => {
                vec![Character(who)]
            }
            Fire::Two("weather" | "weather2", mob, _) => vec![Character(mob)],
            Fire::Two("wear" | "remove" | "get" | "drop", item, who) => {
                vec![Item(item), Character(who)]
            }
            Fire::Two(_, mob, other) => vec![Character(mob), Character(other)],
            Fire::Three("give" | "give2", mob, who, item) => {
                vec![Character(mob), Character(who), Item(item)]
            }
            Fire::Three(_, mob, who, _) => vec![Character(mob), Character(who)],
            Fire::Act { mob, actor, .. } => vec![Character(mob), Character(actor)],
            Fire::All(_) => Vec::new(),
        }
    }
}

impl Display for Fire {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "fire ")?;
        let hex = |text: &str| Hex(text.as_bytes()).to_string();
        match self {
            Fire::Who(name, who) => write!(f, "{name} {who}"),
            Fire::Two(name, who, other) => write!(f, "{name} {who} {other}"),
            Fire::Three(name, who, other, number) => write!(f, "{name} {who} {other} {number}"),
            Fire::Said(name, who, said) => write!(f, "{name} {who} {}", hex(said)),
            Fire::Typed(name, who, typed, argument) => {
                write!(f, "{name} {who} {} {}", hex(typed), hex(argument))
            }
            Fire::Act {
                mob,
                actor,
                item,
                target,
                text,
            } => write!(f, "act {mob} {actor} {item} {target} {}", hex(text)),
            Fire::All(name) => write!(f, "{name}"),
        }
    }
}

impl Display for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hex = |text: &str| Hex(text.as_bytes()).to_string();
        match self {
            Request::Program(owner, number, text) => {
                write!(f, "program {} {number} {}", owner.name(), hex(text))
            }
            Request::Bare(number) => write!(f, "bare {number}"),
            Request::Old(number, trigger, argument, code) => {
                write!(f, "old {number} {trigger} {} {}", hex(argument), hex(code))
            }
            Request::Mob(number, room) => write!(f, "mob {number} {room}"),
            Request::Player {
                name,
                room,
                sex,
                level,
            } => write!(f, "player {} {room} {sex} {level}", hex(name)),
            Request::Item(number, place) => match place {
                Place::Room(room) => write!(f, "item {number} room {room}"),
                Place::Held(who) => write!(f, "item {number} held {who}"),
                Place::Worn(who, place) => write!(f, "item {number} worn {who} {place}"),
                Place::Inside(item) => write!(f, "item {number} inside {item}"),
            },
            Request::Names(item, names) => write!(f, "names {item} {}", hex(names)),
            Request::Set(who, what, value) => write!(f, "set {who} {what} {value}"),
            Request::Variable(whose, name, value) => {
                write!(
                    f,
                    "var {} {} {} {value}",
                    &whose[..1],
                    &whose[1..],
                    hex(name)
                )
            }
            Request::Watch(room) => write!(f, "watch {room}"),
            Request::Time(hour, day, month, year) => write!(f, "time {hour} {day} {month} {year}"),
            Request::Pulse(pulse) => write!(f, "pulse {pulse}"),
            Request::When(command, event) => {
                write!(f, "when {command} ")?;
                match event {
                    Event::Gone(who) => write!(f, "gone {who}"),
                    Event::Lost(item) => write!(f, "lost {item}"),
                    Event::Move(who, room) => write!(f, "move {who} {room}"),
                    Event::Follow(who, leader) => write!(f, "follow {who} {leader}"),
                    Event::Again(who) => write!(f, "again {who}"),
                    Event::Instead(who, kind) => write!(f, "instead {who} {kind}"),
                    Event::Fire(fire) => write!(f, "{fire}"),
                }
            }
            Request::Fire(fire) => write!(f, "{fire}"),
        }
    }
}

/// The C++ server with the shipped programs. Each history that it plays begins with an empty
/// world, whatever became of the one before.
pub struct Original {
    server: Child,
    requests: ChildStdin,
    answers: BufReader<ChildStdout>,
    log: PathBuf,
    /// What it has, up to `ready`.
    pub tables: Vec<String>,
}

impl Original {
    /// `program` is `drive/programs.c`, linked.
    pub fn start(program: &Path) -> Original {
        let log = scratch_for_process("programs").join("log");
        let mut server = Command::new(program)
            .current_dir(repo().join("lib"))
            .env("ASAN_OPTIONS", "detect_leaks=0:alloc_dealloc_mismatch=0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(File::create(&log).unwrap())
            .spawn()
            .unwrap();
        let mut original = Original {
            requests: server.stdin.take().unwrap(),
            answers: BufReader::new(server.stdout.take().unwrap()),
            server,
            log,
            tables: Vec::new(),
        };
        original.tables = original.until(|line| line == "ready");
        original
    }

    fn until(&mut self, last: impl Fn(&str) -> bool) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let mut line = Vec::new();
            if self.answers.read_until(b'\n', &mut line).unwrap() == 0 {
                panic!("the driver ended: {}", self.said());
            }
            // What is last in a line can be empty, and then it ends with a tab.
            let line = String::from_utf8(line).unwrap();
            let line = line.trim_end_matches(['\n', '\r', ' ']).to_owned();
            let is_last = last(&line);
            lines.push(line);
            if is_last {
                return lines;
            }
        }
    }

    /// What the server does in a history. The last line is `over`, or `died` and why.
    pub fn play(&mut self, seed: u64, history: &[Request]) -> Vec<String> {
        let mut text = format!("begin {seed}\n");
        for request in history {
            text += &format!("{request}\n");
        }
        text += "end\n";
        self.requests.write_all(text.as_bytes()).unwrap();
        self.requests.flush().unwrap();
        self.until(|line| line == "over" || line.starts_with("died "))
    }

    /// What it has written to its log, with the reports of the sanitizers.
    pub fn said(&self) -> String {
        String::from_utf8_lossy(&fs::read(&self.log).unwrap()).into_owned()
    }
}

impl Drop for Original {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
        // Nothing in the server may go on with somebody who has left, as if they were there.
        if !std::thread::panicking() {
            let said = self.said();
            let late: Vec<_> = said.lines().filter(|line| line.contains(WOULD)).collect();
            assert!(late.is_empty(), "{}", late.join("\n"));
        }
    }
}
