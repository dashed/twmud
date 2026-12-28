//! Lets `spock test` drive the game's timers: the driver for the tests in
//! spec/timers_driven.slow.
//!
//! With `--cpp` they are the server's own, in the program that `PULSE` names (`drive/pulse.c`), and
//! with `--rust` those of `game::pulse`. `--ties-swapped` and `--cancelled-fires` are Rust games with
//! a mistake, which spock must notice.
//!
//! What waits, in which order, what goes off and when a pulse is over is read from the loop. What
//! was asked for is what the driver itself did.

#[path = "timers-driver/magic.rs"]
mod magic;
#[path = "timers-driver/rooms.rs"]
mod rooms;

use std::collections::BTreeSet;
use std::io::{BufRead, Write};

use conformance::pulse::rust::{Mistake, Rust};
use conformance::pulse::{Asked, Cpp, Heart};
use serde_json::{Value, json};

/// The time at which the clock of the model shows 0.
const START: i64 = 1_749_999_990;
const TIMERS: usize = 8;

/// The part of a pulse that comes just before the timers.
const BEFORE: &str = "MonstersRecover ";

struct Driver {
    heart: Box<dyn Heart>,
    tick: i64,
    now: i64,
    begun: bool,
    busy: bool,
    /// How many were asked for, and for each when it is due and which one it was.
    asked: u32,
    due: [i64; TIMERS],
    order: [u32; TIMERS],
    by_clock: BTreeSet<usize>,
    unwanted: BTreeSet<usize>,
    told: Option<usize>,
}

/// `t3` in the model is the timer 2 here.
fn place(timer: &Value) -> usize {
    timer.as_str().unwrap()[1..].parse::<usize>().unwrap() - 1
}

fn name(place: usize) -> String {
    format!("t{}", place + 1)
}

fn names<'a>(places: impl IntoIterator<Item = &'a usize>) -> Vec<String> {
    places.into_iter().map(|&place| name(place)).collect()
}

fn map<T: Copy + Into<Value>>(values: &[T]) -> Value {
    let pairs = values
        .iter()
        .enumerate()
        .map(|(place, &value)| (name(place), value.into()));
    Value::Object(pairs.collect())
}

impl Driver {
    fn new(mut heart: Box<dyn Heart>) -> Driver {
        heart.start(0, START, true);
        Driver {
            heart,
            tick: 0,
            now: 0,
            begun: false,
            busy: false,
            asked: 0,
            due: [0; TIMERS],
            order: [0; TIMERS],
            by_clock: BTreeSet::new(),
            unwanted: BTreeSet::new(),
            told: None,
        }
    }

    fn waits(&mut self) -> BTreeSet<usize> {
        let kept = self.heart.kept();
        kept.into_iter().map(|timer| timer as usize).collect()
    }

    fn asks(&mut self, timer: usize) {
        self.asked += 1;
        self.order[timer] = self.asked;
    }

    /// Do this step of the model, or refuse it.
    fn step(&mut self, action: &str, args: &[Value]) -> bool {
        let number = |place: usize| args[place].as_i64().unwrap();
        match action {
            "ask_pulses" | "ask_seconds" => {
                let timer = place(&args[0]);
                if self.order[timer] != 0 {
                    return false;
                }
                self.asks(timer);
                if action == "ask_pulses" {
                    let pulse = self.tick % 300;
                    self.heart.queue(timer as u32, pulse + number(1));
                    // The loop says only in which order they wait. The pulse is one of the hour.
                    self.due[timer] = self.tick + if number(1) == 0 { 299 } else { number(1) };
                } else {
                    self.by_clock.insert(timer);
                    self.due[timer] = self.now + number(1);
                    self.heart.clock(timer as u32, START + self.due[timer]);
                }
            }
            "cancel" | "leaves" => {
                let timer = place(&args[0]);
                if !self.waits().contains(&timer) {
                    return false;
                }
                if action == "cancel" {
                    self.heart.cancel(timer as u32);
                } else if !self.unwanted.insert(timer) {
                    return false;
                } else {
                    self.heart.leaves(timer as u32);
                }
            }
            "begin" => {
                if self.begun || self.busy {
                    return false;
                }
                self.now = number(0);
                self.told = None;
                self.begun = true;
                let first = self.heart.beat(START + self.now);
                assert!(matches!(&first, Some(Asked::Part(_))), "{first:?} first");
            }
            "count" => {
                if !self.begun {
                    return false;
                }
                self.tick += 1;
                self.told = None;
                self.begun = false;
                self.busy = true;
                loop {
                    let part = self.heart.go();
                    match &part {
                        Some(Asked::Part(part)) if part.starts_with(BEFORE) => break,
                        Some(Asked::Part(_)) => {}
                        _ => panic!("{part:?} before {BEFORE}"),
                    }
                }
            }
            "go" => {
                if !self.busy {
                    return false;
                }
                self.told = None;
                match self.heart.go() {
                    Some(Asked::Fired(fired)) => self.told = Some(fired.timer as usize),
                    mut part => {
                        while part.is_some() {
                            assert!(!matches!(part, Some(Asked::Fired(_))), "{part:?} too late");
                            part = self.heart.go();
                        }
                        self.busy = false;
                    }
                }
            }
            _ => panic!("no such step: {action}"),
        }
        true
    }

    fn state(&mut self) -> Value {
        json!({
            "tick": self.tick,
            "now": self.now,
            "begun": self.begun,
            "busy": self.busy,
            "waits": names(&self.waits()),
            "by_clock": names(&self.by_clock),
            "due": map(&self.due),
            "order": map(&self.order),
            "asked": self.asked,
            "unwanted": names(&self.unwanted),
            "told": self.told.map(name),
        })
    }
}

fn main() {
    let mode = std::env::args().nth(1).expect("which timers");
    if let Some(which) = mode.strip_prefix("--rooms-") {
        return rooms::serve(which);
    }
    if let Some(which) = mode.strip_prefix("--magic-") {
        return magic::serve(which);
    }
    let heart = || -> Box<dyn Heart> {
        match mode.as_str() {
            "--cpp" => {
                let program = std::env::var_os("PULSE").expect("PULSE is not set");
                Box::new(Cpp::new(program.as_ref()))
            }
            "--rust" => Box::new(Rust::new(Mistake::None)),
            "--ties-swapped" => Box::new(Rust::new(Mistake::TiesSwapped)),
            "--cancelled-fires" => Box::new(Rust::new(Mistake::CancelledFires)),
            _ => panic!("no such timers: {mode}"),
        }
    };
    let mut driver = Driver::new(heart());
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => driver = Driver::new(heart()),
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let action = action.rsplit("::").next().unwrap();
                if !driver.step(action, request["args"].as_array().unwrap()) {
                    outcome = "refused";
                }
            }
            _ => break,
        }
        println!("{}", json!({"outcome": outcome, "state": driver.state()}));
        std::io::stdout().flush().unwrap();
    }
}
