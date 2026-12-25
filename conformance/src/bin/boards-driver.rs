//! Lets `spock test` have people write on a board: the driver for the test in spec/boards.spock.
//!
//! It asks the C++ server, through the program that `SESSION` names (`drive/session.c`). Who is in the
//! game and in a shape, what somebody writes and has written so far, what is on the board and what is
//! in its file is asked of the server, or read, after each step. This program knows itself only what
//! it has done: which texts and lines there were, and that no file can be written.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use conformance::session::{Game, hex, state, unhex};
use conformance::steps;
use serde_json::{Value, json};

const ROOM: i64 = 373;
const BOARD: &str = "3096";
/// A shape in which somebody can write.
const WOLF: u32 = 60;
/// They have done nothing for so many hours when they are pulled into the void.
const IDLE: usize = 12;
const NOT_SAVED: &str = "The board could not be saved";
const NOT_MADE: &str = "Can't create 3096.messages.tmp";

/// In what ways somebody leaves the game, one after the other. A shape cannot quit.
const WAYS: [&str; 5] = ["hangup", "quit", "gone", "kill", "purge"];

/// `Person` in the model.
struct Player {
    /// Longer than there, and another one each time that they come.
    name: String,
    client: u32,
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
    game: Game,
    god: u32,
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
    fn file(&self) -> PathBuf {
        self.game.lib().join(format!("{BOARD}.messages"))
    }

    /// While this is a folder, no new file can be there.
    fn new_file(&self) -> PathBuf {
        self.game.lib().join(format!("{BOARD}.messages.tmp"))
    }

    fn reset(&mut self) {
        self.set_disk(true);
        let _ = fs::remove_file(self.file());
        self.texts.clear();
        self.typed.clear();
        self.came = 0;
        self.crash();
        self.stopped = false;
    }

    fn set_disk(&mut self, can_save: bool) {
        self.can_save = can_save;
        let new = self.new_file();
        match (can_save, new.is_dir()) {
            (true, true) => fs::remove_dir(new).unwrap(),
            (false, false) => fs::create_dir(new).unwrap(),
            _ => {}
        }
    }

    /// Another server starts with the files that there are, and a god puts the board where it was.
    fn crash(&mut self) {
        self.game.crash();
        self.game.start_again(1);
        self.people.clear();
        self.god = self.comes("zorbane", 9);
        self.game.see(&format!("give zorbane {BOARD}"));
        self.says(self.god, "drop board");
        // They read a long list at once.
        self.says(self.god, "continuous");
        self.told = false;
        self.stopped = true;
    }

    fn comes(&mut self, name: &str, trust: i32) -> u32 {
        let client = self.game.make(name);
        self.game.types(client, "1");
        self.game.see(&format!("place {name} {ROOM}"));
        self.game.see(&format!("set {name} trust {trust}"));
        client
    }

    /// What they read, also if they had to wait before the server took the line.
    fn says(&mut self, who: u32, line: &str) -> String {
        // What they have still to read of what others did.
        self.game.see("pulse");
        self.game.send(who, line);
        for _ in 0..40 {
            let mut seen = self.game.see("pulse");
            let text = seen.clients.remove(&who).expect("connected").text();
            if !text.trim().is_empty() {
                return text;
            }
        }
        panic!("no answer to {line}\n{}", self.game.log());
    }

    /// The text that this client writes on now, as far as it is.
    fn writes(&mut self, client: u32) -> Option<String> {
        let answer = self.game.ask(&format!("writes {client}")).remove(0);
        let text = answer.strip_prefix("text ")?;
        Some(String::from_utf8(unhex(text)).unwrap())
    }

    fn is_in_a_shape(&mut self, person: &str) -> bool {
        let Some(player) = self.people.get(person) else {
            return false;
        };
        let (name, client) = (player.name.clone(), player.client);
        let bodies = self.game.ask("bodies");
        let mut own = bodies
            .iter()
            .map(|line| line.split(' ').collect::<Vec<_>>());
        // is NAME PLAYER SHAPE CLIENT OWN INTO THINGS
        let own = own.find(|line| line[1].eq_ignore_ascii_case(&name));
        own.is_some_and(|line| line[4] != client.to_string())
    }

    /// The headline of each message, as the god reads it, and its text.
    fn board(&mut self) -> Vec<(String, String)> {
        let list = self.says(self.god, "look at board");
        let heads = list.lines().filter_map(|line| line.split_once(" : "));
        let heads: Vec<String> = heads.map(|(_, head)| head.trim_end().into()).collect();
        let read = |(n, head): (usize, String)| {
            let read = self.says(self.god, &format!("read {}", n + 1));
            let (_, text) = read.split_once("\n\r\n\r").expect("a message");
            // Behind it is the prompt of a god.
            let (text, prompt) = text.rsplit_once("\n\r").expect("a prompt");
            assert!(prompt.ends_with("> "), "{read}");
            (head, text.to_owned())
        };
        heads.into_iter().enumerate().map(read).collect()
    }

    /// The same as the file has it: a number, and each part with its length and a 0 at its end.
    fn saved(&self) -> Vec<(String, String)> {
        let Ok(file) = fs::read(self.file()) else {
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

    fn client(&self, person: &str) -> Option<u32> {
        self.people.get(person).map(|player| player.client)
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
                let client = self.comes(&name, 1);
                let player = Player {
                    name,
                    client,
                    begun: None,
                };
                self.people.insert(person, player);
                self.stopped = false;
                return true;
            }
            _ => {}
        }
        let Some(client) = self.client(&person) else {
            return false;
        };
        let name = self.people[&person].name.clone();
        let is_shaped = self.is_in_a_shape(&person);
        let writes = self.writes(client).is_some();
        let took = match action {
            "takes_shape" => {
                if is_shaped {
                    return false;
                }
                self.game.see(&format!("shape {name} {WOLF}"));
                true
            }
            "is_back" => {
                if !is_shaped {
                    return false;
                }
                self.game.see(&format!("do {name} {}", hex(b"return")));
                // Their own body is where they were pulled into the void.
                self.game.see(&format!("place {name} {ROOM}"));
                true
            }
            "begins" => {
                let text = of(1);
                if writes || self.texts.contains_key(&text) {
                    return false;
                }
                self.says(client, &format!("write {text}"));
                let took = self.writes(client).is_some();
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
                if !writes || of(1) != of(2) || !self.is_by(&of(1), &name) {
                    return false;
                }
                self.says(client, &line);
                self.typed.insert(line)
            }
            "ends" | "idles" | "stops_while_it_saves" | "leaves_a_text" => {
                if !writes || !self.is_by(&of(1), &name) {
                    return false;
                }
                match action {
                    "ends" => {
                        let read = self.says(client, "@");
                        self.told = read.contains(NOT_SAVED);
                    }
                    "idles" => self.idles(client, &name),
                    "leaves_a_text" => {
                        let failed = self.failed();
                        self.leaves(&person, is_shaped);
                        self.told = self.failed() > failed;
                    }
                    _ => {
                        if !self.can_save {
                            return false;
                        }
                        self.set_disk(args[2] == "true");
                        self.says(client, "@");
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
                self.leaves(&person, is_shaped);
                true
            }
            "removes" => {
                if writes {
                    return false;
                }
                let Some(number) = self.message(&of(1)) else {
                    return false;
                };
                let read = self.says(client, &format!("remove {number}"));
                self.told = read.contains(NOT_SAVED);
                read.contains("Message removed.")
            }
            _ => panic!("no such step: {action}"),
        };
        if took {
            self.stopped = false;
        }
        took
    }

    fn is_by(&self, text: &str, name: &str) -> bool {
        self.texts.get(text).is_some_and(|text| text.by == name)
    }

    /// How often the log says that a board was not saved.
    fn failed(&self) -> usize {
        self.game.log().matches(NOT_MADE).count()
    }

    /// Hours go by, in which everybody else does something.
    fn idles(&mut self, client: u32, name: &str) {
        let others = self.people.values().map(|player| player.client);
        let others: Vec<u32> = others.filter(|other| *other != client).collect();
        let mut read = String::new();
        for _ in 0..IDLE {
            for other in others.iter().chain([&self.god]) {
                self.game.send(*other, "stand");
            }
            read += &self.game.see("hour").clients[&client].text();
        }
        self.told = read.contains(NOT_SAVED);
        if self.writes(client).is_none() {
            // They leave the void on foot.
            self.says(client, "stand");
            self.game.see(&format!("place {name} {ROOM}"));
        }
    }

    fn leaves(&mut self, person: &str, is_shaped: bool) {
        let Player { name, client, .. } = self.people.remove(person).unwrap();
        let mut way = WAYS[self.left % WAYS.len()];
        self.left += 1;
        if is_shaped && way == "quit" {
            way = "gone";
        }
        self.game.see(&match way {
            "hangup" => format!("hangup {client}"),
            "quit" => format!("do {name} {}", hex(b"quit")),
            "purge" => format!("ends {name} purge"),
            way => format!("{way} {name}"),
        });
        for _ in 0..40 {
            let seen = self.game.see("pulse").clients;
            let stays = seen.get(&client).and_then(|client| client.state);
            if stays != Some(state::PLAYING) {
                if way != "hangup" && stays.is_some() {
                    self.game.see(&format!("hangup {client}"));
                }
                return;
            }
        }
        panic!("{name} is still there after {way}");
    }

    fn state(&mut self) -> Value {
        let clients = self.game.see("see").clients;
        let plays = |player: &Player| {
            let client = clients.get(&player.client);
            client.is_some_and(|client| client.state == Some(state::PLAYING))
        };
        let here = self.people.iter().filter(|(_, player)| plays(player));
        let here: Vec<String> = here.map(|(person, _)| person.clone()).collect();
        let shaped = here.iter().filter(|person| self.is_in_a_shape(person));
        let shaped: Vec<String> = shaped.cloned().collect();
        let mut writes = Vec::new();
        for person in &here {
            let client = self.client(person).unwrap();
            let Some(so_far) = self.writes(client) else {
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
    let program = std::env::var_os("SESSION").expect("SESSION is not set");
    let mut driver = Driver {
        game: Game::of(program.into()),
        god: 0,
        people: BTreeMap::new(),
        came: 0,
        left: 0,
        texts: BTreeMap::new(),
        typed: BTreeSet::new(),
        can_save: true,
        told: false,
        stopped: false,
    };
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
    driver.game.end();
}
