//! Lets `spock test` have people write on a board: the driver for the tests in spec/boards.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `SESSION` names (`drive/session.c`),
//! and with `--rust` the boards and the connections of `game`. Who is in the game and in a shape, what
//! somebody writes and has written so far, what is on the board and what is in its file is asked of the
//! server, or read, after each step. This program knows itself only what it has done: which texts and
//! lines there were, and that no file can be written.

use std::collections::{BTreeMap, BTreeSet};

use conformance::steps;
use serde_json::{Value, json};

mod cpp;
mod field;
mod rust;

const ROOM: i64 = 373;
const FILE: &str = "3096.messages";
/// Another board is in this room, which the model does not have.
const ELSEWHERE: i64 = 374;
const OTHER_FILE: &str = "3092.messages";
/// Who reads what is on the board. The model does not have them.
const GOD: &str = "the god";
const NOT_SAVED: &str = "The board could not be saved";

/// In what way somebody leaves the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    HangsUp,
    Quits,
    IsGone,
    Dies,
    IsPurged,
}

/// One after the other.
const WAYS: [Way; 5] = [
    Way::HangsUp,
    Way::Quits,
    Way::IsGone,
    Way::Dies,
    Way::IsPurged,
];

/// All that a server has to be asked and told. Whoever is named has come, and is still there.
trait Server {
    /// Nobody stops it: it is killed. Another one starts with the files that there are, where nobody is
    /// in the game but the god in front of the board.
    fn starts(&mut self);
    /// Whether the files can be written from now on.
    fn set_disk(&mut self, can_save: bool);
    fn file(&self) -> Option<Vec<u8>>;
    fn remove_file(&mut self);

    /// Somebody new with this name comes to the board, who may do everything with it.
    fn comes(&mut self, person: &str, name: &str);
    fn plays_now(&mut self, person: &str) -> bool;
    fn is_shaped(&mut self, person: &str) -> bool;
    fn takes_shape(&mut self, person: &str);
    fn is_back(&mut self, person: &str);
    /// They type this. What they read, without a prompt behind it.
    fn says(&mut self, person: &str, line: &str) -> String;
    /// The text that they write now, as far as it is.
    fn text(&mut self, person: &str) -> Option<String>;
    /// They type nothing for so long that they are pulled into the void. What they read.
    fn idles(&mut self, person: &str) -> String;
    /// Somebody makes them write on the board of another room, and they end that at once, and come back.
    /// What they read.
    fn writes_elsewhere(&mut self, person: &str) -> String;
    /// They leave the game. Whether a line in the log says that the board could not be saved.
    fn leaves(&mut self, person: &str, way: Way) -> bool;

    fn end(self: Box<Self>);
}

/// `Person` in the model.
struct Player {
    /// Longer than there, and another one each time that they come.
    name: String,
    /// The text that they have begun last.
    begun: Option<String>,
}

#[derive(Default)]
struct Text {
    /// The longer name of who began it.
    by: String,
    lines: BTreeSet<String>,
}

struct Driver {
    server: Box<dyn Server>,
    people: BTreeMap<String, Player>,
    came: u8,
    left: usize,
    texts: BTreeMap<String, Text>,
    typed: BTreeSet<String>,
    can_save: bool,
    told: bool,
    stopped: bool,
}

impl Driver {
    fn new(server: Box<dyn Server>) -> Driver {
        Driver {
            server,
            people: BTreeMap::new(),
            came: 0,
            left: 0,
            texts: BTreeMap::new(),
            typed: BTreeSet::new(),
            can_save: true,
            told: false,
            stopped: false,
        }
    }

    fn reset(&mut self) {
        self.set_disk(true);
        self.server.remove_file();
        self.texts.clear();
        self.typed.clear();
        self.came = 0;
        self.crash();
        self.stopped = false;
    }

    fn set_disk(&mut self, can_save: bool) {
        self.can_save = can_save;
        self.server.set_disk(can_save);
    }

    fn crash(&mut self) {
        self.server.starts();
        self.people.clear();
        self.told = false;
        self.stopped = true;
    }

    /// The headline of each message, as the god reads it, and its text.
    fn board(&mut self) -> Vec<(String, String)> {
        let list = self.server.says(GOD, "look at board");
        let heads = list.lines().filter_map(|line| line.split_once(" : "));
        let heads: Vec<String> = heads.map(|(_, head)| head.trim_end().into()).collect();
        let read = |(n, head): (usize, String)| {
            let read = self.server.says(GOD, &format!("read {}", n + 1));
            let (_, text) = read.split_once("\n\r\n\r").expect("a message");
            (head, text.to_owned())
        };
        heads.into_iter().enumerate().map(read).collect()
    }

    /// The same as the file has it: a number, and each part with its length and a 0 at its end.
    fn saved(&self) -> Vec<(String, String)> {
        let Some(file) = self.server.file() else {
            return Vec::new();
        };
        let mut left = &file[..];
        let number = |left: &mut &[u8]| {
            let (number, rest) = left.split_first_chunk().expect("four bytes");
            *left = rest;
            usize::try_from(i32::from_le_bytes(*number)).expect("a length")
        };
        let count = number(&mut left);
        let mut part = || {
            let length = number(&mut left);
            let (part, rest) = left.split_at(length);
            left = rest;
            let (end, text) = part.split_last().expect("a part");
            assert_eq!(*end, 0);
            String::from_utf8(text.to_vec()).unwrap()
        };
        (0..count).map(|_| (part(), part())).collect()
    }

    /// Which text this is, by its headline, and under whose name.
    fn text_of(&self, head: &str) -> String {
        let (before, text) = head.rsplit_once(' ').expect("a headline");
        let by = &self.texts.get(text).unwrap_or_else(|| panic!("{head}")).by;
        assert!(
            before.to_lowercase().contains(by),
            "{text} is by {by}: {head}"
        );
        text.to_owned()
    }

    fn message(&mut self, text: &str) -> Option<usize> {
        let board = self.board();
        let is = board
            .iter()
            .position(|(head, _)| self.text_of(head) == text);
        is.map(|n| n + 1)
    }

    /// Whether the server takes this step now.
    fn step(&mut self, action: &str, args: &[&str]) -> bool {
        let of = |n: usize| args[n].to_owned();
        let person = args.first().copied().unwrap_or_default().to_owned();
        match action {
            "disk_is" => {
                let can_save = args[0] == "true";
                if can_save == self.can_save {
                    return false;
                }
                self.set_disk(can_save);
                self.stopped = false;
                return true;
            }
            "stops" => {
                self.crash();
                return true;
            }
            "comes" => {
                if self.people.contains_key(&person) {
                    return false;
                }
                self.came += 1;
                let name = format!("prop{person}{}", char::from(b'a' + self.came));
                self.server.comes(&person, &name);
                self.people.insert(person, Player { name, begun: None });
                self.stopped = false;
                return true;
            }
            _ => {}
        }
        let Some(player) = self.people.get(&person) else {
            return false;
        };
        let name = player.name.clone();
        let is_shaped = self.server.is_shaped(&person);
        let writes = self.server.text(&person).is_some();
        let took = match action {
            "takes_shape" => {
                if is_shaped {
                    return false;
                }
                self.server.takes_shape(&person);
                true
            }
            "is_back" => {
                if !is_shaped {
                    return false;
                }
                self.server.is_back(&person);
                true
            }
            "begins" => {
                let text = of(1);
                if writes || self.texts.contains_key(&text) {
                    return false;
                }
                self.server.says(&person, &format!("write {text}"));
                let took = self.server.text(&person).is_some();
                if took {
                    let by = Text {
                        by: name,
                        ..Text::default()
                    };
                    self.texts.insert(text.clone(), by);
                    self.people.get_mut(&person).unwrap().begun = Some(text);
                }
                took
            }
            "gets" => {
                let line = of(3);
                let is_new = !self.typed.contains(&line);
                if !writes || !is_new || of(1) != of(2) || !self.is_of(&of(1), &person) {
                    return false;
                }
                self.server.says(&person, &line);
                self.typed.insert(line)
            }
            "ends" | "idles" | "writes_elsewhere" | "stops_while_it_saves" | "leaves_a_text" => {
                if !writes || !self.is_of(&of(1), &person) {
                    return false;
                }
                match action {
                    "ends" => {
                        let read = self.server.says(&person, "@");
                        self.told = read.contains(NOT_SAVED);
                    }
                    "idles" => {
                        let read = self.server.idles(&person);
                        self.told = read.contains(NOT_SAVED);
                    }
                    "writes_elsewhere" => {
                        let read = self.server.writes_elsewhere(&person);
                        self.told = read.contains(NOT_SAVED);
                    }
                    "leaves_a_text" => self.told = self.leaves(&person),
                    _ => {
                        if !self.can_save {
                            return false;
                        }
                        self.set_disk(args[2] == "true");
                        self.server.says(&person, "@");
                        self.set_disk(true);
                        self.crash();
                        return true;
                    }
                }
                true
            }
            "leaves" => {
                if writes {
                    return false;
                }
                self.leaves(&person);
                true
            }
            "removes" => {
                if writes {
                    return false;
                }
                let Some(number) = self.message(&of(1)) else {
                    return false;
                };
                let read = self.server.says(&person, &format!("remove {number}"));
                let took = read.contains("Message removed.");
                if took {
                    self.told = read.contains(NOT_SAVED);
                }
                took
            }
            _ => panic!("no such step: {action}"),
        };
        if took {
            self.stopped = false;
        }
        took
    }

    /// Whether this is the text that they have begun last.
    fn is_of(&self, text: &str, person: &str) -> bool {
        self.people[person].begun.as_deref() == Some(text)
    }

    fn leaves(&mut self, person: &str) -> bool {
        let way = WAYS[self.left % WAYS.len()];
        self.left += 1;
        self.people.remove(person);
        self.server.leaves(person, way)
    }

    fn state(&mut self) -> Value {
        let mut here: Vec<String> = self.people.keys().cloned().collect();
        here.retain(|person| self.server.plays_now(person));
        let mut shaped = here.clone();
        shaped.retain(|person| self.server.is_shaped(person));
        let mut writes = Vec::new();
        for person in &here {
            let Some(so_far) = self.server.text(person) else {
                continue;
            };
            let text = self.people[person].begun.clone().expect("a text of theirs");
            writes.push([person.clone(), text.clone()]);
            self.has(&text, &so_far);
        }
        let (board, saved) = (self.board(), self.saved());
        let mut on_board = Vec::new();
        for (head, text) in &board {
            let which = self.text_of(head);
            self.has(&which, text);
            on_board.push(which);
        }
        let in_file: Vec<String> = saved.iter().map(|(head, _)| self.text_of(head)).collect();
        for (head, text) in &saved {
            let lines = lines(text);
            assert_eq!(lines, self.texts[&self.text_of(head)].lines, "in the file");
        }
        let has = |(name, text): (&String, &Text)| {
            let pair = |line: &String| [name.clone(), line.clone()];
            text.lines.iter().map(pair).collect::<Vec<_>>()
        };
        json!({
            "here": here,
            "shaped": shaped,
            "writes": writes,
            "begun": self.texts.keys().collect::<Vec<_>>(),
            "typed": self.typed,
            "has": self.texts.iter().flat_map(has).collect::<Vec<_>>(),
            "on_board": on_board,
            "in_file": in_file,
            "can_save": self.can_save,
            "told": self.told,
            "stopped": self.stopped,
            "astray": false,
            "pen_is_back": false,
            "pen_is_gone": false,
        })
    }

    fn has(&mut self, text: &str, now: &str) {
        self.texts.get_mut(text).expect("a text").lines = lines(now);
    }
}

fn lines(text: &str) -> BTreeSet<String> {
    let lines = text.lines().map(|line| line.trim_matches('\r'));
    let lines = lines.filter(|line| !line.is_empty());
    lines.map(str::to_owned).collect()
}

fn main() {
    let server: Box<dyn Server> = match std::env::args().nth(1).as_deref() {
        Some("--field-cpp") => {
            let program = std::env::var_os("SESSION").expect("SESSION is not set");
            return field::drive(Box::new(cpp::Cpp::new(program.into())), false);
        }
        Some("--field-rust") => return field::drive(Box::new(rust::Rust::new()), false),
        Some("--field-old") => return field::drive(Box::new(rust::Rust::new()), true),
        Some("--cpp") => {
            let program = std::env::var_os("SESSION").expect("SESSION is not set");
            Box::new(cpp::Cpp::new(program.into()))
        }
        Some("--rust") => Box::new(rust::Rust::new()),
        _ => panic!("--cpp or --rust?"),
    };
    let mut driver = Driver::new(server);
    steps::serve(|step| {
        let took = match step {
            None => {
                driver.reset();
                true
            }
            Some((action, args)) => driver.step(action, args),
        };
        (took, driver.state())
    });
    driver.server.end();
}
