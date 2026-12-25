//! Plays a history on the C++ server and in Rust, and compares.

use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::{Condvar, Mutex};

use crate::compile::{Build, driver};
use crate::world;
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

/// So many at most in one run of the suite: a server takes seconds to load, and each has the whole
/// world in memory.
const MOST: usize = 3;

struct Pool {
    free: Vec<Both>,
    started: usize,
}

static POOL: Mutex<Pool> = Mutex::new(Pool {
    free: Vec::new(),
    started: 0,
});
static GIVEN_BACK: Condvar = Condvar::new();

/// One of those that the tests share, until this is dropped.
pub struct Shared(Option<Both>);

/// Waits until one is free.
pub fn both() -> Shared {
    let mut pool = POOL.lock().unwrap();
    loop {
        if let Some(both) = pool.free.pop() {
            return Shared(Some(both));
        }
        if pool.started < MOST {
            pool.started += 1;
            drop(pool);
            let mut shared = Shared(None);
            shared.0 = Some(Both::start(&driver("programs", Build::Normal)));
            return shared;
        }
        pool = GIVEN_BACK.wait(pool).unwrap();
    }
}

impl Deref for Shared {
    type Target = Both;

    fn deref(&self) -> &Both {
        self.0.as_ref().unwrap()
    }
}

impl DerefMut for Shared {
    fn deref_mut(&mut self) -> &mut Both {
        self.0.as_mut().unwrap()
    }
}

impl Drop for Shared {
    /// Also after a failed comparison, which leaves it as it was: each history has a process of its
    /// own.
    fn drop(&mut self) {
        let mut pool = POOL.lock().unwrap();
        match self.0.take() {
            Some(both) => pool.free.push(both),
            // It did not start. Nobody has to wait for it.
            None => pool.started -= 1,
        }
        drop(pool);
        GIVEN_BACK.notify_one();
    }
}

impl Both {
    /// `program` is `drive/programs.c`, linked.
    pub fn start(program: &Path) -> Both {
        let original = Original::start(program);
        let texts = world::shipped().programs.clone();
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
        let mut texts = template::Programs::default();
        for (owner, number, script) in scripts(lines) {
            match owner {
                Owner::Mob => texts.monsters.insert(MonsterNumber(number as i32), script),
                Owner::Object => texts.items.insert(ItemNumber(number as i32), script),
                Owner::Room => texts.rooms.insert(RoomNumber(number), script),
                Owner::Zone => texts.zones.insert(ZoneNumber(number as _), script),
            };
        }
        for request in history {
            if let Request::Bare(number) = request {
                let monster = MonsterNumber(*number as i32);
                texts.monsters.entry(monster).or_default();
                texts.old.insert(monster, Vec::new());
            }
            if let Request::Old(number, trigger, argument, commands) = request {
                let program = OldProgram {
                    trigger: Trigger::named(trigger.as_bytes()).unwrap(),
                    argument: Text::from(&argument[..]),
                    commands: Text::from(&commands[..]),
                    at: somewhere(),
                };
                let monster = MonsterNumber(*number as i32);
                let shipped = || self.texts.old.get(&monster).cloned().unwrap_or_default();
                let all = texts.old.entry(monster).or_insert_with(shipped);
                all.insert(0, program);
            }
        }
        self.shipped.with(&texts)
    }

    /// Has the server play a history, and gives `run` the same one for Rust.
    pub fn in_rust<R>(&mut self, seed: u64, history: &[Request], run: impl FnOnce(Host) -> R) -> R {
        let mut lines = self.play(seed, history);
        let end = lines.last().unwrap();
        assert_eq!(end, "over", "the server said:\n{}", self.last_said());
        // The server logs each time that it looks at an entry_prog, for whoever wrote that.
        let notes = ["entry_prog found", "entry_prog going"];
        let notes = notes.map(|note| format!("log {}", Hex(note.as_bytes())));
        lines.retain(|line| !notes.contains(line));
        let is_shipped = |request: &Request| {
            !matches!(
                request,
                Request::Program(..) | Request::Bare(_) | Request::Old(..)
            )
        };
        let changed;
        let programs = if history.iter().all(is_shipped) {
            &self.shipped
        } else {
            changed = self.programs(history, &lines);
            &changed
        };
        run(Host::new(&self.tables, programs, history, &lines))
    }

    fn last_said(&self) -> String {
        let said = self.original.said();
        let lines: Vec<&str> = said.lines().rev().take(20).collect();
        lines.into_iter().rev().collect::<Vec<_>>().join("\n")
    }

    /// Fails unless Rust does exactly what the server does, and that is something: where no program
    /// runs, all are alike.
    pub fn same(&mut self, seed: u64, history: &[Request]) -> Reached {
        let reached = self.same_or_nothing(seed, history);
        assert!(
            reached.did_something(),
            "no program did anything: {history:?}"
        );
        reached
    }

    /// The same for one of many histories, in some of which nothing may happen. Whoever asks has to
    /// see that it is only some.
    #[must_use = "it may be that nothing was compared"]
    pub fn same_or_nothing(&mut self, seed: u64, history: &[Request]) -> Reached {
        self.in_rust(seed, history, |host| host.play())
    }
}
