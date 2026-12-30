//! The shipped triggers. The independent evidence reader and the comparison
//! enumerate the same files without starting a server in the evidence job.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use game::world::number::RoomNumber;
use game::world::template::{self, Programs};

use super::play::{Owner, from_hex};

pub const WORLD: &str = "world::the_shipped_world_is_as_in_the_original";
pub const TEST: &str = "programs::generated::each_shipped_program_does_the_same";
pub const FLAGS: &str = "programs::generated::the_flag_game_is_the_same";
pub const CASES: u64 = 2;

/// What builders wrote that never does anything in the server either.
/// Identified by occurrence key so repeated identical headers on one owner
/// (such as Mob 32201's two `rand_prog 50` blocks) stay distinct.
pub const NEVER: [&str; 7] = [
    // Only monster 1808 would answer, and it has no programs.
    "shipped new Mob 1807 speech_prog #1",
    // A chance of 1 is none: a number from 1 to 100 has to be smaller.
    "shipped old Mob 699 rand_prog #1",
    // An item would have to be called "100".
    "shipped old Mob 3160 give_prog #1",
    // These ask what `$n` is. It is the monster itself, and nobody for an entry_prog.
    "shipped old Mob 4007 rand_prog #1",
    "shipped old Mob 4131 entry_prog #1",
    "shipped old Mob 30007 rand_prog #1",
    "shipped old Mob 32201 rand_prog #1",
];

/// The room of each team in the game with the flags, its name, and its hunters.
pub const RED: (i64, &str, i64) = (33300, "red", 32402);
pub const BLUE: (i64, &str, i64) = (33338, "blue", 32403);

pub fn flag_zone() -> u16 {
    crate::world::shipped().rooms[&RoomNumber(RED.0)].zone.0
}

/// The scripts of the shipped files, and whose they are.
fn scripts(texts: &template::Programs) -> Vec<(Owner, i64, &template::Script)> {
    let monsters = texts.monsters.iter();
    let monsters = monsters.map(|(n, script)| (Owner::Mob, i64::from(n.0), script));
    let items = texts.items.iter();
    let items = items.map(|(n, script)| (Owner::Object, i64::from(n.0), script));
    let rooms = texts.rooms.iter();
    let rooms = rooms.map(|(n, script)| (Owner::Room, n.0, script));
    let zones = texts.zones.iter();
    let zones = zones.map(|(n, script)| (Owner::Zone, n.0 as i64, script));
    monsters.chain(items).chain(rooms).chain(zones).collect()
}

pub enum Code<'a> {
    New(&'a template::Script, &'a template::Function),
    Old(&'a template::OldProgram),
}

/// A trigger may share a name and a heading with others of the same owner.
/// Distinguish those in the order in which the game reads the list.
pub struct Trial {
    pub owner: (Owner, i64),
    heading: String,
    key: String,
}

const ATTEMPT: &str = " try ";

/// The trial is the same even if this host needed another attempt.
pub fn scenario(label: &str) -> &str {
    label.rsplit_once(ATTEMPT).map_or(label, |(trial, _)| trial)
}

impl Trial {
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn label(&self, attempt: u32) -> String {
        format!("{}{ATTEMPT}{attempt}", self.key)
    }

    /// The flag game has its own scenarios with teams and their orders.
    pub fn by_hand(&self, flags: u16) -> bool {
        let (owner, number) = self.owner;
        match owner {
            Owner::Zone => number == i64::from(flags),
            Owner::Mob => {
                [RED.2, BLUE.2].contains(&number) && self.heading.starts_with("speech_prog")
            }
            Owner::Room | Owner::Object => [RED.0, BLUE.0].contains(&number),
        }
    }

    pub fn quiet(&self) -> bool {
        NEVER.contains(&self.key.as_str())
    }

    pub fn limit(&self) -> u32 {
        if self.quiet() { 10 } else { 300 }
    }
}

pub fn started(function: &template::Function) -> bool {
    function.is_trigger() || function.name.as_bytes().eq_ignore_ascii_case(b"track_prog")
}

pub fn trials(texts: &Programs) -> Vec<(Trial, Code<'_>)> {
    let mut counts = BTreeMap::new();
    let mut key = |which: &str, owner: Owner, number: i64, trigger: &str| {
        let group = format!("shipped {which} {owner:?} {number} {trigger}");
        let next = counts.entry(group.clone()).or_insert(0_u32);
        *next += 1;
        format!("{group} #{next}")
    };
    let mut all = Vec::new();
    for (owner, number, script) in scripts(texts) {
        for trigger in script.functions.iter().filter(|other| started(other)) {
            let trial = Trial {
                owner: (owner, number),
                heading: format!("{}({})", trigger.name, trigger.parameters),
                key: key("new", owner, number, &trigger.name.to_string()),
            };
            all.push((trial, Code::New(script, trigger)));
        }
    }
    for (number, programs) in &texts.old {
        let number = i64::from(number.0);
        for program in programs {
            let trigger = program.trigger.name();
            let argument = String::from_utf8_lossy(program.argument.as_bytes());
            let trial = Trial {
                owner: (Owner::Mob, number),
                heading: format!("{trigger} {}", argument.trim()),
                key: key("old", Owner::Mob, number, trigger),
            };
            all.push((trial, Code::Old(program)));
        }
    }
    all
}

/// The raw C++ table retains every occurrence, even when two of one
/// owner's triggers have the same name and text. Read it before the
/// comparisons decide which ones to play as a team.
pub fn check_inventory(lines: &[String], trials: &[(Trial, Code<'_>)], flags: u16) {
    use crate::program_list::Language::{New, Old};

    fn same(hex: &str, bytes: &[u8]) -> bool {
        hex.len() == bytes.len() * 2 && from_hex(hex) == bytes
    }

    let mut loaded = BTreeMap::new();
    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        let (language, owner, number, name, head, body) = match fields[..] {
            ["program", owner, number, name, head, body] => (New, owner, number, name, head, body),
            ["old", number, name, head, body] => (Old, "mob", number, name, head, body),
            ["program" | "old", ..] => panic!("incomplete server program"),
            _ => continue,
        };
        if language == Old || crate::program_list::new_trigger(name.as_bytes()) {
            let key = (language, owner, number.parse::<i64>().unwrap());
            let queue = loaded.entry(key).or_insert_with(VecDeque::new);
            queue.push_back((name, head, body));
        }
    }

    let mut keys = BTreeSet::new();
    for (trial, code) in trials {
        assert!(
            keys.insert(trial.key()),
            "same trial twice: {}",
            trial.key()
        );
        let (language, name, args, text) = match code {
            Code::New(_, f) => (New, f.name.as_bytes(), &f.parameters, &f.code),
            Code::Old(p) => (Old, p.trigger.name().as_bytes(), &p.argument, &p.commands),
        };
        let (owner, number) = trial.owner;
        let key = (language, owner.name(), number);
        let Some((trigger, head, body)) = loaded.get_mut(&key).and_then(VecDeque::pop_front) else {
            panic!("no C++ trigger for {}", trial.key());
        };
        assert!(
            trigger.as_bytes() == name
                && same(head, args.as_bytes())
                && same(body, text.as_bytes()),
            "C++ trigger differs from {}",
            trial.key()
        );
        if trial.by_hand(flags) {
            // These are the only events that the separate flag game sends.
            let offered = match owner {
                Owner::Mob => trigger == "speech_prog",
                Owner::Room => trigger == "command_prog",
                Owner::Zone => matches!(trigger, "death_prog" | "arena_prog"),
                Owner::Object => false,
            };
            assert!(
                language == New && offered,
                "no flag case for {}",
                trial.key()
            );
        }
    }
    for ((_, owner, number), rows) in loaded {
        if let Some((name, ..)) = rows.front() {
            panic!("missing C++ trigger of {owner} {number}: {name}");
        }
    }
}
