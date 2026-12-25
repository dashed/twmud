//! One test program, so that tests waiting for a server and tests that compute run side by
//! side.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt::Debug;
use std::path::Path;
use std::process::Command;

use conformance::server::World;
use conformance::walks::{Walks, stands_for};
use conformance::{repo, scratch};
use ephyra::{Config, Gen, GenExt};
use serde_json::Value;

mod abilities;
mod assurance;
mod auction;
mod blows;
mod boards;
mod bodies;
mod calendar;
mod casting;
mod chance;
mod character;
mod clans;
mod combat;
mod commands;
mod compare;
mod doors;
mod drinking;
mod duels;
mod effects;
mod elsewhere;
mod ends;
mod evidence;
mod experience;
mod feats;
mod feelings;
mod fights;
mod find;
mod following;
mod game;
mod gmcp;
mod gods;
mod goes_round;
mod gold;
mod gone;
mod guilds;
mod handing;
mod hunting;
mod inns;
#[cfg(target_os = "linux")]
mod install;
mod inventory;
mod items;
mod keeping;
mod kept_out;
mod letters;
mod life;
mod login;
mod magic;
mod mail;
mod movement;
mod passwords;
mod patch;
mod places;
mod play;
mod players;
mod port;
mod position;
mod procedures;
mod program_list;
mod programs;
mod pulse;
mod random;
mod recovery;
mod replay;
mod roundtrip;
mod runtime;
mod save_faults;
mod save_trace;
mod saved;
mod saves;
mod scratch;
mod seldom;
mod session;
mod shapes;
mod shops;
mod signals;
mod skills;
mod speech;
mod spells;
mod stories;
mod supervisor;
mod sweep;
mod telling;
mod telnet;
mod timeline;
mod turns;
mod walk;
mod way_out;
mod world;
mod zones;

/// What came of each `test` block of `spec`, by name. `change` adds what its drivers need.
pub fn spock_test(spec: &str, change: impl FnOnce(&mut Command)) -> Vec<(String, String)> {
    spock_walks(spec, change).0
}

/// The same, and how often each step came up.
pub fn spock_walks(
    spec: &str,
    change: impl FnOnce(&mut Command),
) -> (Vec<(String, String)>, Walks) {
    let mut wanted = Command::new("spock");
    wanted.args(["test", spec, "--json"]);
    change(&mut wanted);
    let folder = scratch("walks");
    let relay = Path::new(env!("CARGO_BIN_EXE_walks"));
    let mut spock = Command::new(wanted.get_program());
    spock.current_dir(repo());
    for arg in wanted.get_args() {
        // The only arguments of this kind: `--entry-bin NAME=PROGRAM`.
        match arg.to_str().and_then(|arg| arg.split_once('=')) {
            Some((name, driver)) => {
                let link = stands_for(Path::new(driver), relay, &folder, name);
                spock.arg(format!("{name}={}", link.display()));
            }
            None => {
                spock.arg(arg);
            }
        }
    }
    for (name, value) in wanted.get_envs() {
        match value {
            Some(value) => spock.env(name, value),
            None => spock.env_remove(name),
        };
    }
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
    // With `coverage = strict` spock itself fails if there are any.
    for test in report.iter().filter(|test| test["actual"] == "ok") {
        for action in test["missing_actions"].as_array().into_iter().flatten() {
            println!("{}: no walk took {action}", field(test, "name"));
        }
    }
    let walks = Walks::read(&folder);
    std::fs::remove_dir_all(&folder).unwrap();
    // Shown when the test fails, with what the drivers had to say.
    println!(
        "{text}\n{}\n{walks}",
        String::from_utf8_lossy(&output.stderr)
    );
    (results.collect(), walks)
}

/// The first line of a recording that the TLA+ model `spec/MODEL.tla` does not allow, with its
/// Recording.cfg. `more` are the arguments that say what a recording may leave out.
pub fn not_in_the_model(model: &str, more: &[&str], trace: &[Value]) -> Option<usize> {
    let model = repo().join("spec").join(model);
    let name = model.file_name().unwrap().to_str().unwrap();
    let world = World::new(&name.to_lowercase());
    let file = world.root.join("run.jsonl");
    let lines: Vec<String> = trace.iter().map(Value::to_string).collect();
    std::fs::write(&file, lines.join("\n") + "\n").unwrap();
    let output = Command::new("everystate")
        .arg("conform")
        .args(more)
        .arg("-trace")
        .arg(&file)
        .arg("-config")
        .arg(model.with_file_name("Recording.cfg"))
        .arg(model.with_extension("tla"))
        .current_dir(&world.root)
        .output()
        .expect("run everystate: this test needs it on the PATH");
    world.delete();
    let report = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
    let line = report.split_once(&format!("does not conform to {name}: line "));
    let line = line.map(|(_, rest)| rest.split_once(' ').unwrap().0.parse().unwrap());
    let status = output.status.code();
    assert!([Some(0), Some(20)].contains(&status), "{report}");
    assert_eq!(status == Some(20), line.is_some(), "{report}");
    line
}

thread_local! {
    /// The outcomes that the case which runs now has had so far.
    static OUTCOMES: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// Notes, if `condition` holds, that this case has `outcome`: for [`reaches`]. However often that is
/// said, it is one case.
pub fn cover(condition: bool, outcome: impl Into<String>) {
    if condition {
        OUTCOMES.with_borrow_mut(|outcomes| outcomes.insert(outcome.into()));
    }
}

/// A property that has to hold for `cases` generated inputs or more, and that is about these
/// outcomes, which it notes with [`cover`]. The inputs must give each once in a hundred cases or
/// more: for one that never comes up, nothing was checked. Ephyra itself only warns of that. How few
/// may do so by chance is for [`chance::fewest`] to say. In a few hundred cases chance alone leaves
/// out an outcome now and then, so there are as many cases again, until [`chance::ENOUGH`] have run.
pub fn reaches<G: Gen<Value: Clone + Debug> + 'static>(
    outcomes: &[&str],
    cases: u64,
    inputs: G,
    mut property: impl FnMut(G::Value),
) {
    // EPHYRA_TESTS asks for another number, and to be told how often each outcome came up.
    let asked = std::env::var("EPHYRA_TESTS").ok();
    let asked = asked.map(|n| n.parse().expect("EPHYRA_TESTS is a number"));
    let cases = asked.unwrap_or(cases);
    let inputs = inputs.boxed();
    let mut came_up = vec![0; outcomes.len()];
    let mut all = 0;
    loop {
        let report = ephyra::check(&Config::default().tests(cases), inputs.clone(), |input| {
            OUTCOMES.take();
            property(input);
            let seen = OUTCOMES.take();
            for outcome in &seen {
                assert!(
                    outcomes.contains(&outcome.as_str()),
                    "{outcome}: not in the list"
                );
            }
            for outcome in outcomes {
                // Ephyra's share is one of its calls, so there is one for each case.
                #[allow(clippy::disallowed_methods)]
                ephyra::cover(seen.contains(*outcome), *outcome);
            }
        });
        report.assert_passed();
        if asked.is_some() {
            println!("{report}");
        }
        // EPHYRA_REPLAY repeats one case, which has one outcome.
        if report.replay.is_some() {
            return;
        }
        all += cases;
        for (times, outcome) in came_up.iter_mut().zip(outcomes) {
            let share = report.covers.get(*outcome).copied().unwrap_or(0.0);
            // For who measures it, with `--nocapture`.
            eprintln!("{outcome}: {share}");
            *times += (share * cases as f64).round() as u64;
        }
        let mut each = came_up.iter().zip(outcomes);
        let Some((times, outcome)) = each.find(|(times, _)| **times < chance::fewest(all)) else {
            return;
        };
        assert!(
            all < chance::ENOUGH,
            "{outcome}: {times} of {all} cases\n{report}"
        );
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
