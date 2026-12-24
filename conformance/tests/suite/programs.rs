//! The two languages in which monsters, items, rooms and zones are programmed.
//!
//! `drive/programs.c` is linked with the server's own objects, runs programs, and says each thing
//! that they ask of the rest of the game and do to it.

use std::sync::{Mutex, MutexGuard, OnceLock};

use conformance::compile::Build;
use conformance::programs::play::{Fire, Original, Owner, Request, from_hex};

/// A monster and a room without programs of their own.
const GUARD: i64 = 3009;
const ROOM: i64 = 3001;

/// The server with the sanitizers. It takes long to load, so all share one.
fn sanitized() -> MutexGuard<'static, Original> {
    static SERVER: OnceLock<Mutex<Original>> = OnceLock::new();
    let server = SERVER.get_or_init(|| Mutex::new(Original::start(Build::Sanitize)));
    // Each history has a process of its own, so a failed test leaves it as it was.
    server
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn anna() -> Request {
    Request::Player {
        name: "anna",
        room: ROOM,
        sex: 2,
        level: 10,
    }
}

fn says(who: i64, said: &str) -> Request {
    Request::Fire(Fire::Said("speech2", who, said.into()))
}

/// The guard, who is the first character, and Anna, who is the second and says "hi". The guard
/// has these programs.
fn guard(text: &str) -> Vec<Request> {
    vec![
        Request::Program(Owner::Mob, GUARD, text.into()),
        Request::Mob(GUARD, ROOM),
        anna(),
        says(2, "hi"),
    ]
}

/// What a program has in the log, without who it was, and the commands that it gave.
fn said(lines: &[String]) -> Vec<String> {
    let mut said = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split(' ').collect();
        let text = |hex: &str| String::from_utf8(from_hex(hex)).unwrap();
        match words[..] {
            ["log" | "load", hex] => {
                let line = text(hex);
                said.push(line.split(" [").next().unwrap().to_owned());
            }
            ["?", "command", _, _, hex] => said.push(format!("> {}", text(hex))),
            _ => {}
        }
    }
    said
}

/// Plays histories on the server with the sanitizers, and compares what is said in each. No
/// memory may be used wrongly meanwhile.
fn check(histories: &[(&str, Vec<Request>, &[&str])]) {
    let mut original = sanitized();
    let mut wrong = Vec::new();
    for (name, history, expected) in histories {
        let before = original.said().len();
        let lines = original.play(1, history);
        let log = original.said()[before..].to_owned();
        let report = ["AddressSanitizer", "runtime error"]
            .iter()
            .find_map(|kind| log.lines().find(|line| line.contains(kind)));
        if let Some(report) = report {
            wrong.push(format!("{name}: {report}"));
        } else if lines.last().unwrap() != "over" || said(&lines) != *expected {
            wrong.push(format!(
                "{name}: {:#?}\n{}",
                said(&lines),
                lines.last().unwrap()
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Patch 0108.
#[test]
fn a_value_is_taken_for_what_it_is() {
    let values = r#">speech_prog(any, me=$t, who=$n) {
 if("") {
  Log("an empty text is true")
 }
 %empty = ""
 if(!empty) {
  Log("an empty text is false")
 }
 if(who) {
  Log("somebody is true")
 }
 if(GetChar("nosuch") == GetChar("nosuch")) {
  Log("nobody is nobody")
 }
 if(who != me) {
  Log("two characters are not the same")
 }
 Log(Str(7 / 0))
 %y = (7 % 0)
 Log(Str(y))
 %y = (0 - 9223372036854775807) - 1
 %y /= 0 - 1
 Log(Str(y))
 Log(Str(1 << 65))
 %y -= "abc"
 Log(Str(y))
}
"#;
    check(&[(
        "values",
        guard(values),
        &[
            "an empty text is false",
            "somebody is true",
            "nobody is nobody",
            "two characters are not the same",
            "Division by 0",
            "0",
            "Division by 0",
            "0",
            "-9223372036854775808",
            "2",
            "MathAssign called with -=, and y was not numeric!",
            "-9223372036854775808",
        ],
    )]);
}
