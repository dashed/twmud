//! Lets `spock test` drive the game's clock: the driver for the tests in spec/calendar.spock.
//!
//! With `--cpp` the pulses go by in the server's own main loop, in the program that `PULSE` names
//! (`drive/pulse.c`), and when that asks for an hour, it passes in the server's weather.c, in the
//! one that `CALENDAR` names (`drive/calendar.c`). That one also says how far in the hour a server
//! starts. With `--rust` it is `game::pulse` and `game::calendar`. `--midnight-is-0` is the Rust
//! clock in a game that gives the programs of monsters the hour of the day and not the stroke,
//! which spock must notice.

use std::io::{BufRead, Write};

use conformance::calendar::rust::{Mistake, Rust};
use conformance::calendar::{Clock, Cpp, EPOCH, Note, State, hour_of};
use conformance::pulse::{self, Asked, Heart};
use serde_json::{Value, json};

/// How many pulses a second has.
const SECOND: i64 = 4;

struct Driver {
    calendar: Box<dyn Clock>,
    heart: Box<dyn Heart>,
    /// `clock`, `done`, `into` and `called` of the model.
    clock: i64,
    done: i64,
    into: i64,
    called: Option<i64>,
    /// What the calendar showed last.
    shown: State,
}

impl Driver {
    fn new(mode: &str) -> Driver {
        let ours = |mistake| -> (Box<dyn Clock>, Box<dyn Heart>) {
            let heart = pulse::rust::Rust::new(pulse::rust::Mistake::None);
            (Box::new(Rust::new(mistake)), Box::new(heart))
        };
        let (mut calendar, heart) = match mode {
            "--cpp" => {
                let program = |name| std::env::var_os(name).unwrap_or_else(|| panic!("no {name}"));
                let calendar: Box<dyn Clock> = Box::new(Cpp::new(program("CALENDAR").as_ref()));
                let heart: Box<dyn Heart> = Box::new(pulse::Cpp::new(program("PULSE").as_ref()));
                (calendar, heart)
            }
            "--rust" => ours(Mistake::None),
            "--midnight-is-0" => ours(Mistake::MidnightIsHour0),
            _ => panic!("no such clock: {mode}"),
        };
        Driver {
            shown: calendar.start(EPOCH, 1),
            calendar,
            heart,
            clock: 0,
            done: 0,
            into: 0,
            called: None,
        }
    }

    /// A server starts, and reads the clock in seconds.
    fn starts(&mut self, clock: i64) {
        let second = clock / SECOND;
        self.shown = self.calendar.start(EPOCH + second, 1);
        (self.clock, self.done) = (clock, second * SECOND);
        self.into = self.shown.pulse_at_a_start;
        self.called = None;
        self.heart.start(self.into, EPOCH + second, true);
    }

    fn runs(&mut self, pulses: i64) {
        for _ in 0..pulses {
            self.done += 1;
            self.clock = self.clock.max(self.done);
            let mut next = self.heart.beat(EPOCH + self.clock / SECOND);
            while let Some(asked) = next {
                let Asked::Part(part) = asked else {
                    panic!("nobody has asked for a timer: {asked:?}");
                };
                match part.split_once(' ') {
                    Some(("Hour", _)) => {
                        let answer = self.calendar.hour(&[]);
                        self.called = called(&answer.notes);
                        self.shown = answer.state;
                    }
                    Some(("MonstersRecover", pulse)) => self.into = pulse.parse().unwrap(),
                    _ => {}
                }
                next = self.heart.go();
            }
        }
    }

    fn state(&self) -> Value {
        const SUNS: [&str; 4] = ["Dark", "Rise", "Light", "Set"];
        let [hour, day, month, year] = self.shown.date;
        let [moon, sun] = self.shown.sky;
        json!({
            "clock": self.clock,
            "done": self.done,
            "passed": hour_of(self.shown.unix),
            "into": self.into,
            "hour": hour,
            "day": day,
            "month": month,
            "year": year,
            "moon": moon,
            "sun": SUNS[sun as usize],
            "called": self.called,
        })
    }
}

/// The hour that every program was given, if any ran.
fn called(notes: &[Note]) -> Option<i64> {
    let mut given = notes.iter().filter_map(Note::program).map(|(_, hour)| hour);
    let first = given.next();
    assert!(given.all(|hour| Some(hour) == first), "{notes:#?}");
    first
}

fn main() {
    let mode = std::env::args()
        .nth(1)
        .expect("--cpp, --rust or --midnight-is-0");
    let mut driver = Driver::new(&mode);
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let pulses = request["args"][0].as_i64();
        match (request["op"].as_str(), request["action"].as_str(), pulses) {
            (Some("reset"), _, _) => driver.starts(0),
            (Some("step"), Some("State::run"), Some(pulses)) => driver.runs(pulses),
            (Some("step"), Some("State::hold_up"), Some(pulses)) => driver.clock += pulses,
            (Some("step"), Some("State::restart"), Some(down)) => {
                driver.starts(driver.clock + down)
            }
            (Some("quit"), _, _) => break,
            _ => panic!("no such request: {request}"),
        }
        println!("{}", json!({"outcome": "took", "state": driver.state()}));
        std::io::stdout().flush().unwrap();
    }
}
