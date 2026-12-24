//! One test program, so that tests waiting for a server and tests that compute run side by
//! side.

use std::fmt::Debug;
use std::process::Command;

use conformance::repo;
use ephyra::{Config, Gen};
use serde_json::Value;

mod auction;
mod calendar;
mod character;
mod commands;
mod compare;
mod effects;
mod evidence;
mod game;
mod gmcp;
mod inventory;
mod login;
mod passwords;
mod patch;
mod play;
mod position;
mod pulse;
mod random;
mod replay;
mod roundtrip;
mod runtime;
mod save_trace;
mod saves;
mod supervisor;
mod sweep;
mod telnet;
mod timeline;
mod walk;

/// What came of each `test` block of `spec`, by name. `change` adds what its drivers need.
pub fn spock_test(spec: &str, change: impl FnOnce(&mut Command)) -> Vec<(String, String)> {
    let mut spock = Command::new("spock");
    spock.current_dir(repo()).args(["test", spec, "--json"]);
    change(&mut spock);
    let output = spock
        .output()
        .expect("run spock, version 0.18: these tests need it on the PATH");
    let text = String::from_utf8_lossy(&output.stdout);
    let report: Vec<Value> = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{e}\n{text}\n{}", String::from_utf8_lossy(&output.stderr)));
    let field = |test: &Value, name: &str| test[name].as_str().unwrap().to_owned();
    let results = report
        .iter()
        .map(|test| (field(test, "name"), field(test, "actual")));
    println!("{text}"); // shown when the test fails
    results.collect()
}

/// A property that has to hold for `cases` generated inputs, and that is about these outcomes,
/// which it notes with [`ephyra::cover`]. Each must come up once in a hundred cases or more: for
/// one that never does, nothing was checked. Ephyra itself only warns of that.
pub fn reaches<G: Gen<Value: Clone + Debug>>(
    outcomes: &[&str],
    cases: u64,
    inputs: G,
    property: impl FnMut(G::Value),
) {
    let report = ephyra::check(&Config::default().tests(cases), inputs, property);
    report.assert_passed();
    // EPHYRA_REPLAY repeats one case, which has one outcome.
    if report.replay.is_none() {
        for outcome in outcomes {
            let share = report.covers.get(*outcome).copied().unwrap_or(0.0);
            assert!(share >= 0.01, "{outcome}: {share} of the cases\n{report}");
        }
    }
}

/// Run each job on its own thread. The number of servers is limited elsewhere.
pub fn side_by_side<'a, T: Send>(jobs: Vec<Box<dyn FnOnce() -> T + Send + 'a>>) -> Vec<T> {
    std::thread::scope(|scope| {
        let running: Vec<_> = jobs.into_iter().map(|job| scope.spawn(job)).collect();
        running
            .into_iter()
            .map(|job| job.join().expect("a run failed"))
            .collect()
    })
}
