//! The steps of spec/treasury.spock: people bring gold and experience to their guild, and take gold.
//!
//! What everybody has, and what the guilds have, is asked of the server after each step, and what is in
//! their files is read from these. This program knows itself only which sums there are, who plays, and
//! whether `guilds.dat` has to be written again.

use std::collections::BTreeSet;
use std::mem;

use conformance::save::Save;
use conformance::steps;
use game::guilds::file;
use serde_json::{Value, json};

use super::{Fault, File, PEOPLE, Server, Sums, pairs};

/// `Thing`. Any of them together are a sum that tells which they are.
const THINGS: [(&str, Sums); 3] = [
    ("penny", sums(1, 0)),
    ("crown", sums(1_000, 0)),
    ("deeds", sums(0, 500)),
];
const EMPTY: &str = "1\n2\nFOO\n\n0\n0\n1\n0\n69\n";

const fn sums(gold: i64, experience: i64) -> Sums {
    Sums { gold, experience }
}

fn sum_of(things: &BTreeSet<String>) -> Sums {
    let has = THINGS.iter().filter(|(name, _)| things.contains(*name));
    has.fold(sums(0, 0), |all, (_, one)| {
        sums(all.gold + one.gold, all.experience + one.experience)
    })
}

fn things_of(sum: Sums) -> BTreeSet<String> {
    let is_there = |(_, one): &&(&str, Sums)| match one.experience {
        0 => sum.gold / one.gold % 1_000 == 1,
        experience => sum.experience == experience,
    };
    let things = THINGS.iter().filter(is_there);
    let things = things.map(|(name, _)| (*name).to_owned()).collect();
    assert_eq!(sum_of(&things), sum, "nobody has such a sum");
    things
}

struct Treasury {
    server: Box<dyn Server>,
    made: BTreeSet<String>,
    plays: BTreeSet<String>,
    is_behind: bool,
    ended: &'static str,
    told: bool,
}

impl Treasury {
    fn reset(&mut self) {
        self.server.resets();
        self.server.opens_guilds(Some(EMPTY.as_bytes()));
        for person in PEOPLE {
            self.server.makes(person);
            self.comes(person);
            self.server.has_now(person, Sums::default());
            self.server.leaves(person);
        }
        self.made.clear();
        self.plays.clear();
        self.is_behind = false;
        self.ended = "No";
        self.server.has_told();
        self.told = false;
    }

    fn comes(&mut self, person: &str) {
        self.server.comes(person);
        self.server.is_customer(person);
    }

    /// Another server is there, and opens the guilds as they are in their file.
    fn has_ended(&mut self, how: &'static str) {
        self.server.opens_guilds(None);
        self.plays.clear();
        self.is_behind = false;
        self.ended = how;
        self.server.has_told();
    }

    fn step(&mut self, action: &str, args: &[&str]) -> bool {
        let before = (mem::replace(&mut self.ended, "No"), self.told);
        let took = self.does(action, args);
        match took {
            true => self.told = self.server.has_told(),
            false => (self.ended, self.told) = before,
        }
        took
    }

    fn does(&mut self, action: &str, args: &[&str]) -> bool {
        match (action, args) {
            ("stops", _) => {
                self.server.stops();
                self.has_ended("Stopped");
                true
            }
            ("hour", [works]) => self.hour(*works == "true"),
            ("comes", [person]) if !self.plays.contains(*person) => {
                self.comes(person);
                self.plays.insert((*person).to_owned())
            }
            (_, [person, ..]) if !self.plays.contains(*person) => false,
            ("finds", [person, thing]) => {
                let is_new = self.made.insert((*thing).to_owned());
                if is_new {
                    let mut has = self.has(person);
                    has.insert((*thing).to_owned());
                    self.server.has_now(person, sum_of(&has));
                    self.server.says(person, "save");
                }
                is_new
            }
            ("saves", [person]) => {
                self.server.says(person, "save");
                true
            }
            ("leaves", [person]) => {
                self.server.leaves(person);
                self.plays.remove(*person)
            }
            ("brings" | "takes", [person, thing, end]) => {
                self.moves(person, thing, end, action == "brings")
            }
            _ => false,
        }
    }

    fn moves(&mut self, person: &str, thing: &str, end: &str, is_brought: bool) -> bool {
        let has_it = self.has(person).contains(thing);
        let is_there = things_of(self.server.chest()).contains(thing);
        if has_it != is_brought || is_there == is_brought {
            return false;
        }
        let known = THINGS.iter().find(|(name, _)| *name == thing);
        let sum = known.expect("as the model has them").1;
        let (line, [first, second]) = match (is_brought, sum.experience) {
            (true, 0) => (
                format!("deposit gold {}", sum.gold),
                [File::Guilds, File::Save(person)],
            ),
            (true, experience) => (
                format!("deposit exp {experience}"),
                [File::Guilds, File::Save(person)],
            ),
            (false, 0) => (
                format!("withdraw {}", sum.gold),
                [File::Save(person), File::Guilds],
            ),
            // Nobody takes it out.
            (false, _) => return false,
        };
        let fault = match end {
            "Goes" => Fault::None,
            "FirstFails" => Fault::Fails(first),
            "SecondFails" => Fault::Fails(second),
            "DiesBetween" => Fault::Kills(second),
            end => panic!("no such end: {end}"),
        };
        self.server.set_fault(fault);
        if end == "DiesBetween" {
            self.server.dies_of(person, &line);
            self.has_ended("Between");
            return true;
        }
        self.server.says(person, &line);
        self.server.set_fault(Fault::None);
        match (end, is_brought) {
            ("FirstFails", true) | ("SecondFails", false) => self.is_behind = true,
            // The guilds are left alone.
            ("FirstFails", false) => {}
            _ => self.is_behind = false,
        }
        true
    }

    fn hour(&mut self, works: bool) -> bool {
        if !self.is_behind {
            return false;
        }
        if !works {
            self.server.set_fault(Fault::Fails(File::Guilds));
        }
        self.server.hour();
        self.server.set_fault(Fault::None);
        self.is_behind = !works;
        true
    }

    fn has(&mut self, person: &str) -> BTreeSet<String> {
        things_of(self.server.sums(person))
    }

    fn saved(&self, person: &str) -> BTreeSet<String> {
        let file = self.server.file(File::Save(person));
        let points = Save::decode(&file.expect("they have a save"))
            .unwrap()
            .points;
        things_of(sums(points.gold.into(), points.exp.into()))
    }

    /// Nothing if the guild is not in the file any more, or the file is damaged.
    fn written(&self) -> BTreeSet<String> {
        let file = self.server.file(File::Guilds).unwrap_or_default();
        let guilds = file::read(&file).unwrap_or_default();
        let has = guilds.first();
        let has = has.map(|guild| sums(guild.gold, guild.about.experience));
        things_of(has.unwrap_or_default())
    }

    fn state(&mut self) -> Value {
        let mut has = Vec::new();
        for person in self.plays.clone() {
            has.extend(pairs(&person, self.has(&person)));
        }
        let saved = PEOPLE.iter();
        let saved = saved.flat_map(|person| pairs(person, self.saved(person)));
        json!({
            "saved": saved.collect::<Vec<_>>(),
            "made": self.made,
            "plays": self.plays,
            "has": has,
            "chest": things_of(self.server.chest()),
            "written": self.written(),
            "behind": self.is_behind,
            "ended": self.ended,
            "told": self.told,
        })
    }
}

pub fn serve(server: Box<dyn Server>) {
    let mut treasury = Treasury {
        server,
        made: BTreeSet::new(),
        plays: BTreeSet::new(),
        is_behind: false,
        ended: "No",
        told: false,
    };
    steps::serve(|step| {
        let took = match step {
            None => {
                treasury.reset();
                true
            }
            Some((action, args)) => treasury.step(action, args),
        };
        (took, treasury.state())
    });
    treasury.server.end();
}
