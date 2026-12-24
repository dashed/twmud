//! Plays a history on the C++ server and in Rust, and compares.

use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::compile::Build;
use crate::{repo, world};
use game::program::{Problems, Programs};
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use game::world::template::{self, OldProgram, Trigger};
use game::world::text::Text;

use super::host::{Host, Reached};
use super::play::{Hex, Original, Owner, Request};
use super::tables::{Tables, scripts, somewhere};

pub struct Both {
    pub original: Original,
    pub tables: Tables,
    /// The shipped programs, as texts and as they are read.
    pub texts: template::Programs,
    pub shipped: Programs,
    pub problems: Problems,
}

/// One for the whole suite: the server takes seconds to load.
pub fn both() -> MutexGuard<'static, Both> {
    static BOTH: OnceLock<Mutex<Both>> = OnceLock::new();
    let both = BOTH.get_or_init(|| Mutex::new(Both::start()));
    // A failed comparison leaves it as it was: each history has a process of its own.
    both.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Both {
    pub fn start() -> Both {
        let original = Original::start(Build::Normal);
        let files = world::files(&repo().join("lib"));
        let texts = template::load(&files).unwrap().definitions.programs;
        let (shipped, problems) = Programs::read(&texts);
        Both {
            tables: Tables::read(&original.tables),
            original,
            texts,
            shipped,
            problems,
        }
    }

    /// What the server does in a history.
    pub fn play(&mut self, seed: u64, history: &[Request]) -> Vec<String> {
        self.original.play(seed, history)
    }

    /// The shipped programs with those of a history. The server's own reader has taken its files
    /// apart, and says so in `lines`.
    fn programs(&self, history: &[Request], lines: &[String]) -> Programs {
        // To read them all takes long: of the monsters, those that come into the game are enough,
        // and the first of the files, whose number every player has.
        let comes = |number: &MonsterNumber, request: &Request| match request {
            Request::Mob(kind, _) => *kind == i64::from(number.0),
            _ => false,
        };
        let is_there = |number: &MonsterNumber| {
            let first = self.tables.monsters.first() == Some(&i64::from(number.0));
            first || history.iter().any(|request| comes(number, request))
        };
        let all = &self.texts;
        let monsters = all.monsters.iter().filter(|(number, _)| is_there(number));
        let old = all.old.iter().filter(|(number, _)| is_there(number));
        let mut texts = template::Programs {
            monsters: monsters.map(|(n, text)| (*n, text.clone())).collect(),
            old: old.map(|(n, texts)| (*n, texts.clone())).collect(),
            items: all.items.clone(),
            rooms: all.rooms.clone(),
            zones: all.zones.clone(),
        };
        for (owner, number, script) in scripts(lines) {
            match owner {
                Owner::Mob => texts.monsters.insert(MonsterNumber(number as i32), script),
                Owner::Object => texts.items.insert(ItemNumber(number as i32), script),
                Owner::Room => texts.rooms.insert(RoomNumber(number), script),
                Owner::Zone => texts.zones.insert(ZoneNumber(number as _), script),
            };
        }
        for request in history {
            if let Request::Old(number, trigger, argument, commands) = request {
                let program = OldProgram {
                    trigger: Trigger::named(trigger.as_bytes()).unwrap(),
                    argument: Text::from(&argument[..]),
                    commands: Text::from(&commands[..]),
                    at: somewhere(),
                };
                let all = texts.old.entry(MonsterNumber(*number as i32)).or_default();
                all.insert(0, program);
            }
        }
        Programs::read(&texts).0
    }

    /// Has the server play a history, and gives `run` the same one for Rust.
    pub fn in_rust<R>(&mut self, seed: u64, history: &[Request], run: impl FnOnce(Host) -> R) -> R {
        let mut lines = self.play(seed, history);
        assert_eq!(lines.last().unwrap(), "over", "the server ended");
        // The server logs each time that it looks at an entry_prog, for whoever wrote that.
        let notes = ["entry_prog found", "entry_prog going"];
        let notes = notes.map(|note| format!("log {}", Hex(note.as_bytes())));
        lines.retain(|line| !notes.contains(line));
        let is_shipped =
            |request: &Request| !matches!(request, Request::Program(..) | Request::Old(..));
        let changed;
        let programs = if history.iter().all(is_shipped) {
            &self.shipped
        } else {
            changed = self.programs(history, &lines);
            &changed
        };
        run(Host::new(&self.tables, programs, history, &lines))
    }

    /// Fails unless Rust does exactly what the server does.
    pub fn same(&mut self, seed: u64, history: &[Request]) -> Reached {
        self.in_rust(seed, history, |host| host.play())
    }
}
