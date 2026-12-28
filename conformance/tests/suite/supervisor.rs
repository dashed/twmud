//! `spock test` drives the real `tw serve` through steps it picks from spec/supervisor.spock,
//! and compares what `tw` does with the model after each one. See the driver,
//! src/bin/supervisor-driver.rs.
//!
//! In the same runs `tw` logs its own steps, and spock checks that log against the whole model,
//! in which a server also does things by itself.

#[path = "../../../runner/tests/support/program.rs"]
mod program;

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::{side_by_side, spock_test};
use conformance::spock::{self, agrees, differs};
use conformance::{repo, scratch};
use serde_json::{Value, json};
use spock_trace::{CoverageSuite, Matched, Spec, Trace};

const SEEDS: usize = 20;
const AT_ONCE: usize = 5;

/// The `tw` command of this checkout, built by cargo as a player's would be. Built once:
/// each `cargo build` puts a new file in its place, even when nothing changed, and a test that
/// starts `tw` at that moment finds none.
pub fn tw() -> PathBuf {
    static TW: OnceLock<PathBuf> = OnceLock::new();
    TW.get_or_init(|| program::build("tw")).clone()
}

/// Build the ordinary server, with no test clock or replacement host.
pub(super) fn game_binary() -> PathBuf {
    static SERVER: OnceLock<PathBuf> = OnceLock::new();
    SERVER.get_or_init(|| program::build("server")).clone()
}

/// What the driver needs in its environment.
fn environment(recordings: &Path) -> [(&'static str, PathBuf); 4] {
    static PROGRAMS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    let programs = || (tw(), conformance::interposer("clock"));
    let (tw, clock) = PROGRAMS.get_or_init(programs).clone();
    [
        ("TW_BIN", tw),
        ("CLOCK", clock),
        ("STAND_IN", env!("CARGO_BIN_EXE_stand-in-server").into()),
        ("RECORDINGS", recordings.to_owned()),
    ]
}

const DRIVER: &str = env!("CARGO_BIN_EXE_supervisor-driver");

/// The tests of the spec, with a real `tw` that leaves its recordings there.
fn drive(recordings: &Path) -> spock::Test {
    let test = spock_test("spec/supervisor.spock").driver("supervisor-driver", DRIVER);
    let environment = environment(recordings).into_iter();
    environment.fold(test, |test, (name, value)| test.env(name, value))
}

#[test]
fn tw_serve_does_what_the_spec_says() {
    let folder = scratch("recordings");
    let recordings = folder.as_path();
    drive(recordings)
        .only("supervisor_drive", SEEDS, AT_ONCE)
        .gives(&[agrees("supervisor_drive")]);

    // Two more, of what spock cannot ask for. A pause is a second long, of which a faster
    // clock could leave too little.
    act(
        &["run_tw", "let_ready", "stop_in_pause"].map(|a| (a, "A")),
        "1",
        recordings,
    );
    // The stand-in reports one failure by returning 1. Its replacement
    // must find the interrupted save before it says it is booting.
    let hang = [
        "run_tw",
        "let_ready",
        "interrupt_save",
        "let_ready",
        "hang_server",
        "stop_twice",
    ];
    act(&hang.map(|a| (a, "A")), "10", recordings);
    let recorded = read(recordings);
    assert_eq!(recorded.len(), SEEDS + 2);
    let check = |events: &Vec<Value>| {
        let trace = trace(events);
        let matched = spec().check(&trace);
        matched.unwrap_or_else(|e| panic!("{e}\n{}", trace.text()))
    };
    let jobs: Vec<Box<dyn FnOnce() -> Vec<Matched> + Send + '_>> = recorded
        .chunks(recorded.len().div_ceil(AT_ONCE))
        .map(|some| Box::new(move || some.iter().map(check).collect()) as Box<_>)
        .collect();
    let mut suite = CoverageSuite::new();
    for matched in side_by_side(jobs).into_iter().flatten() {
        suite.record(&matched);
    }
    // Crashes are forgotten after ten minutes, which is too long to wait. A server that sticks
    // is hidden, and spock can explain what `tw` does about it without that.
    let mut missing = suite.missing_actions();
    missing.sort();
    assert_eq!(missing, ["State::crashes_age", "State::server_sticks"]);

    // Two that say something else than what happened: a stop signal that `tw` ignores, and a
    // server that starts although the last one still runs.
    let find = |event: &str| {
        let has = |events: &&Vec<Value>| events.iter().any(|e| e["event"] == event);
        let mut events = recorded.iter().find(has).unwrap().clone();
        events.truncate(events.iter().position(|e| e["event"] == event).unwrap() + 1);
        events
    };
    let mut ignored = find("tw_stops_in_pause");
    ignored.last_mut().unwrap()["event"] = json!("deadline");
    rejected_at(&ignored, "deadline");
    let mut two = find("server_ready");
    two.last_mut().unwrap()["event"] = json!("server_starts");
    rejected_at(&two, "server_starts");
    fs::remove_dir_all(folder).unwrap();
}

/// `tw` can be killed at any moment. Even when that is just before its server's first
/// instruction, `tw`'s log has that server, and the lock file names it to the next `tw`, which
/// tells the person how to stop it.
#[test]
fn a_server_is_on_record_before_it_runs() {
    let recordings = scratch("recordings");
    let steps = [
        ("run_tw_killed", "A"),
        ("run_tw", "B"),
        ("stop_orphan", "A"),
    ];
    let state = act(&steps, "10", &recordings);
    assert_eq!(state["runs[A].phase"], "TwKilled");
    assert_eq!(state["runs[A].server"], json!({"Ended": "Saved"}));
    let recorded = read(&recordings);
    let [events] = &recorded[..] else {
        panic!("not one recording: {recorded:?}")
    };
    let find = |name: &str| {
        let found = events.iter().find(|e| e["event"] == name);
        found.unwrap_or_else(|| panic!("no {name} in {events:#?}"))
    };
    let by = find("tw_refused")["by"].as_str().unwrap();
    let server = &find("server_starts")["server"];
    assert!(by.contains(&format!("`kill {server}` stops it")), "{by}");
    let trace = trace(events);
    let matched = spec().check(&trace);
    matched.unwrap_or_else(|e| panic!("{e}\n{}", trace.text()));
    fs::remove_dir_all(recordings).unwrap();
}

/// Take these steps with the driver and return the final state it saw.
fn act(actions: &[(&str, &str)], clock_speed: &str, recordings: &Path) -> Value {
    let mut driver = Command::new(DRIVER)
        .current_dir(repo())
        .envs(environment(recordings))
        .env("CLOCK_SPEED", clock_speed)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = driver.stdin.take().unwrap();
    for (action, run) in actions {
        let request = json!({"op": "step", "action": action, "args": [run]});
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let output = driver.wait_with_output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{text}");
    let mut replies = text.lines();
    let mut last = Value::Null;
    for _ in actions {
        last = serde_json::from_str(replies.next().expect("a reply to every step")).unwrap();
        assert_eq!(last["outcome"], "took", "{last}");
    }
    assert_eq!(replies.next(), None);
    last["state"].take()
}

/// Spock must reject the recording, and at the last step, which has this name.
fn rejected_at(events: &[Value], action: &str) {
    let trace = trace(events);
    let rejected = spec().assert_diverges(&trace);
    let text = trace.text().to_string();
    assert_eq!(
        rejected.line,
        Some(text.lines().count() as u32),
        "{rejected}"
    );
    let last: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    assert_eq!(last["action"], action);
}

fn spec() -> Spec<'static> {
    const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/supervisor.spock");
    Spec::new(SPEC, Some("trace_design"))
}

/// The recordings in a folder, each a list of events.
fn read(folder: &Path) -> Vec<Vec<Value>> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| recorded(&entry.unwrap().path()))
        .collect()
}

fn recorded(path: &Path) -> Vec<Value> {
    let text = fs::read_to_string(path).unwrap();
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn checked(path: &Path, launcher: u32, order: &[&str]) -> Vec<Value> {
    let events = recorded(path);
    let observed = trace(&events);
    spec()
        .check(&observed)
        .unwrap_or_else(|e| panic!("{e}\n{}", observed.text()));
    assert_eq!(events.len(), order.len());
    for (event, &name) in events.iter().zip(order) {
        assert_eq!(event["event"], name);
        assert_eq!(event["tw"], launcher, "{name}");
        assert_eq!(event["lock"], name != "tw_exits", "{name}");
    }
    events
}

/// A reboot starts exactly one new child in the same supervisor. A final
/// shutdown does not. The trace model can hide the commands the children
/// received, so also check the observed statuses and the launcher's decision.
pub(super) fn rebooted(path: &Path, launcher: u32, first: i32, second: i32) {
    let order = [
        "tw_starts",
        "server_starts",
        "server_ready",
        "tw_reaps",
        "tw_restarts",
        "server_starts",
        "server_ready",
        "tw_reaps",
        "tw_exits",
    ];
    let events = checked(path, launcher, &order);
    for (child, start, exit, run) in [(first, 1, 52, 1), (second, 5, 0, 2)] {
        for event in &events[start..start + 3] {
            assert_eq!(event["server"], child);
        }
        let end = &events[start + 2];
        assert_eq!(events[start]["run"], run);
        assert_eq!(end["run"], run);
        assert_eq!(end["exit"], exit);
        assert!(end.get("signal").is_none());
    }
    assert_eq!(events[4]["crash"], false);
}

/// Apply the same model to the ordinary game. Bind the trace to the
/// two process ids already checked against the selected executable.
pub(super) fn played(path: &Path, launcher: u32, owner: i32) {
    let ordered = [
        "tw_starts",
        "server_starts",
        "server_ready",
        "tw_sends_term",
        "tw_reaps",
        "tw_exits",
    ];
    let events = checked(path, launcher, &ordered);
    for (event, name) in events.iter().zip(ordered) {
        if !matches!(name, "tw_starts" | "tw_exits") {
            assert_eq!(event["server"], owner, "{name}");
        }
        if matches!(name, "server_starts" | "tw_reaps") {
            assert_eq!(event["run"], 1, "{name}");
        }
        if name == "tw_reaps" {
            assert_eq!(event["exit"], 0);
            assert!(event.get("signal").is_none());
        }
    }
}

/// Give each event the name of the spec's step, and each `tw` the name of a run. How a server
/// ended is told by its exit status, except for 0 before it was ready: that is a server that
/// refuses to start, or one that was asked to stop.
fn trace(events: &[Value]) -> Trace {
    let trace = Trace::new();
    trace.init(json!({}));
    let mut runs = Vec::new();
    let mut ready = BTreeSet::new();
    for event in events {
        let tw = event["tw"].as_u64().unwrap();
        if !runs.contains(&tw) {
            runs.push(tw);
        }
        let run = ["A", "B"][runs.iter().position(|t| *t == tw).unwrap()];
        let action = event["event"].as_str().unwrap();
        let mut state = json!({});
        match action {
            // These follow from the step before, so the spec has no steps for them.
            "tw_restarts" | "tw_gives_up" | "tw_exits" => continue,
            "server_ready" => {
                ready.insert(event["server"].as_u64());
            }
            "tw_reaps" => {
                let end = match (event["exit"].as_i64(), event["signal"].as_i64()) {
                    (Some(0), _) if ready.contains(&event["server"].as_u64()) => Some("Saved"),
                    (Some(0), _) => None,
                    (Some(52), _) => Some("Reboot"),
                    (_, Some(9)) => Some("Killed"),
                    _ => Some("Crashed"),
                };
                if let Some(end) = end {
                    state[format!("runs[{run}].server")] = json!({"Ended": end});
                }
            }
            _ => {}
        }
        trace.step(action, [run], state);
    }
    trace
}

/// The check can fail: without the lock, a second `tw` starts where the first is running, and
/// that is the step at which spock stops.
#[test]
fn a_tw_without_a_lock_is_noticed() {
    let recordings = scratch("recordings");
    drive(&recordings)
        .only("supervisor_drive_no_lock", 10, 1)
        .gives(&[differs(
            "supervisor_drive_no_lock",
            "State::run_tw",
            &["runs[A].phase", "runs[A].server"],
        )]);
    // The recording says so too: two of them have the lock.
    let mut recorded = read(&recordings);
    recorded.retain(|events| {
        let starts = |e: &&Value| e["event"] == "tw_starts";
        events.iter().filter(starts).count() == 2
    });
    let overlap = recorded.iter_mut().find(|events| {
        let of = |e: &Value| e["tw"].as_u64();
        let second = events.iter().rposition(|e| e["event"] == "tw_starts");
        let (before, after) = events.split_at(second.unwrap());
        let first = of(&before[0]);
        let ended = |e: &Value| {
            let gone = ["tw_exits", "tw_is_killed"]
                .iter()
                .any(|x| e["event"] == *x);
            gone && of(e) == first
        };
        of(&after[0]) != first && !before.iter().any(ended)
    });
    let events = overlap.expect("a second tw beside the first");
    events.truncate(
        events
            .iter()
            .rposition(|e| e["event"] == "tw_starts")
            .unwrap()
            + 1,
    );
    rejected_at(events, "tw_starts");
    fs::remove_dir_all(recordings).unwrap();
}
