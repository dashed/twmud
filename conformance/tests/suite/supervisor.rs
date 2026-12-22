//! `spock test` drives the real `tw serve` through steps it picks from spec/supervisor.spock,
//! and compares what `tw` does with the model after each one. See the driver,
//! src/bin/supervisor-driver.rs.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use crate::side_by_side;
use conformance::repo;
use serde_json::Value;

const SEEDS: usize = 20;
const AT_ONCE: usize = 5;

/// The `tw` command of this checkout, built by cargo as a player's would be.
pub fn tw() -> PathBuf {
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

/// Drive `tw` with `seeds` seeds from `first` on, and return spock's report. Without `lock`,
/// it is a `tw` whose lock does nothing.
fn drive(lock: bool, first: usize, seeds: usize) -> Value {
    static PROGRAMS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    let (tw, clock) = PROGRAMS.get_or_init(|| (tw(), conformance::interposer("clock")));
    let driver = env!("CARGO_BIN_EXE_supervisor-driver");
    let mut spock = Command::new("spock");
    if !lock {
        spock.env("BUG_NO_LOCK", "1");
    }
    let test = "supervisor_drive";
    let output = spock
        .args(["test", "spec/supervisor.spock", "--test", test, "--json"])
        .args([
            "--seed-start",
            &first.to_string(),
            "--seeds",
            &seeds.to_string(),
        ])
        .args(["--entry-bin", &format!("supervisor-driver={driver}")])
        .current_dir(repo())
        .env("TW_BIN", tw)
        .env("CLOCK", clock)
        .env("STAND_IN", env!("CARGO_BIN_EXE_stand-in-server"))
        .output()
        .expect("run spock, version 0.18: these tests need it on the PATH");
    let text = String::from_utf8_lossy(&output.stdout);
    let report: Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{e}\n{text}\n{}", String::from_utf8_lossy(&output.stderr)));
    assert_eq!(report[0]["name"], test, "{text}");
    report[0].clone()
}

#[test]
fn tw_serve_does_what_the_spec_says() {
    let each = SEEDS / AT_ONCE;
    let jobs: Vec<Box<dyn FnOnce() -> Value + Send>> = (0..AT_ONCE)
        .map(|i| Box::new(move || drive(true, i * each, each)) as Box<_>)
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
}

/// The check can fail: without the lock, a second `tw` starts where the first is running, and
/// that is the step at which spock stops.
#[test]
fn a_tw_without_a_lock_is_noticed() {
    let report = drive(false, 0, 10);
    assert_eq!(report["actual"], "diverges", "{report:#}");
    let detail = report["detail"].as_str().unwrap();
    assert!(
        detail.contains("State::run_tw(")
            && detail.contains("the line says Watching, the spec gives Done(InUse)"),
        "it differs for another reason:\n{detail}"
    );
}
