//! `spock test` drives the real `tw serve` through steps it picks from spec/supervisor.spock,
//! and compares what `tw` does with the model after each one. See the driver,
//! src/bin/supervisor-driver.rs.
//!
//! In the same runs `tw` logs its own steps, and spock checks that log against the whole model,
//! in which a server also does things by itself.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::side_by_side;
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
    TW.get_or_init(build_tw).clone()
}

fn build_tw() -> PathBuf {
    let output = Command::new(env!("CARGO"))
        .args([
            "build",
            "-q",
            "-p",
            "tw",
            "--bin",
            "tw",
            "--message-format=json",
        ])
        .current_dir(repo())
        .output()
        .expect("run cargo");
    assert!(
        output.status.success(),
        "could not build tw: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| {
            serde_json::from_str::<Value>(line).unwrap()["executable"]
                .as_str()
                .map(PathBuf::from)
        })
        .next_back()
        .expect("cargo names the program")
}

/// What the driver needs in its environment.
fn environment(command: &mut Command, recordings: &Path) {
    static PROGRAMS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    let (tw, clock) = PROGRAMS.get_or_init(|| (tw(), conformance::interposer("clock")));
    command
        .current_dir(repo())
        .env("TW_BIN", tw)
        .env("CLOCK", clock)
        .env("STAND_IN", env!("CARGO_BIN_EXE_stand-in-server"))
        .env("RECORDINGS", recordings);
}

const DRIVER: &str = env!("CARGO_BIN_EXE_supervisor-driver");

/// Drive `tw` with `seeds` seeds from `first` on, and return spock's report. Without `lock`,
/// it is a `tw` whose lock does nothing.
fn drive(lock: bool, first: usize, seeds: usize, recordings: &Path) -> Value {
    let mut spock = Command::new("spock");
    if !lock {
        spock.env("BUG_NO_LOCK", "1");
    }
    environment(&mut spock, recordings);
    let test = "supervisor_drive";
    let output = spock
        .args(["test", "spec/supervisor.spock", "--test", test, "--json"])
        .args([
            "--seed-start",
            &first.to_string(),
            "--seeds",
            &seeds.to_string(),
        ])
        .args(["--entry-bin", &format!("supervisor-driver={DRIVER}")])
        .output()
        .expect("run spock, version 0.18: these tests need it on the PATH");
    let text = String::from_utf8_lossy(&output.stdout);
    // Shown when the test fails: why a driver ended early stands only here.
    println!("{}", String::from_utf8_lossy(&output.stderr));
    let report: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(report[0]["name"], test, "{text}");
    report[0].clone()
}

#[test]
fn tw_serve_does_what_the_spec_says() {
    let each = SEEDS / AT_ONCE;
    let folder = scratch("recordings");
    let recordings = folder.as_path();
    let jobs: Vec<Box<dyn FnOnce() -> Value + Send + '_>> = (0..AT_ONCE)
        .map(|i| Box::new(move || drive(true, i * each, each, recordings)) as Box<_>)
        .collect();
    let mut never: Option<BTreeSet<String>> = None;
    for report in side_by_side(jobs) {
        assert_eq!(report["actual"], "ok", "{report:#}");
        assert_eq!(report["seeds_run"], each);
        assert_eq!(
            report["actions_total"], 10,
            "the spec has new steps: {report:#}"
        );
        let missing: BTreeSet<String> =
            serde_json::from_value(report["missing_actions"].clone()).unwrap();
        never = Some(match never {
            Some(before) => &before & &missing,
            None => missing,
        });
    }
    assert_eq!(never, Some(BTreeSet::new()), "steps that no seed took");

    // Two more, of what spock cannot ask for. A pause is a second long, of which a faster
    // clock could leave too little.
    act(
        &["run_tw", "let_ready", "stop_in_pause"].map(|a| (a, "A")),
        "1",
        recordings,
    );
    let hang = ["run_tw", "let_ready", "hang_server", "stop_twice"];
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
    act(&steps, "10", &recordings);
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

/// Have the driver take these steps, each with a `tw`.
fn act(actions: &[(&str, &str)], clock_speed: &str, recordings: &Path) {
    let mut driver = Command::new(DRIVER);
    environment(&mut driver, recordings);
    let mut driver = driver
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
    assert_eq!(text.matches("\"took\"").count(), actions.len(), "{text}");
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
    let files = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
    files
        .map(|file| {
            let text = fs::read_to_string(file).unwrap();
            let events = text.lines().map(|line| serde_json::from_str(line).unwrap());
            events.collect()
        })
        .collect()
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
    let report = drive(false, 0, 10, &recordings);
    assert_eq!(report["actual"], "diverges", "{report:#}");
    let detail = report["detail"].as_str().unwrap();
    assert!(
        detail.contains("State::run_tw(")
            && detail.contains("the line says Watching, the spec gives Done(InUse)"),
        "it differs for another reason:\n{detail}"
    );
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
