//! One test program, so that tests waiting for a server and tests that compute run side by
//! side.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, Location, catch_unwind, resume_unwind};
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::Instant;

use conformance::asked::Asked;
use conformance::properties::{self, Property};
use conformance::server::World;
use conformance::{repo, spock};
use ephyra::{Config, Gen, GenExt};
use serde_json::Value;

mod abilities;
mod afar;
mod ambush;
mod assurance;
mod auction;
mod auras;
mod blows;
mod boards;
mod bodies;
mod brewing;
mod calendar;
mod carving;
mod casting;
mod chance;
mod character;
mod clans;
mod combat;
mod commands;
mod compare;
mod doorbash;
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
mod gateways;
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
mod listeners;
mod login;
mod magic;
mod mail;
mod movement;
mod passwords;
mod patch;
mod pets;
mod places;
mod play;
mod players;
mod port;
mod position;
mod probing;
mod procedures;
mod program_list;
mod programs;
mod pulse;
mod random;
mod recovery;
mod repairs;
mod replay;
mod returning;
mod riding;
mod roundtrip;
mod runtime;
mod save_faults;
mod save_trace;
mod saved;
mod saves;
mod scraps;
mod scratch;
mod seldom;
mod session;
mod shapes;
mod shifting;
mod shops;
mod signals;
mod skills;
mod speech;
mod spells;
mod stories;
mod stream;
mod suggesting;
mod supervisor;
mod sweep;
mod telling;
mod telnet;
mod timeline;
mod treasury;
mod trust;
mod turns;
mod walk;
mod way_out;
mod wearing;
mod world;
mod zones;

/// Keep the input order when two workers wait for different C++ comparisons.
fn two_at_once<T: Sync, R: Send>(all: &[T], does: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let left = Mutex::new(all.iter().enumerate());
    let works = || {
        let mut done = Vec::new();
        loop {
            // The lock is open again before it is done.
            let next = left.lock().unwrap().next();
            let Some((place, one)) = next else {
                return done;
            };
            done.push((place, does(one)));
        }
    };
    let mut done = std::thread::scope(|scope| {
        let [one, other] = [(); 2].map(|()| scope.spawn(works));
        let done =
            [one, other].map(|worker| worker.join().unwrap_or_else(|why| resume_unwind(why)));
        done.into_iter().flatten().collect::<Vec<_>>()
    });
    done.sort_by_key(|(place, _)| *place);
    done.into_iter().map(|(_, came)| came).collect()
}

/// `spock test` of this spec. Say of each of its blocks what has to come of it: see [`conformance::spock`].
pub fn spock_test(spec: &str) -> spock::Test {
    spock::Test::of(spec, Path::new(env!("CARGO_BIN_EXE_walks")))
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

/// With `GO_ON=1` a property goes on after a difference, so that one run shows more than the first. It tells each,
/// and fails after its last case, or with the last of [`Differences::MOST`].
struct Differences {
    goes_on: bool,
    told: u32,
}

impl Differences {
    const MOST: u32 = 20;

    fn new() -> Differences {
        Differences {
            goes_on: Asked::GoOn.is_set(),
            told: 0,
        }
    }

    fn case(&mut self, compare: impl FnOnce()) {
        if !self.goes_on {
            return compare();
        }
        let Err(why) = catch_unwind(AssertUnwindSafe(compare)) else {
            return;
        };
        let text = why.downcast_ref::<String>().map(String::as_str);
        let Some(text) = text.or_else(|| why.downcast_ref::<&str>().copied()) else {
            resume_unwind(why);
        };
        self.told += 1;
        eprintln!("difference {}: {text}", self.told);
        if self.told == Self::MOST {
            resume_unwind(why);
        }
    }
}

/// A property that has to hold for `cases` generated inputs or more, and that is about these
/// outcomes, which it notes with [`cover`]. The inputs must give each once in a hundred cases or
/// more: for one that never comes up, nothing was checked. Ephyra itself only warns of that. How few
/// may do so by chance is for [`properties::fewest`] to say. In a few hundred cases chance alone leaves
/// out an outcome now and then, so there are as many cases again, until [`properties::ENOUGH`] have run.
///
/// It leaves a line that says what it did, when somebody asks for that: see [`conformance::properties`].
#[track_caller]
pub fn reaches<G: Gen<Value: Clone + Debug> + 'static, R: Into<properties::Reply>>(
    outcomes: &[&str],
    cases: u64,
    inputs: G,
    mut property: impl FnMut(G::Value) -> R,
) {
    let mut did = Property::new(Location::caller(), cases, outcomes);
    let began = Instant::now();
    // EPHYRA_TESTS asks for another number, and to be told how often each outcome came up.
    let asked = Asked::EphyraTests.number();
    let cases = asked.unwrap_or(cases);
    let inputs = inputs.boxed();
    let mut came_up = vec![0; outcomes.len()];
    let mut differences = Differences::new();
    loop {
        let report = ephyra::check(&Config::default().tests(cases), inputs.clone(), |input| {
            OUTCOMES.take();
            differences.case(|| did.record(property(input)));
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
        assert_eq!(differences.told, 0, "differences, which are above");
        if asked.is_some() {
            println!("{report}");
        }
        for (times, outcome) in came_up.iter_mut().zip(outcomes) {
            let share = report.covers.get(*outcome).copied().unwrap_or(0.0);
            // For who measures it, with `--nocapture`.
            eprintln!("{outcome}: {share}");
            *times += (share * report.tests as f64).round() as u64;
            did.outcomes.insert((*outcome).to_owned(), *times);
        }
        did.ran += report.tests;
        did.seeds.push(report.seed);
        // EPHYRA_REPLAY repeats one case, which has one outcome.
        did.replay = report.replay.is_some();
        did.took = began.elapsed();
        let mut each = came_up.iter().zip(outcomes);
        let rare = each.find(|(times, _)| **times < properties::fewest(did.ran) && !did.replay);
        // Ephyra can be told to stop before its cases are over. Then it would do so again.
        let is_over = did.ran >= properties::ENOUGH || report.tests < cases;
        match rare {
            Some(_) if !is_over => {}
            None => return did.note(),
            Some((times, outcome)) => {
                did.note();
                panic!("{outcome}: {times} of {} cases\n{report}", did.ran);
            }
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
