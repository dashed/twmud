//! Lets `spock test` have people send each other things: the driver for the test in
//! spec/letters.spock.
//!
//! It asks the C++ server, through the program that `SESSION` names (`drive/session.c`). What somebody
//! has is asked of the server after each step, and what is in the saves and the letters is read from
//! the files. This program knows itself only what it has done: which things there were, and who was
//! deleted. That a file cannot be written, and that the server dies between two of them, is the work
//! of interpose/fileops.c.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use conformance::save::Save;
use conformance::session::{Game, PASSWORD, state};
use conformance::steps;
use serde_json::{Value, json};

/// `Person` in the model. A player has a longer name.
const PEOPLE: [&str; 2] = ["ann", "ben"];
/// `Thing`, and what it is in the files of the world: nothing that newcomers bring, not in name either.
const THINGS: [(&str, i32); 2] = [("biscuit", 3013), ("sword", 3022)];
/// Rooms without anything special, but that nobody can make a sound in the other one: letters for
/// whoever is there wait.
const ROOM: i64 = 373;
const SILENT: i64 = 335;
const SAVES: &str = "players.d/";
const LETTERS: &str = ".mail";

struct Driver {
    game: Game,
    /// Those who play.
    clients: BTreeMap<String, u32>,
    known: BTreeSet<String>,
    made: BTreeSet<String>,
    gone: BTreeSet<String>,
    /// How things went from hand to hand up to now: by `give` and by `post` in turn.
    handed: usize,
    stopped: bool,
}

fn full(person: &str) -> String {
    format!("prop{person}")
}

impl Driver {
    fn reset(&mut self) {
        for letter in 'a'..='z' {
            fs::create_dir_all(self.game.lib().join(format!("mail/{letter}"))).unwrap();
        }
        for person in PEOPLE {
            let _ = fs::remove_file(self.letters_of(person));
        }
        // Nobody is counted twice, and nobody has a character.
        self.game.crash();
        self.game.start_again(1);
        self.clients.clear();
        self.made.clear();
        self.gone.clear();
        for person in PEOPLE {
            self.makes(person);
        }
        self.known = PEOPLE.map(str::to_owned).into();
        self.handed = 0;
        self.stopped = false;
    }

    fn letters_of(&self, person: &str) -> PathBuf {
        let name = full(person);
        let path = format!("mail/{}/{name}.mail", &name[..1]);
        self.game.lib().join(path)
    }

    fn save_of(&self, person: &str) -> PathBuf {
        let name = full(person);
        let path = format!("{SAVES}{}/{name}", &name[..1]);
        self.game.lib().join(path)
    }

    /// Somebody new, who does not go into the game yet.
    fn makes(&mut self, person: &str) {
        let client = self.game.make(&full(person));
        self.game.see(&format!("hangup {client}"));
        self.game.see("run 5");
    }

    /// They stand at the menu.
    fn logs_in(&mut self, person: &str) -> u32 {
        let (client, _) = self.game.connect("10.0.0.1");
        self.game.see("pulse");
        for line in [&full(person), PASSWORD] {
            self.game.types(client, line);
        }
        self.types_until(client, "", state::MENU);
        client
    }

    fn types_until(&mut self, client: u32, line: &str, wanted: u8) {
        for _ in 0..5 {
            if self.game.types(client, line).state == Some(wanted) {
                return;
            }
        }
        panic!("client {client} does not come to {wanted}");
    }

    fn comes(&mut self, person: &str) {
        let client = self.logs_in(person);
        self.types_until(client, "1", state::PLAYING);
        let name = full(person);
        self.game.see(&format!("place {name} {ROOM}"));
        // Enough for the elf, and strong enough for whatever there is.
        self.game.see(&format!("set {name} level 30"));
        self.game.see(&format!("set {name} gold 100000"));
        self.clients.insert(person.to_owned(), client);
    }

    /// What they read, also if they had to wait before the server took the line.
    fn says(&mut self, client: u32, line: &str) -> String {
        self.game.see("pulse");
        self.game.send(client, line);
        for _ in 0..40 {
            let mut seen = self.game.see("pulse");
            let text = seen.clients.remove(&client).expect("connected").text();
            if !text.trim().is_empty() {
                return text;
            }
        }
        panic!("no answer to {line}\n{}", self.game.log());
    }

    /// Two files are written, one after the other, whose paths have these parts in them.
    fn writes(&mut self, client: u32, line: &str, files: [&str; 2], end: &str) -> String {
        let [first, second] = files;
        self.game.see(&match end {
            "Goes" => "disk works -".to_owned(),
            "FirstFails" => format!("disk fails {first}"),
            "SecondFails" => format!("disk fails {second}"),
            "DiesBetween" => format!("disk kills {second}"),
            end => panic!("no such end: {end}"),
        });
        if end == "DiesBetween" {
            assert!(self.game.dies_of(client, line), "it has outlived {line}");
            self.has_stopped();
            return String::new();
        }
        let read = self.says(client, line);
        self.game.see("disk works -");
        read
    }

    fn has_stopped(&mut self) {
        self.clients.clear();
        self.stopped = true;
    }

    /// Whether the server takes this step now.
    fn step(&mut self, action: &str, args: &[&str]) -> bool {
        let had_stopped = std::mem::take(&mut self.stopped);
        let took = self.does(action, args);
        if !took {
            self.stopped = had_stopped;
        }
        for (person, client) in self.clients.clone() {
            self.has_each_once(&person, client);
        }
        took
    }

    fn does(&mut self, action: &str, args: &[&str]) -> bool {
        if action == "stops" {
            self.game.crash();
            self.has_stopped();
            return true;
        }
        let person = args[0];
        let client = self.clients.get(person).copied();
        match (action, client) {
            ("comes", None) if self.known.contains(person) => {
                self.comes(person);
                true
            }
            ("is_made", None) if !self.known.contains(person) => {
                self.makes(person);
                self.known.insert(person.to_owned())
            }
            ("is_deleted", None) if self.known.contains(person) => {
                self.is_deleted(person);
                true
            }
            ("leaves", Some(client)) => {
                self.types_until(client, "quit", state::MENU);
                self.game.see(&format!("hangup {client}"));
                self.game.see("run 5");
                self.clients.remove(person);
                true
            }
            ("gets", Some(client)) => {
                if !self.made.insert(args[1].to_owned()) {
                    return false;
                }
                let kind = kind(args[1]);
                self.game.see(&format!("give {} {kind}", full(person)));
                self.says(client, "save");
                true
            }
            ("posts", Some(client)) => self.posts(client, args),
            ("hands", Some(client)) => self.hands(client, args),
            ("receives", Some(client)) => {
                let files = [SAVES, LETTERS];
                let had = self.letters_of(person).exists();
                let read = match (had, args[1]) {
                    // The server would not die of it.
                    (false, "DiesBetween") => return false,
                    (_, end) => self.writes(client, "receive", files, end),
                };
                !read.contains("I have nothing in storage for you")
            }
            _ => false,
        }
    }

    fn is_deleted(&mut self, person: &str) {
        let has = self.things_at(person);
        let client = self.logs_in(person);
        // The server closes the connection with the last answer that it wants.
        for line in ["5", PASSWORD, "yes", "y"] {
            self.game.send(client, line);
            self.game.see("pulse");
        }
        self.game.see(&format!("hangup {client}"));
        self.game.see("run 5");
        assert!(!self.save_of(person).exists(), "{person} is not deleted");
        self.known.remove(person);
        // What was nowhere else is gone with them.
        let others = PEOPLE.iter().filter(|other| **other != person);
        let kept: BTreeSet<String> = others.flat_map(|other| self.kept_by(other)).collect();
        self.gone.extend(has.difference(&kept).cloned());
    }

    /// What is in the save or in the letters of somebody.
    fn things_at(&self, person: &str) -> BTreeSet<String> {
        let mut things = self.saved(person);
        things.extend(self.waits(person));
        things
    }

    /// The same, but for what they have sent away since they were saved.
    fn kept_by(&mut self, person: &str) -> BTreeSet<String> {
        let mut saved = self.saved(person);
        if self.clients.contains_key(person) {
            let has = self.has(person);
            saved.retain(|thing| has.contains(thing));
        }
        saved.extend(self.waits(person));
        saved
    }

    /// To somebody who is not there to take it.
    fn posts(&mut self, client: u32, args: &[&str]) -> bool {
        let &[from, to, thing, end] = args else {
            panic!("{args:?}")
        };
        if from == to || !self.has(from).contains(thing) || !self.known.contains(to) {
            return false;
        }
        let is_there = self.clients.contains_key(to);
        if is_there {
            self.game.see(&format!("place {} {SILENT}", full(to)));
        }
        let line = format!("post {thing} {}", full(to));
        let read = self.writes(client, &line, [LETTERS, SAVES], end);
        if is_there && !self.stopped {
            self.game.see(&format!("place {} {ROOM}", full(to)));
        }
        let wanted = match end {
            "DiesBetween" => return true,
            "FirstFails" => "I am unable to store mail",
            _ => "She smiles and melts into the earth.",
        };
        assert!(read.contains(wanted), "{line}, {end}: {read}");
        true
    }

    fn hands(&mut self, client: u32, args: &[&str]) -> bool {
        let &[from, to, thing, end] = args else {
            panic!("{args:?}")
        };
        let takes = self.clients.contains_key(to);
        if from == to || !takes || end == "FirstFails" || !self.has(from).contains(thing) {
            return false;
        }
        let way = ["give", "post"][self.handed % 2];
        self.handed += 1;
        let line = format!("{way} {thing} {}", full(to));
        // The folder of both is the same one, and nothing is about it alone.
        let files = [to, from].map(|person| format!("{SAVES}p/{}", full(person)));
        let read = self.writes(client, &line, [&files[0], &files[1]], end);
        let done = ["You give", "She smiles and vanishes."];
        let done = done.iter().any(|done| read.contains(done));
        assert!(done || end == "DiesBetween", "{line}, {end}: {read}");
        true
    }

    /// After a stop a thing can be there twice, and then somebody can come to have both, which the
    /// model does not tell from one. They were saved with both just now.
    fn has_each_once(&mut self, person: &str, client: u32) {
        let kinds = self.kinds(person);
        for (thing, kind) in THINGS {
            let count = kinds.iter().filter(|one| **one == kind).count();
            for _ in 1..count {
                self.says(client, &format!("junk {thing}"));
            }
            if count > 1 {
                self.says(client, "save");
            }
        }
    }

    fn has(&mut self, person: &str) -> BTreeSet<String> {
        things(&self.kinds(person))
    }

    /// Of all that they carry.
    fn kinds(&mut self, person: &str) -> Vec<i32> {
        let name = full(person);
        let bodies = self.game.ask("bodies");
        let mut lines = bodies
            .iter()
            .map(|line| line.split(' ').collect::<Vec<_>>());
        // is NAME PLAYER SHAPE CLIENT OWN INTO THINGS
        let line = lines.find(|line| line[1].eq_ignore_ascii_case(&name));
        let line = line.unwrap_or_else(|| panic!("{name} is not there: {bodies:?}"));
        let kinds = line[7].split(',').filter_map(|kind| kind.parse().ok());
        kinds.collect()
    }

    fn saved(&self, person: &str) -> BTreeSet<String> {
        let Ok(file) = fs::read(self.save_of(person)) else {
            return BTreeSet::new();
        };
        let save = Save::decode(&file).unwrap();
        let kinds = save.objects.iter().map(|thing| i32::from(thing.vnum));
        things(&kinds.collect::<Vec<_>>())
    }

    /// What is in their letters. The name of a thing is in its letter.
    fn waits(&self, person: &str) -> BTreeSet<String> {
        let file = fs::read(self.letters_of(person)).unwrap_or_default();
        let has = |word: &str| file.windows(word.len()).any(|part| part == word.as_bytes());
        let names = THINGS.map(|(name, _)| name).into_iter();
        names.filter(|name| has(name)).map(str::to_owned).collect()
    }

    fn state(&mut self) -> Value {
        let playing: Vec<String> = self.clients.keys().cloned().collect();
        let mut has = Vec::new();
        for person in &playing {
            has.extend(pairs(person, self.has(person)));
        }
        let all = |of: &dyn Fn(&str) -> BTreeSet<String>| {
            let pairs = PEOPLE.iter().flat_map(|person| pairs(person, of(person)));
            pairs.collect::<Vec<_>>()
        };
        json!({
            "known": self.known,
            "plays": playing,
            "made": self.made,
            "has": has,
            "saved": all(&|person| self.saved(person)),
            "letters": all(&|person| self.waits(person)),
            "gone": self.gone,
            "stopped": self.stopped,
        })
    }
}

fn pairs(person: &str, things: BTreeSet<String>) -> Vec<[String; 2]> {
    let pair = |thing| [person.to_owned(), thing];
    things.into_iter().map(pair).collect()
}

fn kind(thing: &str) -> i32 {
    let is = THINGS.iter().find(|(name, _)| *name == thing);
    is.expect("as the model has them").1
}

/// Those of the model among these kinds. Everybody has other things too.
fn things(kinds: &[i32]) -> BTreeSet<String> {
    let those = THINGS.iter().filter(|(_, kind)| kinds.contains(kind));
    those.map(|(name, _)| (*name).to_owned()).collect()
}

fn main() {
    let program = std::env::var_os("SESSION").expect("SESSION is not set");
    let mut driver = Driver {
        game: Game::recorded_of(program.into(), "prop"),
        clients: BTreeMap::new(),
        known: BTreeSet::new(),
        made: BTreeSet::new(),
        gone: BTreeSet::new(),
        handed: 0,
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
