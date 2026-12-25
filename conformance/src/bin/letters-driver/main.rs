//! Lets `spock test` have people send each other things: the driver for the tests in
//! spec/letters.spock. With `treasury` behind the server they bring them to their guild: that is
//! spec/treasury.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `SESSION` names (`drive/session.c`),
//! and with `--rust` the mail and the players of `game`. What somebody has is asked of the server after
//! each step, and what is in the saves and the letters is read from the files. This program knows itself
//! only what it has done: which things there were, and who was deleted.

use std::collections::BTreeSet;

use conformance::save::Save;
use conformance::steps;
use serde_json::{Value, json};

mod cpp;
mod rust;
mod treasury;

/// `Person` in the model. A player has a longer name.
const PEOPLE: [&str; 2] = ["ann", "ben"];
/// `Thing`, and what it is in the files of the world: nothing that newcomers bring, not in name either.
const THINGS: [(&str, i32); 2] = [("biscuit", 3013), ("sword", 3022)];
/// Rooms without anything special, but that nobody can make a sound in the other one: letters for
/// whoever is there wait.
const ROOM: i64 = 373;
const SILENT: i64 = 335;
/// Strong enough for whatever there is.
const LEVEL: u8 = 30;
/// Coins for the elf.
const ENOUGH: u32 = 100_000;

/// Whose it is.
#[derive(Clone, Copy, Debug)]
enum File<'a> {
    Save(&'a str),
    Letters(&'a str),
    /// `guilds.dat`
    Guilds,
}

/// What becomes of the server when it is about to change this file.
#[derive(Clone, Copy, Debug)]
enum Fault<'a> {
    None,
    Fails(File<'a>),
    Kills(File<'a>),
}

/// All that a server has to be asked and told.
trait Server {
    /// Nobody has a character, nothing is sent, and the disk works.
    fn resets(&mut self);
    /// Nobody stops it: it is killed. Another one starts with the files that there are.
    fn stops(&mut self);

    /// Somebody new, who does not go into the game yet.
    fn makes(&mut self, person: &str);
    fn deletes(&mut self, person: &str);
    /// They play, as their save has them.
    fn comes(&mut self, person: &str);
    /// They are at [`LEVEL`] now, and have [`ENOUGH`] coins.
    fn is_rich(&mut self, person: &str);
    fn leaves(&mut self, person: &str);
    /// They carry one more of this kind.
    fn gets(&mut self, person: &str, kind: i32);
    /// Whether nobody can make a sound around them from now on.
    fn is_silenced(&mut self, person: &str, is_silent: bool);

    fn set_fault(&mut self, fault: Fault<'_>);
    /// They type this. What they read.
    fn says(&mut self, person: &str, line: &str) -> String;
    /// The same, and it kills the server. Another one has started then.
    fn dies_of(&mut self, person: &str, line: &str);

    /// The kinds of all that they carry.
    fn has(&mut self, person: &str) -> Vec<i32>;
    fn file(&self, file: File<'_>) -> Option<Vec<u8>>;

    /// The game has guilds from now on: those that this file has, if there is one, or else those that
    /// theirs has.
    fn opens_guilds(&mut self, file: Option<&[u8]>);
    /// They stand in the bank of the guilds, as somebody whom guild 1 trusts.
    fn is_customer(&mut self, person: &str);
    fn has_now(&mut self, person: &str, sums: Sums);
    fn sums(&mut self, person: &str) -> Sums;
    /// What guild 1 has.
    fn chest(&mut self) -> Sums;
    /// An hour of the game begins.
    fn hour(&mut self);
    /// Whether the log says, since this was asked last, that a file could not be written.
    fn has_told(&mut self) -> bool;

    fn end(self: Box<Self>);
}

/// Gold, and experience.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sums {
    gold: i64,
    experience: i64,
}

struct Driver {
    server: Box<dyn Server>,
    plays: BTreeSet<String>,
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
    fn new(server: Box<dyn Server>) -> Driver {
        Driver {
            server,
            plays: BTreeSet::new(),
            known: BTreeSet::new(),
            made: BTreeSet::new(),
            gone: BTreeSet::new(),
            handed: 0,
            stopped: false,
        }
    }

    fn reset(&mut self) {
        self.server.resets();
        for person in PEOPLE {
            self.server.makes(person);
        }
        self.known = PEOPLE.map(str::to_owned).into();
        self.plays.clear();
        self.made.clear();
        self.gone.clear();
        self.handed = 0;
        self.stopped = false;
    }

    /// The two files are written, one after the other. What whoever types this reads.
    fn writes(&mut self, person: &str, line: &str, files: [File<'_>; 2], end: &str) -> String {
        let [first, second] = files;
        self.server.set_fault(match end {
            "Goes" => Fault::None,
            "FirstFails" => Fault::Fails(first),
            "SecondFails" => Fault::Fails(second),
            "DiesBetween" => Fault::Kills(second),
            end => panic!("no such end: {end}"),
        });
        if end == "DiesBetween" {
            self.server.dies_of(person, line);
            self.has_stopped();
            return String::new();
        }
        let read = self.server.says(person, line);
        self.server.set_fault(Fault::None);
        read
    }

    fn has_stopped(&mut self) {
        self.plays.clear();
        self.stopped = true;
    }

    /// Whether the server takes this step now.
    fn step(&mut self, action: &str, args: &[&str]) -> bool {
        let had_stopped = std::mem::take(&mut self.stopped);
        let took = self.does(action, args);
        if !took {
            self.stopped = had_stopped;
        }
        for person in self.plays.clone() {
            self.has_each_once(&person);
        }
        took
    }

    fn does(&mut self, action: &str, args: &[&str]) -> bool {
        if action == "stops" {
            self.server.stops();
            self.has_stopped();
            return true;
        }
        let person = args[0];
        let plays = self.plays.contains(person);
        let known = self.known.contains(person);
        match action {
            "comes" if known && !plays => {
                self.server.comes(person);
                self.server.is_rich(person);
                self.plays.insert(person.to_owned())
            }
            "is_made" if !known => {
                self.server.makes(person);
                self.known.insert(person.to_owned())
            }
            "is_deleted" if known && !plays => {
                self.is_deleted(person);
                true
            }
            "leaves" if plays => {
                self.server.leaves(person);
                self.plays.remove(person)
            }
            "gets" if plays => {
                if !self.made.insert(args[1].to_owned()) {
                    return false;
                }
                self.server.gets(person, kind(args[1]));
                self.server.says(person, "save");
                true
            }
            "posts" if plays => self.posts(args),
            "hands" if plays => self.hands(args),
            "receives" if plays => {
                let has_letters = self.server.file(File::Letters(person)).is_some();
                if !has_letters && args[1] == "DiesBetween" {
                    // The server would not die of it.
                    return false;
                }
                let files = [File::Save(person), File::Letters(person)];
                let read = self.writes(person, "receive", files, args[1]);
                !read.contains("I have nothing in storage for you")
            }
            _ => false,
        }
    }

    fn is_deleted(&mut self, person: &str) {
        let has = self.things_at(person);
        self.server.deletes(person);
        let save = self.server.file(File::Save(person));
        assert!(save.is_none(), "{person} is not deleted");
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
        if self.plays.contains(person) {
            let has = self.has(person);
            saved.retain(|thing| has.contains(thing));
        }
        saved.extend(self.waits(person));
        saved
    }

    /// To somebody who is not there to take it.
    fn posts(&mut self, args: &[&str]) -> bool {
        let &[from, to, thing, end] = args else {
            panic!("{args:?}")
        };
        if from == to || !self.has(from).contains(thing) || !self.known.contains(to) {
            return false;
        }
        let is_there = self.plays.contains(to);
        if is_there {
            self.server.is_silenced(to, true);
        }
        let line = format!("post {thing} {}", full(to));
        let files = [File::Letters(to), File::Save(from)];
        let read = self.writes(from, &line, files, end);
        if is_there && !self.stopped {
            self.server.is_silenced(to, false);
        }
        let wanted = match end {
            "DiesBetween" => return true,
            "FirstFails" => "I am unable to store mail",
            _ => "She smiles and melts into the earth.",
        };
        assert!(read.contains(wanted), "{line}, {end}: {read}");
        true
    }

    fn hands(&mut self, args: &[&str]) -> bool {
        let &[from, to, thing, end] = args else {
            panic!("{args:?}")
        };
        let takes = self.plays.contains(to);
        if from == to || !takes || end == "FirstFails" || !self.has(from).contains(thing) {
            return false;
        }
        let way = ["give", "post"][self.handed % 2];
        self.handed += 1;
        let line = format!("{way} {thing} {}", full(to));
        let read = self.writes(from, &line, [to, from].map(File::Save), end);
        let done = ["You give", "She smiles and vanishes."];
        let done = done.iter().any(|done| read.contains(done));
        assert!(done || end == "DiesBetween", "{line}, {end}: {read}");
        true
    }

    /// After a stop a thing can be there twice, and then somebody can come to have both, which the
    /// model does not tell from one. They were saved with both just now.
    fn has_each_once(&mut self, person: &str) {
        let kinds = self.server.has(person);
        for (thing, kind) in THINGS {
            let count = kinds.iter().filter(|one| **one == kind).count();
            for _ in 1..count {
                self.server.says(person, &format!("junk {thing}"));
            }
            if count > 1 {
                self.server.says(person, "save");
            }
        }
    }

    fn has(&mut self, person: &str) -> BTreeSet<String> {
        things(&self.server.has(person))
    }

    fn saved(&self, person: &str) -> BTreeSet<String> {
        let Some(file) = self.server.file(File::Save(person)) else {
            return BTreeSet::new();
        };
        let save = Save::decode(&file).unwrap();
        let kinds = save.objects.iter().map(|thing| i32::from(thing.vnum));
        things(&kinds.collect::<Vec<_>>())
    }

    /// What is in their letters. The name of a thing is in its letter.
    fn waits(&self, person: &str) -> BTreeSet<String> {
        let file = self.server.file(File::Letters(person)).unwrap_or_default();
        let has = |word: &str| file.windows(word.len()).any(|part| part == word.as_bytes());
        let names = THINGS.map(|(name, _)| name).into_iter();
        names.filter(|name| has(name)).map(str::to_owned).collect()
    }

    fn state(&mut self) -> Value {
        let playing: Vec<String> = self.plays.iter().cloned().collect();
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
    let is_treasury = std::env::args().nth(2).as_deref() == Some("treasury");
    // It is in the paths of all files that the model has: the names of the players, or those of the saves
    // and `guilds.dat`.
    let watched = if is_treasury { ".d" } else { "prop" };
    let server: Box<dyn Server> = match std::env::args().nth(1).as_deref() {
        Some("--cpp") => Box::new(cpp::Cpp::new(watched)),
        Some("--rust") => Box::new(rust::Rust::new()),
        other => panic!("letters-driver --cpp or --rust, not {other:?}"),
    };
    if is_treasury {
        return treasury::serve(server);
    }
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
