//! Lets `spock test` drive the game's clock: the driver for the tests in spec/calendar.spock.
//!
//! With `--cpp` the hours pass in the server's own weather.c, in the program that `CALENDAR`
//! names (`drive/calendar.c`), and with `--rust` in `game::calendar`. `--midnight-is-0` is the
//! Rust clock in a game that gives the programs of monsters the hour of the day and not the
//! stroke, which spock must notice.

use std::io::{BufRead, Write};

use conformance::calendar::rust::{Mistake, Rust};
use conformance::calendar::{Clock, Cpp, Note, State, at_hour, hour_of};
use serde_json::{Value, json};

/// The hour that every program was given, or null if none ran.
fn called(notes: &[Note]) -> Value {
    let mut given = notes.iter().filter_map(Note::program).map(|(_, hour)| hour);
    let first = given.next();
    assert!(given.all(|hour| Some(hour) == first), "{notes:#?}");
    json!(first)
}

fn state(state: &State, notes: &[Note]) -> Value {
    const SUNS: [&str; 4] = ["Dark", "Rise", "Light", "Set"];
    let [hour, day, month, year] = state.date;
    let [moon, sun] = state.sky;
    json!({
        "passed": hour_of(state.unix),
        "hour": hour,
        "day": day,
        "month": month,
        "year": year,
        "moon": moon,
        "sun": SUNS[sun as usize],
        "called": called(notes),
    })
}

fn main() {
    let mode = std::env::args()
        .nth(1)
        .expect("--cpp, --rust or --midnight-is-0");
    let mut clock: Box<dyn Clock> = match mode.as_str() {
        "--cpp" => {
            let program = std::env::var_os("CALENDAR").expect("CALENDAR is not set");
            Box::new(Cpp::new(program.as_ref()))
        }
        "--rust" => Box::new(Rust::new(Mistake::None)),
        "--midnight-is-0" => Box::new(Rust::new(Mistake::MidnightIsHour0)),
        _ => panic!("no such clock: {mode}"),
    };
    let mut now = at_hour(0);
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let state = match (request["op"].as_str(), request["action"].as_str()) {
            (Some("reset"), _) => state(&clock.start(at_hour(0), 1), &[]),
            (Some("step"), Some("State::pass")) => {
                let answer = clock.hour(&[]);
                state(&answer.state, &answer.notes)
            }
            (Some("step"), Some("State::restart")) => {
                let down = request["args"][0].as_i64().unwrap();
                state(&clock.start(at_hour(hour_of(now) + down), 1), &[])
            }
            (Some("quit"), _) => break,
            _ => panic!("no such request: {request}"),
        };
        now = at_hour(state["passed"].as_i64().unwrap());
        println!("{}", json!({"state": state}));
        std::io::stdout().flush().unwrap();
    }
}
