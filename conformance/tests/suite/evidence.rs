//! The check of what ran (src/evidence.rs) notices whatever is missing, and `evidence.tsv` and the
//! specs ask for what they should.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::Command;
use std::sync::OnceLock;

use conformance::asked::{Asked, Kind};
use conformance::evidence::{
    Id, Need, On, Outcome, Ran, folder, from_inventory, judge_all, log, may_be_slow, needs,
    too_slow,
};
use conformance::{inventory, repo, scratch};

fn list() -> Vec<Need> {
    let text = fs::read_to_string(repo().join("conformance/evidence.tsv")).unwrap();
    needs(&text).unwrap()
}

/// All that `list` asks for on `system`, as it must be.
fn whole(list: &[Need], system: On) -> Ran {
    let here = list.iter().filter(|n| [On::Any, system].contains(&n.on));
    here.map(|n| (n.id.clone(), Outcome::As(n.outcome.clone())))
        .collect()
}

fn problems(list: &[Need], ran: &Ran) -> Vec<String> {
    judge_all(list, &[(On::Linux, ran.clone())], On::Linux).0
}

/// Whichever piece of evidence is not there, was ignored, or came out in another way, is named. Each
/// source is tried by itself: all of them at once take too long, as each piece is taken away once.
#[test]
fn whatever_is_missing_is_named() {
    let all = list();
    let whole = whole(&all, On::Linux);
    assert_eq!(problems(&all, &whole), Vec::<String>::new());
    let sources: BTreeSet<&String> = whole.iter().map(|(id, _)| &id.source).collect();
    for source in &sources {
        let of_it = |id: &Id| id.source == **source;
        let list: Vec<Need> = all.iter().filter(|need| of_it(&need.id)).cloned().collect();
        let whole: Ran = whole.iter().filter(|(id, _)| of_it(id)).cloned().collect();
        each_is_missed(&list, &whole);
    }
    let missing = problems(&all, &Vec::new());
    assert_eq!(missing.len(), sources.len(), "{missing:?}");
}

/// What ran of one source, less one, or with one that came out in another way.
fn each_is_missed(list: &[Need], whole: &Ran) {
    for at in 0..whole.len() {
        let name = whole[at].0.to_string();
        let one = |problems: Vec<String>, why: &str| {
            assert_eq!(problems.len(), 1, "{problems:?}");
            let named = problems[0].contains(&name) || problems[0].starts_with(&whole[at].0.source);
            assert!(named && problems[0].contains(why), "{name}: {problems:?}");
        };
        let mut less = whole.clone();
        less.remove(at);
        let why = if less.is_empty() {
            "nothing of it ran"
        } else {
            "did not run"
        };
        one(problems(list, &less), why);
        for (outcome, why) in [
            (Outcome::Ignored("a reason".into()), "was ignored: a reason"),
            (Outcome::Failed("FAILED".into()), "FAILED"),
            (Outcome::Slow, "did not end"),
            (
                Outcome::As("invariant(Other)".into()),
                "invariant(Other), and must be",
            ),
        ] {
            let mut other = whole.clone();
            other[at].1 = outcome;
            one(problems(list, &other), why);
        }
    }
}

/// More than the list asks for is welcome, unless it fails. What needs a Mac is named, and is no
/// problem on Linux.
#[test]
fn a_new_test_needs_no_entry() {
    let list = list();
    let mut ran = whole(&list, On::Linux);
    let new = Id {
        source: "suite".into(),
        name: "saves::a_new_test".into(),
    };
    ran.push((new.clone(), Outcome::As("ok".into())));
    let (none, report) = judge_all(&list, &[(On::Linux, ran.clone())], On::Linux);
    assert_eq!(none, Vec::<String>::new());
    assert!(
        report.contains("nothing asks for them:\n\n- suite: `saves::a_new_test`\n"),
        "{report}"
    );
    for need in list.iter().filter(|n| n.on == On::Macos) {
        let name = format!("`{}`", need.id.name);
        assert!(report.contains(&name), "{name}: {report}");
    }
    // Ignored in one run, as by default, and run in another.
    let mut twice = ran.clone();
    let live = ran.iter().find(|(id, _)| id.source == "suite").unwrap();
    twice.push((live.0.clone(), Outcome::Ignored("a long run".into())));
    assert_eq!(problems(&list, &twice), Vec::<String>::new());
    twice.push(live.clone());
    let wrong = problems(&list, &twice);
    let why = format!("{}: reported more than once", live.0);
    assert_eq!(wrong.len(), 1, "duplicate suite result");
    assert!(wrong[0].ends_with(&why), "{wrong:?}");
    let mut twice = ran.clone();
    twice.push((new.clone(), Outcome::As("ok".into())));
    assert_eq!(
        problems(&list, &twice),
        ["suite saves::a_new_test: reported more than once"]
    );
    let mac = list.iter().find(|n| n.on == On::Macos).unwrap();
    let mut failed = ran.clone();
    failed.push((mac.id.clone(), Outcome::Failed("FAILED".into())));
    assert_eq!(problems(&list, &failed), [format!("{}: FAILED", mac.id)]);
    ran.push((new, Outcome::Failed("FAILED".into())));
    assert_eq!(problems(&list, &ran), ["suite saves::a_new_test: FAILED"]);
}

/// Nothing on a Mac makes the proofs. There they are no more missing than the tests for a Mac are on Linux; and
/// whether the run on Linux of the same commit has shown them is known when its logs are there too.
#[test]
fn a_mac_knows_what_linux_has_shown() {
    let list = list();
    let of = |system| (system, whole(&list, system));
    let judge = |runs: &[(On, Ran)]| judge_all(&list, runs, On::Macos);
    let (none, alone) = judge(&[of(On::Macos)]);
    assert_eq!(none, Vec::<String>::new());
    assert!(alone.contains("as this is macos, and the logs of linux are not here:\n"));
    let proofs = list.iter().filter(|need| need.id.source == "kani").count();
    let line = format!("\n- kani: {proofs}\n");
    assert!(alone.contains(&line), "{alone}");

    let (none, both) = judge(&[of(On::Macos), of(On::Linux)]);
    assert_eq!(none, Vec::<String>::new());
    // These are intermediate reports. The caller still has to check generated inputs
    // and slow tests, and a rehearsal also checks the candidate files and inventory.
    for report in [&alone, &both] {
        assert!(!report.contains("Nothing that the list"), "early success");
        assert!(!report.contains("has shown all of it"), "early full claim");
    }
    let included = "of the list; includes the logs from linux of the same commit.";
    assert!(both.contains(included), "{both}");
    // A copy of a shard is a second report of every proof it contains. The same models
    // on two systems, and the same versions from several jobs, are already in order.
    let linux = whole(&list, On::Linux);
    let repeat = |source: &str| {
        let copy: Ran = linux
            .iter()
            .filter(|(id, _)| id.source == source)
            .cloned()
            .collect();
        assert!(!copy.is_empty());
        let runs = [of(On::Macos), of(On::Linux), (On::Linux, copy.clone())];
        let (wrong, _) = judge(&runs);
        (copy, wrong)
    };
    assert!(repeat("tool").1.is_empty());
    let sources = [
        "lean",
        "prove-lean.sh",
        "translate.sh",
        "kani",
        "spec/abilities.spock",
        "login",
        "page.test.mjs",
        "doc-tests of game",
    ];
    for source in sources {
        let (copy, wrong) = repeat(source);
        assert_eq!(wrong.len(), copy.len(), "duplicate {source} shard");
        for (id, _) in copy {
            let why = format!("{id}: reported more than once");
            let named = |w: &String| w.starts_with("on linux: ") && w.ends_with(&why);
            assert!(wrong.iter().any(named), "{why}");
        }
    }

    let (lean, _) = repeat("lean");
    let (wrong, _) = judge(&[of(On::Macos), of(On::Linux), (On::Macos, lean.clone())]);
    assert_eq!(wrong.len(), lean.len(), "slean proofs on macos");
    assert!(wrong.iter().all(|w| w.ends_with("runs on linux only")));

    // One of the proofs is gone from the run on Linux, and then a test on the Mac.
    let (_, mut linux) = of(On::Linux);
    let at = linux.iter().position(|(id, _)| id.source == "kani");
    let (proof, _) = linux.remove(at.unwrap());
    let (wrong, report) = judge(&[of(On::Macos), (On::Linux, linux)]);
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    assert!(wrong[0].starts_with("on linux: ") && wrong[0].ends_with("did not run"));
    assert!(wrong[0].contains(&proof.name) && report.contains(&wrong[0]));
    let (_, mut mac) = of(On::Macos);
    let (test, _) = mac.pop().unwrap();
    let (wrong, _) = judge(&[(On::Macos, mac), of(On::Linux)]);
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    assert!(wrong[0].contains(&test.name) && !wrong[0].contains("on linux"));

    // Identical cargo results from two different systems are independent.
    // On either system an ignored result never replaces a second execution.
    let head = conformance::evidence::COLUMNS;
    let text = format!("{head}\ncase\tlive\tsuite\tone\tok\tany\n");
    let list = needs(&text).unwrap();
    let pass = |host| (host, log("suite.txt", ONE).unwrap());
    let skip = ONE.replace("one ... ok", "one ... ignored").replace(
        "1 passed; 0 failed; 0 ignored",
        "0 passed; 0 failed; 1 ignored",
    );
    for here in [On::Macos, On::Linux] {
        let mut both = vec![pass(On::Linux), pass(On::Macos)];
        for repeated in [On::Linux, On::Macos] {
            both.push((repeated, log("suite.txt", &skip).unwrap()));
            assert!(judge_all(&list, &both, here).0.is_empty());
            both.push(pass(repeated));
            let (wrong, _) = judge_all(&list, &both, here);
            assert_eq!(wrong.len(), 1, "duplicate on {repeated} from {here}");
            assert!(wrong[0].ends_with("suite one: reported more than once"));
            assert_eq!(wrong[0].starts_with("on "), repeated != here);
            let _ = both.pop();
        }
    }
}

/// No log on Linux shows what needs a Mac, so that it is still there at all is read from the source.
#[test]
fn what_needs_a_mac_is_still_there() {
    let gone = |need: &Need| {
        let Id { source, name } = &need.id;
        if source == "suite" {
            return !tests_here().contains_key(name);
        }
        let (_, test) = name.rsplit_once("::").unwrap_or(("", name));
        let file = format!("runner/tests/{source}.rs");
        let text = fs::read_to_string(repo().join(file)).unwrap_or_default();
        let before = text.split_once(&format!("fn {test}(")).map(|(b, _)| b);
        let attributes = before.and_then(|b| b.rsplit_once("#[test]"));
        attributes.is_none_or(|(_, a)| a.contains("fn "))
    };
    let mut macos: Vec<Need> = list().into_iter().filter(|n| n.on == On::Macos).collect();
    macos.retain(gone);
    assert_eq!(macos, []);
}

enum Witness {
    OtherSystem,
    Linux,
    Commands,
    Paired,
}

/// Only names found while walking the suite can serve as witnesses.
/// The full module path distinguishes tests in different submodules.
fn tests_here() -> &'static BTreeMap<String, Witness> {
    static ALL: OnceLock<BTreeMap<String, Witness>> = OnceLock::new();
    ALL.get_or_init(read_tests)
}

#[cfg(target_os = "linux")]
pub(super) fn observes(name: &str, command: bool) -> bool {
    match tests_here().get(name) {
        Some(Witness::Commands | Witness::Paired) => true,
        Some(Witness::Linux) => !command,
        Some(Witness::OtherSystem) | None => false,
    }
}

#[cfg(target_os = "linux")]
pub(super) fn observes_pair(name: &str) -> bool {
    matches!(tests_here().get(name), Some(Witness::Paired))
}

#[cfg(target_os = "linux")]
pub(super) fn behavior_witnesses() -> &'static BTreeSet<String> {
    static ALL: OnceLock<BTreeSet<String>> = OnceLock::new();
    ALL.get_or_init(read_behavior_witnesses)
}

#[cfg(target_os = "linux")]
fn read_behavior_witnesses() -> BTreeSet<String> {
    let suite = repo().join("conformance/tests/suite");
    let mut found = BTreeSet::new();
    let mut folders = vec![suite.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let module = path.strip_prefix(&suite).unwrap().with_extension("");
            let module = module.to_str().unwrap().replace('/', "::");
            let text = fs::read_to_string(&path).unwrap();
            let mac = text
                .lines()
                .any(|line| line.trim() == "#![cfg(target_os = \"macos\")]");
            if mac {
                continue;
            }
            for test in text.split("\n#[test]\n").skip(1) {
                let (attributes, rest) = test.split_once("fn ").unwrap();
                let (name, _) = rest.split_once('(').unwrap();
                if attributes.contains("#[ignore") || attributes.contains("ignore") {
                    continue;
                }
                let id = format!("{module}::{name}");
                let needle = format!("\"{id}\"");
                let body: Vec<&str> = rest
                    .lines()
                    .take_while(|line| !line.starts_with('}'))
                    .filter(|line| !line.trim_start().starts_with("//"))
                    .collect();
                let calls_behavior = body.iter().any(|line| line.contains("shows_behaviors("));
                let names_self = body.iter().any(|line| line.contains(&needle));
                if calls_behavior && names_self {
                    found.insert(id);
                }
            }
        }
    }
    found
}

fn read_tests() -> BTreeMap<String, Witness> {
    let both: BTreeSet<_> = list()
        .into_iter()
        .filter(|n| n.id.source == "suite" && n.on == On::Any)
        .map(|n| n.id.name)
        .collect();
    let suite = repo().join("conformance/tests/suite");
    let mut tests = BTreeMap::new();
    let mut folders = vec![suite.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let module = path.strip_prefix(&suite).unwrap().with_extension("");
            let module = module.to_str().unwrap().replace('/', "::");
            let text = fs::read_to_string(&path).unwrap();
            let only = |system| {
                let gate = format!("#![cfg(target_os = \"{system}\")]");
                text.lines().any(|line| line.trim() == gate)
            };
            let mac = only("macos");
            let linux = only("linux");
            for test in text.split("\n#[test]\n").skip(1) {
                let (attributes, rest) = test.split_once("fn ").unwrap();
                let (name, _) = rest.split_once('(').unwrap();
                if attributes.contains("#[ignore") {
                    continue;
                }
                let id = format!("{module}::{name}");
                assert!(
                    !(mac || linux) || !both.contains(&id),
                    "{id} is required on both systems but only built on one"
                );
                // A paired story reports from its own test. Another test
                // in the same file may have run a different seed.
                let call = format!(".shows_paired_commands(\"{id}\");");
                let body = rest.lines().take_while(|line| !line.starts_with('}'));
                let paired = body
                    .filter(|line| !line.trim_start().starts_with("//"))
                    .any(|line| line.trim_end().ends_with(&call));
                let witness = if mac || attributes.contains("ignore") {
                    Witness::OtherSystem
                } else if paired {
                    Witness::Paired
                } else if text.contains(&format!("shows_commands(\"{id}\")")) {
                    Witness::Commands
                } else {
                    Witness::Linux
                };
                assert!(tests.insert(id, witness).is_none());
            }
        }
    }
    tests
}

/// A test that nothing asks for can go, or be left out, and nobody notices.
#[test]
fn every_test_is_asked_for() {
    let list = list();
    let asked: BTreeSet<String> = list
        .iter()
        .chain(&from_inventory(&list, &inventory::list()))
        .filter(|need| need.id.source == "suite")
        .map(|need| need.id.name.clone())
        .collect();
    let tests: BTreeSet<_> = tests_here().keys().cloned().collect();
    assert!(tests.contains("evidence::every_test_is_asked_for"));
    let forgotten: Vec<_> = tests.difference(&asked).collect();
    assert!(
        forgotten.is_empty(),
        "give these a line in conformance/evidence.tsv: {forgotten:#?}"
    );
}

/// The same command selects the statecharts here and when CI runs Everystate.
fn chart_inputs() -> Vec<(Id, bool)> {
    let output = Command::new(repo().join("spec/check-charts.sh"))
        .arg("--list")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines()
        .map(|line| {
            let (role, path) = line.split_once('\t').unwrap();
            let (folder, file) = path.split_once('/').unwrap();
            let id = Id {
                source: folder.to_owned(),
                name: file.to_owned(),
            };
            match role {
                // A named stall records success only after the chart runner
                // has checked the exact temporal counterexample.
                "design" | "stall" => (id, true),
                "control" => (id, false),
                _ => panic!("unknown role in {line}"),
            }
        })
        .collect()
}

/// A new model or control must run and keep its place in the evidence on both systems.
#[test]
fn every_model_is_asked_for() {
    let mut asked = BTreeMap::new();
    for need in list() {
        if need.kind == conformance::evidence::Kind::Model {
            assert_eq!(need.on, On::Any, "both systems must check {}", need.id);
            asked.insert(need.id, need.outcome);
        }
    }
    let mut all = 0;
    let mut forgotten = Vec::new();
    for (file, models) in specs() {
        let source = format!("spec/{file}");
        for name in models.into_keys() {
            all += 1;
            let id = Id {
                source: source.clone(),
                name,
            };
            if asked.remove(&id).is_none() {
                forgotten.push(id);
            }
        }
    }
    assert!(all > 390, "{all} models");
    for (id, expects_ok) in chart_inputs() {
        match asked.remove(&id) {
            Some(outcome) => assert_eq!(
                outcome == "ok",
                expects_ok,
                "wrong expected result for {id}"
            ),
            None => forgotten.push(id),
        }
    }
    assert!(asked.is_empty(), "models no longer checked: {asked:#?}");
    assert!(
        forgotten.is_empty(),
        "give these a line in conformance/evidence.tsv: {forgotten:#?}"
    );
}

/// Every test that `inventory.tsv` names must run too, without a line in `evidence.tsv`.
#[test]
fn the_evidence_of_the_inventory_must_run() {
    let rows = inventory::list();
    let tests = |rows: &[inventory::Row]| from_inventory(&[], rows).len();
    assert!(tests(&rows) > 10);
    let new = |test: &str| {
        let mut rows = rows.clone();
        rows[0].evidence.push(test.into());
        rows
    };
    assert_eq!(tests(&new("game::a_new_test")), tests(&rows) + 1);
    assert_eq!(tests(&new(inventory::SWEEP)), tests(&rows));
    // One that both name is asked for once.
    let list = list();
    let both = from_inventory(&list, &new("game::a_new_test"));
    assert!(both.iter().any(|n| n.id.name == "game::a_new_test"));
    let known: BTreeSet<_> = list.iter().map(|n| &n.id).collect();
    assert!(both.iter().all(|n| !known.contains(&n.id)));
}

/// Only synthetic identities. Each deliberate substitution must fail for its own reason.
#[test]
fn a_rehearsal_needs_the_package_that_was_played() {
    use conformance::evidence::rehearsal::{digest, review};
    use inventory::Coverage;

    let files = scratch("candidate");
    let commit = "0123456789012345678901234567890123456789";
    let archive = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    for system in ["linux", "macos"] {
        let path = files.join(system);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("tw"), format!("{system} launcher")).unwrap();
        fs::write(path.join("server"), format!("{system} game")).unwrap();
    }
    fs::write(files.join("image.tar.zst"), b"abc").unwrap();
    fs::write(files.join("rollback.tar.zst"), b"previous").unwrap();

    let fallback = files.join("linux/thievesworld");
    fs::write(&fallback, b"reference game").unwrap();
    let cpp = digest(&fallback).unwrap();
    let receipts = |system: On, phases: &[&str], suffix: &str| {
        let dir = files.join(system.to_string());
        let tw = digest(&dir.join("tw")).unwrap();
        let server = digest(&dir.join("server")).unwrap();
        let mut text = String::new();
        for phase in phases {
            let mut what = format!("{commit} tw={tw} server={server}{suffix}");
            if *phase == "rollback" {
                what += &format!(" return-tw={tw} return-server={cpp}");
            }
            text += &format!("rehearsal\t{system}/{phase}\t{what}\n");
        }
        let mut ran = log("rehearsal.tsv", &text).unwrap();
        if system == On::Linux {
            let cargo = "Running tests/suite/main.rs (target/debug/deps/suite-1234)\n\
                         running 1 test\n\
                         test synthetic::case ... ok\n\
                         test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; \
                         0 filtered out; finished in 0.01s\n";
            ran.extend(log("suite.txt", cargo).unwrap());
        }
        (system, ran)
    };
    let linux = [
        "launch",
        "replacement",
        "rollback",
        "resume",
        "future",
        "concurrent",
        "crash",
        "reboot",
        "timing",
        "campaign",
        "fresh",
    ];
    let mac = ["launch", "recording"];
    let rollback = digest(&files.join("rollback.tar.zst")).unwrap();
    let linux_files = format!(" image={archive} rollback={rollback}");
    let both = [
        receipts(On::Linux, &linux, &linux_files),
        receipts(On::Macos, &mac, ""),
    ];
    let mut pair: Vec<_> = inventory::list()
        .into_iter()
        .filter(|row| row.kind == "command" && row.facts[0] == "454")
        .collect();
    assert_eq!(pair.len(), 2);
    // Stand-ins for the two different spellings. Neither changes the real inventory.
    for row in &mut pair {
        row.coverage = Coverage::Rust;
        row.evidence = vec!["synthetic::case".into()];
    }
    let linux_tw = digest(&files.join("linux/tw")).unwrap();
    let linux_server = digest(&files.join("linux/server")).unwrap();
    let timing_json = synthetic_timing_json(&linux_tw, &linux_server);
    let check = |rows: &[inventory::Row], runs: &[(On, Ran)]| {
        let tw = digest(&files.join("linux/tw")).unwrap();
        let srv = digest(&files.join("linux/server")).unwrap();
        let t = synthetic_timing_json(&tw, &srv);
        review(&files, commit, rows, &[], runs, &[], Some(&t))
            .unwrap()
            .0
    };
    assert_eq!(check(&pair, &both), Vec::<String>::new());
    // A successful return to Rust cannot stand in for the preceding
    // launch. That launch must have used the same supervisor.
    let index = both[0]
        .1
        .iter()
        .position(|(id, _)| id.name == "linux/rollback")
        .unwrap();
    let Outcome::As(played) = &both[0].1[index].1 else {
        panic!()
    };
    let (prior, _) = played.split_once(" return-tw=").unwrap();
    for incomplete in [
        prior.to_owned(),
        format!("{prior} return-tw={archive} return-server={cpp}"),
    ] {
        let mut bad = both.clone();
        bad[0].1[index].1 = Outcome::As(incomplete);
        let wrong = check(&pair, &bad);
        assert_eq!(wrong.len(), 1, "{wrong:?}");
        assert!(wrong[0].contains("linux/rollback"), "{wrong:?}");
    }
    let mut twice = both.clone();
    twice[0].1.push(both[0].1[0].clone());
    let wrong = check(&pair, &twice);
    assert_eq!(wrong.len(), 1, "duplicate rehearsal phase");
    assert!(wrong[0].ends_with("linux/launch: reported more than once"));
    let missing = check(&pair, &both[..1]);
    assert!(missing.iter().any(|why| why == "no macos rehearsal"));
    let dirty = format!("{commit}-dirty");
    assert!(review(&files, &dirty, &pair, &[], &both, &[], Some(&timing_json)).is_err());
    let mut one = pair.clone();
    let unobserved = one.iter_mut().find(|row| row.name == "mpstat").unwrap();
    unobserved.coverage = Coverage::Unobserved;
    unobserved.evidence.clear();
    assert_eq!(
        check(&one, &both),
        ["command mpstat: missing Rust disposition"]
    );
    for (at, phases) in [linux.as_slice(), mac.as_slice()].into_iter().enumerate() {
        for phase in phases {
            let mut runs = both.clone();
            let absent = format!("{}/{phase}", runs[at].0);
            runs[at].1.retain(|(id, _)| id.name != absent);
            let missing = check(&pair, &runs);
            assert_eq!(missing.len(), 1, "{absent}");
            assert!(missing[0].contains(&absent));
        }
    }
    for (file, phase) in [
        ("linux/server", "linux/launch"),
        ("linux/tw", "linux/reboot"),
        ("image.tar.zst", "linux/replacement"),
        ("rollback.tar.zst", "linux/rollback"),
        ("linux/thievesworld", "linux/rollback"),
        ("macos/tw", "macos/recording"),
        ("macos/server", "macos/launch"),
    ] {
        let original = fs::read(files.join(file)).unwrap();
        fs::write(files.join(file), b"different").unwrap();
        let wrong = check(&pair, &both);
        assert!(wrong.iter().any(|why| why.contains(phase)), "{wrong:?}");
        fs::write(files.join(file), original).unwrap();
    }
    for target in ["linux/thievesworld", "linux/server", "macos/server"] {
        let path = files.join(target);
        let original = fs::read(&path).unwrap();
        fs::copy(path.with_file_name("tw"), &path).unwrap();
        let refusal =
            review(&files, commit, &pair, &[], &both, &[], Some(&timing_json)).unwrap_err();
        assert!(refusal.contains("launcher must differ"), "{refusal}");
        fs::write(&path, original).unwrap();
    }
    fs::copy(files.join("linux/server"), &fallback).unwrap();
    let refusal = review(&files, commit, &pair, &[], &both, &[], Some(&timing_json)).unwrap_err();
    assert!(refusal.contains("same server"), "{refusal}");
    fs::remove_file(&fallback).unwrap();
    let absent = review(&files, commit, &pair, &[], &both, &[], Some(&timing_json)).unwrap_err();
    assert!(absent.contains("linux/thievesworld"), "{absent}");
    fs::write(&fallback, b"reference game").unwrap();
    fs::write(files.join("rollback.tar.zst"), b"abc").unwrap();
    let refusal = review(&files, commit, &pair, &[], &both, &[], Some(&timing_json)).unwrap_err();
    assert!(refusal.contains("same image"), "{refusal}");
    fs::remove_file(files.join("rollback.tar.zst")).unwrap();
    let absent = review(&files, commit, &pair, &[], &both, &[], Some(&timing_json)).unwrap_err();
    assert!(absent.contains("rollback.tar.zst"), "{absent}");
    fs::write(files.join("rollback.tar.zst"), b"previous").unwrap();

    // Non-command inventory rows (issue #991): rehearsal review must reject an unrelated passing
    // test (calendar substitution), swapped gameplay references, missing/one-sided observations,
    // and mismatched C++/Rust results, while accepting an independent paired AGGRESSIVE observation.
    let mut aggressive = inventory::list()
        .into_iter()
        .find(|row| row.kind == "mob special" && row.name == "AGGRESSIVE")
        .unwrap();
    let mut fido = inventory::list()
        .into_iter()
        .find(|row| row.kind == "mob special" && row.name == "fido")
        .unwrap();
    aggressive.evidence = vec!["procedures::turns::a_guard_does_what_it_does_in_the_server".into()];
    fido.evidence = vec!["procedures::turns::a_dog_eats_what_it_eats_in_the_server".into()];
    let mut runs_with_turns = both.clone();
    runs_with_turns[0].1.extend([
        (
            Id {
                source: "suite".into(),
                name: "procedures::turns::a_guard_does_what_it_does_in_the_server".into(),
            },
            Outcome::As("ok".into()),
        ),
        (
            Id {
                source: "suite".into(),
                name: "procedures::turns::a_dog_eats_what_it_eats_in_the_server".into(),
            },
            Outcome::As("ok".into()),
        ),
        (
            Id {
                source: "suite".into(),
                name: "calendar::both_clocks_follow_the_model".into(),
            },
            Outcome::As("ok".into()),
        ),
    ]);
    let obs_aggressive = inventory::behavior::Observation::paired(
        "mob special",
        "AGGRESSIVE",
        "procedures::turns::a_guard_does_what_it_does_in_the_server",
        "mob 3001 AGGRESSIVE",
        "turn",
        "took=true;events=2",
        "took=true;events=2",
    );
    let obs_fido = inventory::behavior::Observation::paired(
        "mob special",
        "fido",
        "procedures::turns::a_dog_eats_what_it_eats_in_the_server",
        "mob 3062 fido",
        "turn",
        "took=true;events=1",
        "took=true;events=1",
    );
    // Passing control: real AGGRESSIVE + fido observations pass.
    let ok = review(
        &files,
        commit,
        &[aggressive.clone(), fido.clone()],
        &[],
        &runs_with_turns,
        &[obs_aggressive.clone(), obs_fido.clone()],
        Some(&timing_json),
    )
    .unwrap()
    .0;
    assert_eq!(ok, Vec::<String>::new());
    // Failing control 1: calendar substitution on AGGRESSIVE even though calendar test is green.
    let mut cal_sub = aggressive.clone();
    cal_sub.evidence = vec!["calendar::both_clocks_follow_the_model".into()];
    let bad_cal = review(
        &files,
        commit,
        &[cal_sub],
        &[],
        &runs_with_turns,
        std::slice::from_ref(&obs_aggressive),
        Some(&timing_json),
    )
    .unwrap()
    .0;
    assert!(
        bad_cal.iter().any(|w| w.contains("mob special AGGRESSIVE")),
        "{bad_cal:?}"
    );
    // Failing control 2: swapping two genuine gameplay references in the same subsystem.
    let mut swapped_agg = aggressive.clone();
    let mut swapped_fido = fido.clone();
    std::mem::swap(&mut swapped_agg.evidence, &mut swapped_fido.evidence);
    let bad_swap = review(
        &files,
        commit,
        &[swapped_agg, swapped_fido],
        &[],
        &runs_with_turns,
        &[obs_aggressive.clone(), obs_fido.clone()],
        Some(&timing_json),
    )
    .unwrap()
    .0;
    assert!(
        bad_swap
            .iter()
            .any(|w| w.contains("mob special AGGRESSIVE"))
            && bad_swap.iter().any(|w| w.contains("mob special fido")),
        "{bad_swap:?}"
    );
    // Failing control 3: missing observation.
    let bad_missing = review(
        &files,
        commit,
        std::slice::from_ref(&aggressive),
        &[],
        &runs_with_turns,
        &[],
        Some(&timing_json),
    )
    .unwrap()
    .0;
    assert!(
        bad_missing
            .iter()
            .any(|w| w.contains("mob special AGGRESSIVE")),
        "{bad_missing:?}"
    );
    // Failing control 4: one-sided observations (C++-only and Rust-only).
    for (one_sided, expected) in [
        (
            inventory::behavior::Observation::cpp_only(
                "mob special",
                "AGGRESSIVE",
                "procedures::turns::a_guard_does_what_it_does_in_the_server",
                "mob 3001 AGGRESSIVE",
                "turn",
                "took=true;events=2",
            ),
            "missing Rust result",
        ),
        (
            inventory::behavior::Observation::rust_only(
                "mob special",
                "AGGRESSIVE",
                "procedures::turns::a_guard_does_what_it_does_in_the_server",
                "mob 3001 AGGRESSIVE",
                "turn",
                "took=true;events=2",
            ),
            "missing patched C++ result",
        ),
    ] {
        let bad_side = review(
            &files,
            commit,
            std::slice::from_ref(&aggressive),
            &[],
            &runs_with_turns,
            &[one_sided],
            Some(&timing_json),
        )
        .unwrap()
        .0;
        assert!(
            bad_side
                .iter()
                .any(|w| w.contains("mob special AGGRESSIVE") && w.contains(expected)),
            "{bad_side:?}"
        );
    }
    // Failing control 5: mismatched observed C++ vs Rust result.
    let mismatched = inventory::behavior::Observation::paired(
        "mob special",
        "AGGRESSIVE",
        "procedures::turns::a_guard_does_what_it_does_in_the_server",
        "mob 3001 AGGRESSIVE",
        "turn",
        "took=true;events=2",
        "took=false;events=0",
    );
    let bad_mismatch = review(
        &files,
        commit,
        &[aggressive],
        &[],
        &runs_with_turns,
        &[mismatched],
        Some(&timing_json),
    )
    .unwrap()
    .0;
    assert!(
        bad_mismatch
            .iter()
            .any(|w| w.contains("mob special AGGRESSIVE") && w.contains("mismatched")),
        "{bad_mismatch:?}"
    );
    fs::remove_dir_all(files).unwrap();
}

const ONE: &str = "   Running tests/suite/main.rs (target/debug/deps/suite-1234)
running 1 test
test one ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.01s
";
const CARGO: &str = "   Compiling conformance v0.1.0 (/twmud/conformance)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 9.10s
\x1b[1m\x1b[92m     Running\x1b[0m unittests src/lib.rs (target/debug/deps/tw-0c8d8a8bd1b0e8a5)

running 3 tests
test serve::tests::a_limit ... ok
test serve::tests::a_save ... tw: restored players.d/t/tester ... ok, it was stopped
ok
test serve::tests::a_panic - should panic ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests/suite/main.rs (/twmud/target/debug/deps/suite-972d29b3a53b35e3)

running 5 tests
test login::logins_conform has been running for over 60 seconds

inventory: command: 9 characterized
test login::logins_conform ... ok
test play::a_long_run ... ignored, a long run, see README.md
test play::no_reason ... ignored
test saves::a_new_one ... FAILED
test saves::both_agree ... ok

failures:

---- saves::a_new_one stdout ----
test saves::printed_by_a_test ... ok

test result: FAILED. 2 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out; finished in 9.87s

   Doc-tests tw

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
";
/// Tests of documentation. Those that must not compile are run by themselves, and not in the order
/// of their lines.
const EXAMPLES: &str = "   Doc-tests game

running 1 test
test game/src/arena.rs - arena::Id (line 42) ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 4 tests
test game/src/arena.rs - arena::Id (line 152) - compile fail ... ok
test game/src/arena.rs - arena::Id (line 48) - compile fail ... FAILED
test game/src/arena.rs - arena::Birth (line 18) - compile fail ... ok
test game/src/lib.rs - (line 3) - compile fail ... ok

failures:

---- game/src/arena.rs - arena::Id (line 48) - compile fail stdout ----
Some expected error codes were not found: [\"E0451\"]

test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.51s
";
// Two distinct examples of the same item, each run by itself.
const REFUSALS: &str = "   Doc-tests game
running 1 test
test game/src/arena.rs - arena::Id (line 11) - compile fail ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

running 1 test
test game/src/arena.rs - arena::Id (line 18) - compile fail ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
";
const SPOCK: &str = r#"{"version":1,"spec":"spec/a.spock","model":"design","outcome":{"kind":"ok"},"distinct":3,"generated":3,"unchecked":[],"trace":[],"expected":"ok","expectation_matched":true,"passed":true}
{"version":1,"spec":"spec/a.spock","model":"bug_one","outcome":{"kind":"invariant","name":"State::safe"},"distinct":3,"generated":3,"unchecked":[],"trace":[{"action":null,"state":{},"args":[]}],"expected":"invariant(State::safe)","expectation_matched":true,"passed":true}
{"version":1,"spec":"spec/a.spock","model":"bug_two","outcome":{"kind":"invariant","name":"State::safe"},"distinct":3,"generated":3,"unchecked":[],"trace":[],"expected":"invariant(State::live)","expectation_matched":false,"passed":false}
{"ended": 1}
"#;
const PROOF: &str = r#"{"version":1,"spec":"spec/abilities.spock","model":"any_table","outcome":{"kind":"proved"},"obligations":134,"proved":134,"failed":0,"unknown":0,"unchecked":[],"expected":"ok","expectation_matched":true,"passed":true}
{"ended": 0}
"#;
const NODE: &str = "TAP version 13
# Subtest: the map - drawn
ok 1 - the map - drawn
  ---
  duration_ms: 1.4
  ...
# Subtest: later
ok 2 - later # SKIP no time
  ---
  duration_ms: 0.4
  ...
not ok 3 - wrong
  ---
  duration_ms: 0.4
  ...
ok 4 - never # SKIP
1..4
# tests 4
# suites 0
# pass 1
# fail 1
# cancelled 0
# skipped 2
# todo 0
";
const LINES: &str = "login\tLogin.cfg\tok\nlogin\tBrokenTries.cfg\tinvariant(Tries)\n";
const LOGS: [(&str, &str); 6] = [
    ("suite.txt", CARGO),
    ("doc-tests.txt", EXAMPLES),
    ("models.jsonl", SPOCK),
    ("proof.jsonl", PROOF),
    ("page.test.mjs.tap", NODE),
    ("login.tsv", LINES),
];

/// Each log says what ran, and how it came out.
#[test]
fn logs_are_read() {
    fn read((file, text): (&str, &str)) -> Vec<String> {
        let ran = log(file, text).unwrap_or_else(|why| panic!("{why}"));
        let line = |(id, outcome): (Id, Outcome)| match outcome {
            Outcome::As(outcome) => format!("{id}: {outcome}"),
            Outcome::Failed(why) => format!("{id}: failed: {why}"),
            Outcome::Ignored(why) => format!("{id}: ignored: {why}"),
            Outcome::Slow => format!("{id}: slow"),
        };
        ran.into_iter().map(line).collect()
    }
    assert_eq!(
        LOGS.map(read).concat(),
        [
            "tw serve::tests::a_limit: ok",
            "tw serve::tests::a_save: ok",
            "tw serve::tests::a_panic: ok",
            "suite login::logins_conform: slow",
            "suite login::logins_conform: ok",
            "suite play::a_long_run: ignored: a long run, see README.md",
            "suite play::no_reason: ignored: no reason",
            "suite saves::a_new_one: failed: FAILED",
            "suite saves::both_agree: ok",
            "doc-tests of game arena::Id #1: ok",
            "doc-tests of game arena::Id - compile fail #2: ok",
            "doc-tests of game arena::Id - compile fail #1: failed: FAILED",
            "doc-tests of game arena::Birth - compile fail #1: ok",
            "doc-tests of game game - compile fail #1: ok",
            "spec/a.spock design: ok",
            "spec/a.spock bug_one: invariant(State::safe)",
            "spec/a.spock bug_two: failed: invariant(State::safe), and the spec expects \
             invariant(State::live)",
            "spec/abilities.spock any_table: proved",
            "page.test.mjs the map - drawn: ok",
            "page.test.mjs later: ignored: no time",
            "page.test.mjs wrong: failed: failed",
            "page.test.mjs never: ignored: no reason",
            "login Login.cfg: ok",
            "login BrokenTries.cfg: invariant(Tries)",
        ]
    );
    let table = r#"[{"name":"one","passed":true},{"name":"two","passed":false}]"#;
    assert_eq!(
        conformance::spock::reports(table, Some(1)).unwrap().len(),
        2
    );

    // Colons, quotes and backslashes inside a string do not introduce new fields.
    let quoted = SPOCK.replace(r#""state":{}"#, r#""state":{"a:b":"\\\":c"}"#);
    assert_eq!(
        read(("models.jsonl", &quoted)),
        read(("models.jsonl", SPOCK))
    );
    let next = ONE.replace("test one", "test two");
    let both = format!("suite-part: tests 1 to 2 of 2\n{ONE}\n{next}");
    assert_eq!(
        read(("suite.txt", &both)),
        ["suite one: ok", "suite two: ok"]
    );
    let times = "all doctests ran in 0.98s; merged doctests compilation took 0.22s\n";
    let timed = format!("{REFUSALS}{times}");
    assert_eq!(read(("doc-tests.txt", &timed)).len(), 2);

    let slow = REFUSALS.replacen(
        "running 1 test\n",
        "running 1 test\ntest game/src/arena.rs - arena::Id (line 11) - compile fail \
         has been running for over 60 seconds\n",
        1,
    );
    assert_eq!(
        read(("doc-tests.txt", &slow)),
        [
            "doc-tests of game arena::Id - compile fail #1: slow",
            "doc-tests of game arena::Id - compile fail #1: ok",
            "doc-tests of game arena::Id - compile fail #2: ok",
        ]
    );
}

/// A test that takes more than a minute is named, unless slow.tsv has it: `logins_conform` does in the log
/// above. What slow.tsv has is a test that must run, so none stays there that is gone, and there are
/// never others than now.
#[test]
fn what_takes_too_long_is_named() {
    const HEAD: &str = "source\tname\twhy\n";
    const LINE: &str = "suite\tlogin::logins_conform\tit is long\n";
    let ran = log("suite.txt", CARGO).unwrap();
    let named = |lines: &str| too_slow(&may_be_slow(&format!("{HEAD}{lines}")).unwrap(), &ran);
    let it = ["suite login::logins_conform: took more than a minute"];
    assert_eq!(named(""), it);
    assert_eq!(named(&LINE.replace("suite", "play")), it);
    assert_eq!(named(LINE), Vec::<String>::new());
    for (text, why) in [
        (LINE.to_owned(), "the first line"),
        (format!("{HEAD}{LINE}{LINE}"), "is there twice"),
        (
            format!("{HEAD}{}", LINE.replace("it is long", "")),
            "empty cell",
        ),
    ] {
        let wrong = may_be_slow(&text).expect_err(why);
        assert!(wrong.contains(why), "{wrong}");
    }

    let mut needs = list();
    needs.extend(from_inventory(&needs, &inventory::list()));
    let text = fs::read_to_string(repo().join("conformance/slow.tsv")).unwrap();
    let mut gone = may_be_slow(&text).unwrap();
    // Take a name away here when it has gone from the list. One more is one more minute for everybody.
    // Names and no number: two changes that take one away each are right together as well.
    let now = [
        "suite character::the_server_does_what_the_spec_says",
        "suite compare::each_kind_of_difference_is_found_where_it_is",
        "suite following::no_order_ends_the_server_or_harms_who_gives_it",
        "suite game::who_joins_a_probe_can_fail",
        "suite gone::programs_take_people_out_of_a_running_server",
        "suite install::lists::whatever_happens_the_last_file_or_the_new_one_is_there",
        "suite save_trace::saves_conform_wherever_the_server_dies",
        "suite sweep::no_command_overflows_on_the_longest_line",
        "suite zones::resets::every_shipped_zone_is_reset_as_in_the_original",
    ];
    let may: Vec<String> = gone.keys().map(ToString::to_string).collect();
    assert_eq!(may, now);
    gone.retain(|id, _| !needs.iter().any(|need| need.id == *id));
    assert!(gone.is_empty(), "{gone:?}");
}

/// A log that breaks off, wherever that is, is refused, or shows the first part of what ran: the
/// rest is missing then, and has to be named.
#[test]
fn a_log_that_breaks_off_shows_nothing_new() {
    for (file, text) in LOGS {
        let whole = log(file, text).unwrap();
        let mut refused = 0;
        for (end, _) in text.char_indices() {
            match log(file, &text[..end]) {
                Err(_) => refused += 1,
                Ok(ran) => assert!(
                    whole.starts_with(&ran),
                    "{file}, cut to {:?}: {ran:?}",
                    &text[..end]
                ),
            }
        }
        assert!(refused > text.len() / 2, "{file}: {refused}");
    }
}

/// log-tests.sh, which hears nothing of what somebody asks of the tests that run now.
fn log_tests() -> Command {
    let mut run = Command::new(repo().join("conformance/log-tests.sh"));
    for asked in Asked::ALL {
        run.env_remove(asked.name());
    }
    run
}

/// What a server says that a test has started tears no result, whenever it says it: log-tests.sh keeps
/// that out of the log. With both streams in one file, the result of `one` is lost.
#[test]
fn what_a_server_says_is_not_in_the_log() {
    const TESTS: &str = "
        echo '     Running tests/first.rs (target/debug/deps/first-0c8d)' >&2
        echo 'running 2 tests'
        printf 'test one ... ok'; echo 'Sun Jun 15 15:06:40 2025 :: GMCP: 0 rooms' >&2; echo
        echo 'test two ... FAILED'
        echo 'test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'
        printf '\\033[1m     Running\\033[0m tests/second.rs (target/debug/deps/second-0c8d)\\n' >&2
        echo 'running 1 test'
        echo 'test one ... ok'
        echo 'test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s'";
    let folder = scratch("log-tests");
    let file = folder.join("suite.txt");
    let logged = |tests: &str| {
        let mut run = log_tests();
        run.arg(&file).args(["bash", "-c", tests]);
        let run = run.output().unwrap();
        let text = fs::read_to_string(&file).unwrap();
        (run.status.code(), log("suite.txt", &text), run)
    };
    let id = |source: &str, name: &str| Id {
        source: source.into(),
        name: name.into(),
    };
    let ran = vec![
        (id("first", "one"), Outcome::As("ok".into())),
        (id("first", "two"), Outcome::Failed("FAILED".into())),
        (id("second", "one"), Outcome::As("ok".into())),
    ];
    // Whoever runs it still reads everything, and knows that a test has failed.
    let (code, read, run) = logged(&format!("{TESTS}; exit 101"));
    assert_eq!((code, read), (Some(101), Ok(ran.clone())));
    assert!(String::from_utf8_lossy(&run.stderr).contains("GMCP: 0 rooms"));
    assert!(String::from_utf8_lossy(&run.stdout).contains("test two ... FAILED"));
    assert_eq!(logged(TESTS).0, Some(0));
    // A name without its tests, or tests without a name, could give the results to another program.
    let fewer = TESTS.replacen("echo 'running 1 test'", ":", 1);
    assert_eq!(logged(&fewer).0, Some(1));
    let nameless = TESTS.replacen("Running tests/first", "tests/first", 1);
    assert_eq!(logged(&nameless).0, Some(1));

    let mixed = format!("exec 2>&1; {TESTS}");
    let mixed = Command::new("bash").args(["-c", &mixed]).output().unwrap();
    let read = log("suite.txt", &String::from_utf8_lossy(&mixed.stdout));
    assert!(read.unwrap_err().contains("not all there"));
    fs::remove_dir_all(folder).unwrap();
}

/// Tests that are told to do less, or something else, or to write what they should compare, pass as well.
/// So log-tests.sh begins none of them with such a variable, and says which it is.
#[test]
fn no_evidence_comes_of_a_short_cut() {
    let folder = scratch("short-cuts");
    for asked in Asked::ALL {
        let name = asked.name();
        let mut run = log_tests();
        run.env(name, "1").arg(folder.join("log.txt"));
        let run = run.args(["bash", "-c", "echo it began"]).output().unwrap();
        let said = String::from_utf8_lossy(&run.stderr);
        let is_refused = said.contains("no evidence") && said.contains(name);
        let has_begun = String::from_utf8_lossy(&run.stdout).contains("it began");
        let should = match asked.kind() {
            Kind::ShortCut => (Some(2), true, false),
            Kind::Harmless => (Some(0), false, true),
        };
        assert_eq!(
            (run.status.code(), is_refused, has_begun),
            should,
            "{name}: {said}"
        );
    }
    fs::remove_dir_all(folder).unwrap();
}

/// A successful driver cannot make a contradictory request or reply valid.
fn driver_logs() {
    use std::io::Write;
    use std::path::Path;
    use std::process::Stdio;

    use conformance::walks::{Walks, stands_for};

    let send = |request: &str, answer: &str| {
        let dir = scratch("driver-report");
        let relay = Path::new(env!("CARGO_BIN_EXE_walks"));
        let link = stands_for(Path::new("/bin/sh"), relay, &dir);
        let mut child = Command::new(link)
            .args([
                "-c",
                r#"for a in "$@"; do
                    IFS= read -r line || exit
                    case "$a" in
                        "") ;;
                        *'|') printf '%s' "${a%|}" ;;
                        *'+') printf '%s\n%s\n' "${a%+}" "${a%+}" ;;
                        *) printf '%s\n' "$a" ;;
                    esac
                done"#,
                "sh",
            ])
            .args(answer.split('\n'))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
        let output = child.wait_with_output().unwrap();
        let seen = Walks::default().add(&dir);
        fs::remove_dir_all(dir).unwrap();
        (output.status.code(), output.stdout, seen)
    };
    let reset = r#"{"op":"reset"}"#;
    let answer = r#"{"state":{"paid":true}}"#;
    let (status, reply, seen) = send(reset, answer);
    assert_eq!(status, Some(0));
    assert_eq!(reply, format!("{answer}\n").into_bytes());
    assert_eq!(seen, Ok(()));
    for (ask, reply) in [
        (r#"{"op":"quit","op":"reset"}"#, answer),
        (reset, r#"{"state":{"paid":false,"paid":true}}"#),
    ] {
        let (status, bytes, seen) = send(ask, reply);
        assert_eq!(status, Some(101), "ambiguous driver traffic");
        assert!(bytes.is_empty(), "ambiguous reply reached spock");
        assert!(seen.unwrap_err().contains("repeated JSON field"));
    }

    let step = r#"{"op":"step","action":"State::arrive","args":[]}"#;
    let ask = format!("{reset}\n{step}");
    let tried = r#"{"outcome":"refused","state":{}}"#;
    let done = r#"{"outcome":"took","state":{}}"#;
    for last in [tried, done] {
        let (status, reply, seen) = send(&ask, &format!("{answer}\n{last}"));
        assert_eq!(status, Some(0), "valid last reply");
        assert_eq!(reply, format!("{answer}\n{last}\n").into_bytes());
        assert_eq!(seen, Ok(()));
    }
    let unsupported = r#"{"outcome":"unsupported","state":{}}"#;
    let malformed = r#"{"outcome":false,"state":{}}"#;
    let absent = r#"{"outcome":"took"}"#;
    for (last, why, label) in [
        ("", "no reply from driver", "lost reply"),
        (answer, "missing driver outcome", "no outcome"),
        (
            &format!("{done}|"),
            "unfinished driver reply",
            "unfinished line",
        ),
        (
            unsupported,
            "unsupported driver outcome",
            "unsupported step",
        ),
        (
            malformed,
            "unsupported driver outcome",
            "non-string outcome",
        ),
        (absent, "invalid driver state", "no state"),
    ] {
        let (status, reply, seen) = send(&ask, &format!("{answer}\n{last}"));
        assert_eq!(status, Some(101), "bad final reply: {label}");
        assert_eq!(reply, format!("{answer}\n").into_bytes());
        let error = seen.expect_err(why);
        assert!(error.contains(why), "{error}");
    }

    let (rc, bytes, seen) = send(reset, &format!("{answer}+"));
    assert_eq!(rc, Some(101), "unsolicited reply");
    assert_eq!(bytes, format!("{answer}\n").into_bytes());
    assert!(seen.unwrap_err().contains("extra driver reply"));

    let dir = scratch("walk-records");
    let file = dir.join("one.walks");
    let read = |body: &str| {
        let header = r#"{"args":"test"}"#;
        fs::write(&file, format!("{header}\n{body}\n")).unwrap();
        Walks::default().add(&dir)
    };
    assert_eq!(read(r#"{"ended":0}"#), Ok(()));
    let step = r#"{"action":"world::State::arrive","args":[],"state":{}}"#;
    let trace = format!(r#"[{{"state":{{}}}},{step},{step}]"#);
    let walk = |steps: &str| format!(r#"{{"steps":{steps},"trace":{trace},"refused":null}}"#);
    let first = walk(r#"["arrive"]"#);
    let second = r#"{"steps":[],"trace":[{"state":{}}],"refused":"State::arrive"}"#;
    let end = r#"{"ended":0}"#;
    read(&format!("{first}\n{second}\n{end}")).unwrap();
    let mut list = Walks::default();
    list.add(&dir).unwrap();
    list.assert_often("test", 50, &["arrive"]);
    assert_eq!(list.to_string(), "test: of 2 walks\n  1 arrive\n");
    for (steps, why) in [
        (r#"["arrive","arrive"]"#, "padded walk"),
        (r#"["other"]"#, "invented step"),
        ("[]", "omitted step"),
    ] {
        let wrong = read(&format!("{}\n{end}", walk(steps))).expect_err(why);
        assert!(wrong.contains("walk steps disagree with trace"), "{wrong}");
    }
    let bare = r#"{"steps":["arrive"],"trace":[],"refused":null}"#;
    let wrong = read(&format!("{bare}\n{end}")).expect_err("missing trace");
    assert!(wrong.contains("no reset in a walk"), "{wrong}");
    for (body, why) in [
        (r#"{"ended":1,"ended":0}"#, "repeated JSON field"),
        ("{\"ended\":1}\n{\"ended\":0}", "after the driver ended"),
        (r#"{"steps":[],"ended":0}"#, "fields beside driver exit"),
    ] {
        let wrong = read(body).expect_err(why);
        assert!(wrong.contains(why), "{wrong}");
    }
    fs::remove_dir_all(dir).unwrap();
}

/// What no program wrote like this is an error, and not a log in which nothing failed.
#[test]
fn malformed_logs_are_refused() {
    driver_logs();
    let without = |text: &str, line: &str| text.replacen(&format!("{line}\n"), "", 1);
    let cases = [
        ("suite.txt", String::new(), "nothing ran"),
        (
            "suite.txt",
            "error: no such command: `test`\n".into(),
            "nothing ran",
        ),
        // A filter that matched nothing: cargo says ok.
        (
            "suite.txt",
            "     Running tests/play.rs (target/debug/deps/play-0c8d)\n\nrunning 0 tests\n\n\
             test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; \
             finished in 0.00s\n"
                .into(),
            "nothing ran",
        ),
        // A line that other output has run into.
        (
            "suite.txt",
            CARGO.replace("test saves::both_agree", "a warning test saves::both_agree"),
            "not all there",
        ),
        (
            "suite.txt",
            without(CARGO, "test login::logins_conform ... ok"),
            "not all there",
        ),
        (
            "doc-tests.txt",
            EXAMPLES.replace("(line 18)", ""),
            "no line in",
        ),
        (
            "doc-tests.txt",
            REFUSALS.replace("(line 18)", "(line 11)"),
            "two results for doc-tests of game",
        ),
        (
            "doc-tests.txt",
            REFUSALS.replacen("result: ok.", "result: FAILED.", 1),
            "does not match",
        ),
        (
            "doc-tests.txt",
            REFUSALS.replacen("1 passed; 0 failed", "0 passed; 1 failed", 1),
            "does not match",
        ),
        (
            "suite.txt",
            CARGO.replace("serve::tests::a_save", "serve::tests::a_limit"),
            "two results for tw",
        ),
        (
            "doc-tests.txt",
            REFUSALS.replacen("test result:", "test extra ... FAILED\ntest result:", 1),
            "extra result",
        ),
        (
            "suite.txt",
            CARGO.replace("test login::logins_conform has", "test somebody_else has"),
            "no result for slow test",
        ),
        (
            "suite.txt",
            CARGO.replace("test saves::both", "   Doc-tests other\ntest saves::both"),
            "examples began before",
        ),
        (
            "suite.txt",
            format!("{ONE}another program failed\n"),
            "unexpected output outside tests",
        ),
        (
            "suite.txt",
            ONE.trim_end().to_owned(),
            "it breaks off in a line",
        ),
        (
            "suite.txt",
            ONE.replace("0.01s", "0.01s; FAILED"),
            "does not match",
        ),
        (
            "suite.txt",
            ONE.replace("0 measured", "1 measured"),
            "does not match",
        ),
        (
            "suite.txt",
            ONE.replace("; finished in 0.01s", ""),
            "does not match",
        ),
        (
            "suite.txt",
            ONE.replace("suite-1234", "other-1234"),
            "invalid cargo heading",
        ),
        (
            "suite.txt",
            ONE.replace("suite-1234", "suite-"),
            "invalid cargo heading",
        ),
        (
            "suite.txt",
            format!("{ONE}Running tests/next.rs (target/debug/deps/next-1234)\n"),
            "heading without tests",
        ),
        (
            "suite.txt",
            format!("Running tests/next.rs (target/debug/deps/next-1234)\n{ONE}"),
            "another program began",
        ),
        (
            "suite.txt",
            format!("{ONE}test one has been running for over 60 seconds\n"),
            "slow notice outside a test",
        ),
        (
            "doc-tests.txt",
            format!("{REFUSALS}{REFUSALS}"),
            "repeated doc heading",
        ),
        (
            "suite.txt",
            ONE.replace("test one ... ok", "test one ... ok, FAILED"),
            "not all there",
        ),
        (
            "doc-tests.txt",
            REFUSALS.replace("(line 18) - compile fail", "(line 11)"),
            "arena.rs:11 labels both",
        ),
        (
            "doc-tests.txt",
            REFUSALS.replace("Id (line 18)", "Key (line 11)"),
            "arena.rs:11 labels both",
        ),
        (
            "doc-tests.txt",
            REFUSALS.replace("game/src", "rules/src"),
            "wrong source for doc-tests of game",
        ),
        (
            "doc-tests.txt",
            REFUSALS.replace("(line 18)", "(line 0)"),
            "no line in",
        ),
        (
            "doc-tests.txt",
            REFUSALS.replace("(line 18)", "(line 18) #2"),
            "no line in",
        ),
        ("models.jsonl", "[]\n".into(), "how spock ended"),
        (
            "models.jsonl",
            "{\"ended\": 0}\n".into(),
            "it reports nothing",
        ),
        (
            "models.jsonl",
            SPOCK.replace(",\"passed\":true", ""),
            "no report of a model",
        ),
        // One model failed, and spock says so in its report and by how it ends, or it is not believed.
        (
            "models.jsonl",
            SPOCK.replace("\"ended\": 1", "\"ended\": 0"),
            "it ended with 0, and 1 of its 3 reports",
        ),
        (
            "models.jsonl",
            SPOCK.replace("\"passed\":false", "\"passed\":true"),
            "it ended with 1, and 0 of its 3 reports",
        ),
        (
            "models.jsonl",
            SPOCK.replace("\"ended\": 1", "\"ended\": 137"),
            "it ended with 137",
        ),
        (
            "models.jsonl",
            SPOCK.replace("\"design\"", "null"),
            "no report of a model",
        ),
        (
            "models.jsonl",
            PROOF.replace(r#""ended": 0"#, r#""ended":0,"passed":false"#),
            "extra fields beside the spock exit",
        ),
        (
            "models.jsonl",
            PROOF.replace(r#""version":1"#, r#""ended":1,"version":1"#),
            "spock exit in a report",
        ),
        (
            "models.jsonl",
            PROOF.replace(r#""proved":134"#, r#""proved":0,"\u0070roved":134"#),
            "repeated JSON field",
        ),
        (
            "models.jsonl",
            PROOF.replace(r#""kind":"proved""#, r#""kind":"unknown","kind":"proved""#),
            "repeated JSON field",
        ),
        (
            "models.jsonl",
            PROOF.replace(r#""ended": 0"#, r#""ended":1,"ended":0"#),
            "repeated JSON field",
        ),
        (
            "models.jsonl",
            PROOF.trim_end().to_owned(),
            "breaks off in a line",
        ),
        // Keep the successful verdict and exit status, change only its supporting counts.
        (
            "models.jsonl",
            PROOF
                .replace(r#""proved":134"#, r#""proved":0"#)
                .replace(r#""unknown":0"#, r#""unknown":134"#),
            "not all obligations were proved",
        ),
        (
            "models.jsonl",
            PROOF.replace("134", "0"),
            "not all obligations were proved",
        ),
        (
            "models.jsonl",
            PROOF.replace(r#""failed":0"#, r#""failed":1"#),
            "not all obligations were proved",
        ),
        (
            "models.jsonl",
            PROOF.replace(r#""unknown":0,"#, ""),
            "not all obligations were proved",
        ),
        (
            "models.jsonl",
            PROOF.replace(r#""unchecked":[]"#, r#""unchecked":["rule"]"#),
            "list of unchecked rules",
        ),
        (
            "models.jsonl",
            PROOF.replace(
                r#""expectation_matched":true"#,
                r#""expectation_matched":false"#,
            ),
            "inconsistent spock verdict",
        ),
        (
            "models.jsonl",
            SPOCK.replace(r#""distinct":3"#, r#""distinct":0"#),
            "inconsistent spock exploration",
        ),
        (
            "models.jsonl",
            SPOCK.replace(r#"[{"action":null,"state":{},"args":[]}]"#, "[]"),
            "inconsistent spock exploration",
        ),
        (
            "models.jsonl",
            SPOCK.replace(r#""state":{}"#, r#""state":null"#),
            "inconsistent spock exploration",
        ),
        (
            "models.jsonl",
            SPOCK.replace(r#""generated":3"#, r#""generated":3,"unknown":1"#),
            "inconsistent spock exploration",
        ),
        (
            "models.jsonl",
            PROOF.replace(r#""obligations":134"#, r#""obligations":134,"trace":[]"#),
            "not all obligations were proved",
        ),
        (
            "proofs.tsv",
            "spec/abilities.spock\tany_table\tproved\n".into(),
            "wrong kind of log",
        ),
        (
            "proofs.tsv",
            "kani\tnew\tunknown\n".into(),
            "unexpected result",
        ),
        (
            "lean.tsv",
            "lean\tnew\trefuted()\n".into(),
            "unexpected result",
        ),
        (
            "suite.tsv",
            "suite\tsynthetic::case\tok\n".into(),
            "wrong kind of log for suite",
        ),
        (
            "page.tsv",
            "page.test.mjs\tthe map\tok\n".into(),
            "wrong kind of log for page",
        ),
        ("suite.tap", NODE.into(), "wrong kind of log for suite"),
        ("page.test.mjs.tap", without(NODE, "1..4"), "a plan of None"),
        (
            "page.test.mjs.tap",
            NODE.replace("ok 2 -", "ok 1 -"),
            "wrong TAP number",
        ),
        (
            "page.test.mjs.tap",
            NODE.replace("# fail 1", "# fail 0"),
            "expected # fail 1 in TAP totals",
        ),
        (
            "page.test.mjs.tap",
            NODE.replace("1..4", "1..4\n1..4"),
            "expected # tests 4 in TAP totals",
        ),
        (
            "page.test.mjs.tap",
            NODE.replace("ok 1 -", "Bail out!\nok 1 -"),
            "Bail out!",
        ),
        (
            "page.test.mjs.tap",
            without(NODE, "not ok 3 - wrong"),
            "3 tests",
        ),
        (
            "login.tsv",
            "login\tnew.cfg\tunknown\n".into(),
            "unexpected result",
        ),
        (
            "suite.tsv",
            "suite\tcase.cfg\tok\n".into(),
            "wrong kind of log for suite",
        ),
        (
            "models.jsonl",
            SPOCK.replace("invariant", "unknown"),
            "unexpected result unknown",
        ),
        ("login.tsv", "login\tLogin.cfg\t\n".into(), "an empty cell"),
        (
            "login.tsv",
            "login Login.cfg ok\n".into(),
            "1 columns, not 3",
        ),
        ("suite.log", CARGO.into(), "no log has a name like that"),
    ];
    for (file, text, why) in cases {
        let wrong = log(file, &text).expect_err(why);
        assert!(wrong.contains(why), "{wrong}");
    }

    // The test driver and the logged model reader share the same intake. Spock
    // can report a JSON array or a series of JSON lines.
    let entry = r#"{"name":"hero","passed":false,"passed":true}"#;
    for report in [entry.to_owned(), format!("[{entry}]")] {
        let why = conformance::spock::reports(&report, Some(0)).expect_err("ambiguous test");
        assert!(why.contains("repeated JSON field"), "{why}");
    }

    let row = "login\tmodel\tlogin\tLogin.cfg\tok\tany\n";
    let head = format!("{}\n", conformance::evidence::COLUMNS);
    assert_eq!(needs(&format!("{head}{row}")).unwrap().len(), 1);
    for (text, why) in [
        (
            format!("{head}login\tproof\tsuite\tan_ordinary_test\tok\tany\n"),
            "wrong claim for suite",
        ),
        (
            format!("{head}login\tproof\tspec/a.spock\tproved_model\tproved\tany\n"),
            "wrong claim for spec/a.spock",
        ),
        (
            format!("{head}login\trefused\tdoc-tests of game\tId #1\tok\tany\n"),
            "wrong claim for doc-tests of game",
        ),
        (
            format!("{head}login\tlive\tdoc-tests of game\tId - compile fail #1\tok\tany\n"),
            "wrong claim for doc-tests of game",
        ),
        (
            format!("{head}login\trefused\tdoc-tests of game\tId - compile fail #0\tok\tany\n"),
            "wrong claim for doc-tests of game",
        ),
        (
            format!("{head}login\tproof\tlean\tOption::clone\tok\tlinux\n"),
            "wrong claim for lean",
        ),
        (row.to_owned(), "the first line"),
        (head.clone(), "asks for nothing"),
        (format!("{head}{row}{row}"), "is there twice"),
        (
            format!("{head}{}", row.replace("model", "guess")),
            "\"guess\" is none of",
        ),
        (
            format!("{head}{}", row.replace("any", "windows")),
            "\"windows\" is none of",
        ),
        (format!("{head}{}", row.replace("ok", "")), "an empty cell"),
        (format!("{head}login\tmodel\n"), "2 columns, not 6"),
        (
            format!("{head}login\tproof\tkani\tlogin::proofs::one\tproved\tany\n"),
            "kani runs on linux only",
        ),
    ] {
        let wrong = needs(&text).expect_err(why);
        assert!(wrong.contains(why), "{wrong}");
    }
}

/// A whole last call can vanish from both journals without leaving a gap
/// in either list of call numbers. Use the real property that always takes
/// 1,000 cases and reports its deliberate failure before libtest accepts it.
fn the_last_call_counts() {
    let dir = scratch("last-call");
    let log = dir.join("suite.txt");
    fs::write(dir.join("commit"), "6b0f9cc\n").unwrap();
    fs::write(dir.join("system"), format!("{}\n", On::here())).unwrap();
    let run = log_tests()
        .arg(&log)
        .args(["bash", "-c"])
        .arg(
            r#"echo 'Running tests/suite/main.rs (target/debug/deps/suite-0c8d)' >&2
               exec "$0" --exact chance::an_outcome_that_never_comes_up_is_missed"#,
        )
        .arg(std::env::current_exe().unwrap())
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    let read = || folder(&dir, "6b0f9cc");
    assert_eq!(read().unwrap().1.len(), 1);
    let requests = dir.join(conformance::properties::REQUESTS);
    let results = dir.join(conformance::properties::LOG);
    let asked = fs::read_to_string(&requests).unwrap();
    let answered = fs::read_to_string(&results).unwrap();
    assert_eq!(conformance::properties::folder(&dir).unwrap().len(), 1);

    let refused = |why: &str| {
        let problem = read().expect_err(why);
        assert!(problem.contains("property record"), "{problem}");
    };
    fs::write(&requests, "").unwrap();
    fs::write(&results, "").unwrap();
    refused("lost the last pair");
    fs::write(&requests, &asked).unwrap();
    fs::write(&results, &answered).unwrap();

    // All three edits preserve the number of calls and leave valid logs.
    for (file, why) in [
        (&requests, "changed request"),
        (&results, "changed result"),
        (&log, "another suite"),
    ] {
        let text = fs::read_to_string(file).unwrap();
        fs::write(file, format!(" {text}")).unwrap();
        refused(why);
        fs::write(file, text).unwrap();
    }
    read().unwrap();
    fs::remove_file(dir.join("properties.complete")).unwrap();
    refused("no completion");
    fs::remove_dir_all(dir).unwrap();
}

/// Logs count for the commit that they are about, and for no other.
#[test]
fn logs_of_another_commit_are_refused() {
    the_last_call_counts();
    let logs = scratch("logs");
    let refused = |commit: &str| folder(&logs, commit).unwrap_err();
    fs::write(logs.join("login.tsv"), LINES).unwrap();
    assert!(
        refused("6b0f9cc").contains("/commit: "),
        "{}",
        refused("6b0f9cc")
    );
    fs::write(logs.join("commit"), "6b0f9cc\n").unwrap();
    assert!(refused("6b0f9cc").contains("/system: "));
    fs::write(logs.join("system"), "windows\n").unwrap();
    assert!(refused("6b0f9cc").contains("\"windows\" is none of"));
    for system in ["any\n", "linux\nmacos\n", "macos\n\n"] {
        fs::write(logs.join("system"), system).unwrap();
        assert!(refused("6b0f9cc").contains("expected one named system"));
    }
    fs::write(logs.join("system"), "macos\n").unwrap();
    let (system, ran) = folder(&logs, "6b0f9cc").unwrap();
    assert_eq!((system, ran.len()), (On::Macos, 2));
    assert!(refused("6b0f9cc-dirty").contains("is about 6b0f9cc, and this"));
    fs::write(logs.join("notes"), "all went well").unwrap();
    assert!(refused("6b0f9cc").contains("notes: no log has a name like that"));
    fs::remove_file(logs.join("notes")).unwrap();

    // rustdoc numbers its examples within one log per crate on each system.
    let other = scratch("logs");
    let pair = [logs.clone(), other.clone()];
    let read = |dirs: &[std::path::PathBuf]| conformance::evidence::read_all(dirs, "6b0f9cc");
    let tool = "tool\tspock\t0.18.0\n";
    for folder in &pair {
        fs::write(folder.join("commit"), "6b0f9cc\n").unwrap();
        fs::write(folder.join("tools.tsv"), tool).unwrap();
        fs::write(folder.join("doc-tests.txt"), REFUSALS).unwrap();
    }
    fs::write(other.join("system"), "linux\n").unwrap();
    assert_eq!(read(&pair).unwrap().len(), 2);
    let changed = REFUSALS.replace("Id (line", "Other (line");
    fs::write(other.join("doc-tests.txt"), &changed).unwrap();
    fs::write(other.join("system"), "macos\n").unwrap();
    let wrong = read(&pair).expect_err("split ordinal series");
    assert!(wrong.contains("more than one log for game on macos"));
    fs::write(logs.join("extra.txt"), &changed).unwrap();
    assert!(refused("6b0f9cc").contains("more than one log for game on macos"));
    fs::remove_file(logs.join("extra.txt")).unwrap();
    fs::remove_file(other.join("doc-tests.txt")).unwrap();
    assert_eq!(read(&pair).unwrap().len(), 2);
    let wrong = read(&[other.clone(), other.clone()]).expect_err("same folder twice");
    assert!(wrong.contains("same folder twice"));
    fs::write(other.join("tools.tsv"), tool.repeat(2)).unwrap();
    let wrong = read(&pair).expect_err("repeated tool in one job");
    assert!(wrong.contains("two versions of spock in one job"));
    fs::remove_dir_all(other).unwrap();
    fs::remove_dir_all(logs).unwrap();
}

/// What a spec has in its head if it does not drive a server, and which servers those are.
const UNDRIVEN: [(&str, &[&str]); 3] = [
    ("\n// Not driven in C++: ", &["cpp"]),
    ("\n// Not driven in Rust: ", &["rust"]),
    ("\n// Driven in neither server: ", &["cpp", "rust"]),
];

/// The specs, by name, that drive only one of the two servers, or none, and do not say why; that say so
/// for no reason, as they do drive it; or that say it without the name of what checks it instead, one of
/// `checks`, or the number of the issue in which it is done.
///
/// A `test` block drives the server that its name ends with: `_cpp`, `_rust` or `_both`. One that has to
/// fail is about the test. A spec that uses another one drives that one too.
fn undriven(specs: &BTreeMap<String, String>, checks: &BTreeSet<String>) -> Vec<String> {
    let blocks = |text: &str| {
        let blocks = text.split("\ntest ").skip(1).map(|block| {
            let (name, body) = block.split_once(" {\n").unwrap();
            let body = &body[..body.find("\n}").unwrap()];
            (name.to_owned(), !body.contains("expect = "))
        });
        blocks
            .filter(|(_, holds)| *holds)
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    };
    let mut problems = Vec::new();
    for (spec, text) in specs.iter().filter(|(spec, _)| spec.ends_with(".spock")) {
        let itself = spec.trim_start_matches("spec/").trim_end_matches(".spock");
        let with = |text: &str| {
            let mut uses = text.lines().filter_map(|line| line.strip_prefix("use "));
            uses.any(|used| used.split([' ', ';']).next() == Some(itself))
        };
        let users = specs.iter().filter(|(_, text)| with(text));
        let tests: Vec<String> = users
            .map(|(_, text)| text)
            .chain([text])
            .flat_map(|text| blocks(text))
            .collect();
        let drives = |server: &str| {
            let mut ends = tests.iter().filter_map(|test| test.rsplit_once('_'));
            ends.any(|(_, end)| end == server || end == "both")
        };
        let head = text.lines().take_while(|line| line.starts_with("//"));
        let head = head.fold(String::new(), |head, line| head + "\n" + line) + "\n";
        let mut excused = Vec::new();
        for (start, servers) in UNDRIVEN {
            let Some((_, why)) = head.split_once(start) else {
                continue;
            };
            let why = why.split("\n//\n").next().unwrap().replace("\n//", "");
            let named = why.split('`').skip(1).step_by(2);
            let has_issue = why
                .split('#')
                .skip(1)
                .any(|n| n.starts_with(|c: char| c.is_ascii_digit()));
            if !has_issue
                && !named
                    .into_iter()
                    .any(|name| checks.contains(name) || specs.contains_key(name))
            {
                problems.push(format!(
                    "{spec}: name the check or the issue in `{}`",
                    start.trim()
                ));
            }
            excused.extend(servers);
        }
        for server in ["cpp", "rust"] {
            match (drives(server), excused.contains(&server)) {
                (true, true) => problems.push(format!("{spec}: it does drive {server}")),
                (false, false) => problems.push(format!("{spec}: nothing drives {server}")),
                _ => {}
            }
        }
    }
    problems
}

/// What a spec says of the game is held against both servers, so that it comes from the old one and
/// binds the new one. Where that cannot be, the spec says why, and what is there instead.
#[test]
fn a_spec_drives_both_servers_or_says_why_not() {
    let mut specs = BTreeMap::new();
    for entry in fs::read_dir(repo().join("spec")).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|e| e == "spock" || e == "slow")
        {
            let name = path.file_name().unwrap().to_str().unwrap();
            specs.insert(format!("spec/{name}"), fs::read_to_string(&path).unwrap());
        }
    }
    let checks: BTreeSet<String> = list()
        .into_iter()
        .map(|need| match &need.id.source[..] {
            "suite" => need.id.name,
            source => format!("{source}::{}", need.id.name),
        })
        .collect();
    assert_eq!(undriven(&specs, &checks), Vec::<String>::new());

    // The same check, of what it has to notice.
    let of = |text: &str| {
        let user = "use used as it {\n}\n\ntest used_cpp {\n    seeds = 1;\n}\n";
        let used = "// It is used.\n\ntest used_rust {\n    seeds = 1;\n}\n";
        let specs = [
            ("spec/a.spock", text),
            ("spec/used.spock", used),
            ("spec/user.slow", user),
        ];
        let specs = specs.map(|(name, text)| (name.to_owned(), text.to_owned()));
        undriven(&specs.into(), &["b::c".to_owned()].into())
    };
    let both = "\ntest a_cpp {\n    seeds = 1;\n}\n\ntest a_rust {\n    ..a_cpp;\n}\n";
    let cpp = "\ntest a_cpp {\n    seeds = 1;\n}\n\ntest wrong_rust {\n    expect = diverges;\n}\n";
    for (head, tests, problems) in [
        ("", both, vec![]),
        ("", "\ntest a_both {\n    seeds = 1;\n}\n", vec![]),
        ("", cpp, vec!["nothing drives rust"]),
        ("", "", vec!["nothing drives cpp", "nothing drives rust"]),
        ("// Not driven in Rust: see #1.\n", cpp, vec![]),
        ("// Not driven in Rust: that is\n// `b::c`.\n", cpp, vec![]),
        (
            "// Not driven in Rust: `spec/used.spock` does it.\n",
            cpp,
            vec![],
        ),
        ("// Driven in neither server: `b::c` does it.\n", "", vec![]),
        (
            "// Not driven in C++: see #1.\n",
            cpp,
            vec!["it does drive cpp", "nothing drives rust"],
        ),
        (
            "// Not driven in Rust: see #1.\n",
            both,
            vec!["it does drive rust"],
        ),
        (
            "// Not driven in Rust: later. See `b::d`.\n",
            cpp,
            vec!["name the check or the issue in `// Not driven in Rust:`"],
        ),
    ] {
        let wanted: Vec<_> = problems
            .iter()
            .map(|p| format!("spec/a.spock: {p}"))
            .collect();
        assert_eq!(
            of(&format!("// A spec.\n//\n{head}{tests}")),
            wanted,
            "{head}{tests}"
        );
    }
}

/// A rule that only the broken models check is a rule that nobody knows to hold. Reports of spock
/// do not say which rules a model checked, so this reads the specs. Models named `limit_*` and
/// `witness_*` break what the design does not promise.
#[test]
fn whatever_a_mistake_breaks_the_design_keeps() {
    let mut broken = 0;
    for (file, models) in specs() {
        let kept: BTreeSet<&String> = models
            .values()
            .filter(|m| m.breaks.is_none())
            .flat_map(|m| m.rules.values().flatten())
            .collect();
        for (name, model) in &models {
            let promised = !name.starts_with("limit_") && !name.starts_with("witness_");
            if let Some(rule) = model.breaks.as_ref().filter(|_| promised) {
                assert!(
                    kept.contains(rule),
                    "{file}: {name} breaks {rule}, which no other keeps"
                );
                broken += 1;
            }
        }
    }
    assert!(broken > 40, "{broken} models that break a rule");
}

/// Each spec with its models.
fn specs() -> Vec<(String, BTreeMap<String, Model>)> {
    let paths = fs::read_dir(repo().join("spec")).unwrap();
    let paths = paths.map(|entry| entry.unwrap().path());
    let specs = paths.filter(|path| path.extension().is_some_and(|e| e == "spock"));
    let specs = specs.map(|path| {
        let file = path.file_name().unwrap().to_str().unwrap().to_owned();
        (file, models(&fs::read_to_string(&path).unwrap()))
    });
    specs.collect()
}

#[derive(Clone, Default)]
struct Model {
    /// The rules in each of its lists, those of the model that it is made from included.
    rules: BTreeMap<&'static str, Vec<String>>,
    /// The rule that its `expect` names.
    breaks: Option<String>,
}

/// The models of a spec that `spock fmt` has formatted.
fn models(spec: &str) -> BTreeMap<String, Model> {
    let code = |line: &str| line.split("//").next().unwrap().trim_end().to_owned() + "\n";
    let spec: String = spec.lines().map(code).collect();
    let mut models: BTreeMap<String, Model> = BTreeMap::new();
    for text in spec.split("\nmodel ").skip(1) {
        let (name, body) = text.split_once(" {\n").unwrap();
        let body = &body[..body.find("\n}").unwrap()];
        // What stands between a setting and its semicolon.
        let setting = |start: &str| {
            let (_, rest) = body.split_once(&format!("    {start}"))?;
            Some(rest.split_once(';').unwrap().0)
        };
        let mut model = match setting("..") {
            Some(base) => models[base].clone(),
            None => Model::default(),
        };
        for list in ["invariants", "step_properties", "properties"] {
            if let Some(rules) = setting(&format!("{list} = [")) {
                let rules = rules.split([',', ']', '\n']).map(|r| r.trim().to_owned());
                model
                    .rules
                    .insert(list, rules.filter(|r| !r.is_empty()).collect());
            }
        }
        if let Some(expect) = setting("expect = ") {
            // `ok`, or `invariant(State::a_rule)`.
            let rule = expect.split_once('(').map(|(_, rule)| rule);
            model.breaks = rule.map(|r| r.trim_end_matches(')').to_owned());
        }
        models.insert(name.to_owned(), model);
    }
    models
}

/// Promotion accepts only the exact retained Linux candidate that passed the combined Linux/macOS
/// verdict for the same commit and workflow run. A substituted archive or image config, a missing
/// platform result, a failed or missing verdict, or a result from another candidate must all block
/// promotion, while retrying promotion of the same verified candidate keeps the same image.
#[test]
fn promotion_requires_matching_verdict_and_candidate() {
    use conformance::evidence::promotion::{Candidate, Verdict, verify_promotion};

    let commit = "782b733aa63487e1a617a1917b281b6cdd00cac6";
    let other_commit = "8bac0b8f16912c1fba16448a828a568e393a5e06";
    let run_id = "52979031225";
    let config_id = "sha256:cc3abed799730000000000000000000000000000000000000000000000000001";
    let other_config = "sha256:f54f5d65d4390000000000000000000000000000000000000000000000000002";
    let archive_sha = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
    let other_archive = "sha256:2222222222222222222222222222222222222222222222222222222222222222";

    let candidate_tsv = format!(
        "commit\t{commit}\nrun_id\t{run_id}\nrun_attempt\t1\nconfig_id\t{config_id}\narchive_sha256\t{archive_sha}\n"
    );
    let verdict_tsv = format!(
        "commit\t{commit}\nrun_id\t{run_id}\nrun_attempt\t1\nconfig_id\t{config_id}\narchive_sha256\t{archive_sha}\nverdict\tpass\n"
    );
    let candidate = Candidate::parse(&candidate_tsv).unwrap();
    let verdict = Verdict::parse(&verdict_tsv).unwrap();

    // Positive path: matching commit, run_id, archive digest, loaded Docker config ID, and pushed
    // registry manifest config digest.
    assert_eq!(
        verify_promotion(
            commit,
            run_id,
            &candidate,
            Some(&verdict),
            archive_sha,
            config_id,
            config_id,
        ),
        Ok(())
    );

    // Retry of the same verified candidate (attempt 2, same commit/run_id/archive/config) keeps
    // the exact same image.
    let retry_verdict = Verdict {
        run_attempt: "2".into(),
        ..verdict.clone()
    };
    assert_eq!(
        verify_promotion(
            commit,
            run_id,
            &candidate,
            Some(&retry_verdict),
            archive_sha,
            config_id,
            config_id,
        ),
        Ok(())
    );

    // Missing verdict blocks promotion.
    let err = verify_promotion(
        commit,
        run_id,
        &candidate,
        None,
        archive_sha,
        config_id,
        config_id,
    )
    .unwrap_err();
    assert!(err.contains("missing combined release verdict"), "{err}");

    // Failed verdict blocks promotion.
    let failed = Verdict {
        verdict: "fail".into(),
        ..verdict.clone()
    };
    let err = verify_promotion(
        commit,
        run_id,
        &candidate,
        Some(&failed),
        archive_sha,
        config_id,
        config_id,
    )
    .unwrap_err();
    assert!(err.contains("not pass"), "{err}");

    // Substituted archive bytes block promotion.
    let err = verify_promotion(
        commit,
        run_id,
        &candidate,
        Some(&verdict),
        other_archive,
        config_id,
        config_id,
    )
    .unwrap_err();
    assert!(err.contains("substituted image archive"), "{err}");

    // Substituted loaded Docker config ID blocks promotion.
    let err = verify_promotion(
        commit,
        run_id,
        &candidate,
        Some(&verdict),
        archive_sha,
        other_config,
        other_config,
    )
    .unwrap_err();
    assert!(err.contains("substituted Docker image"), "{err}");

    // Substituted registry manifest config digest blocks promotion verification.
    let err = verify_promotion(
        commit,
        run_id,
        &candidate,
        Some(&verdict),
        archive_sha,
        config_id,
        other_config,
    )
    .unwrap_err();
    assert!(err.contains("registry manifest config digest"), "{err}");

    // Result from another candidate (different run_id or different commit or different config).
    let other_run = Verdict {
        run_id: "99999999999".into(),
        ..verdict.clone()
    };
    let err = verify_promotion(
        commit,
        run_id,
        &candidate,
        Some(&other_run),
        archive_sha,
        config_id,
        config_id,
    )
    .unwrap_err();
    assert!(err.contains("another candidate run"), "{err}");

    let other_rev = Verdict {
        commit: other_commit.into(),
        ..verdict.clone()
    };
    let err = verify_promotion(
        commit,
        run_id,
        &candidate,
        Some(&other_rev),
        archive_sha,
        config_id,
        config_id,
    )
    .unwrap_err();
    assert!(err.contains("commit mismatch"), "{err}");

    let other_cfg_verdict = Verdict {
        config_id: other_config.into(),
        ..verdict.clone()
    };
    let err = verify_promotion(
        commit,
        run_id,
        &candidate,
        Some(&other_cfg_verdict),
        archive_sha,
        config_id,
        config_id,
    )
    .unwrap_err();
    assert!(err.contains("image config ID does not match"), "{err}");

    // Missing platform result (macOS absent) blocks the combined rehearsal verdict itself.
    let dir = scratch("promotion-missing-platform");
    fs::create_dir_all(dir.join("linux")).unwrap();
    fs::create_dir_all(dir.join("macos")).unwrap();
    fs::write(dir.join("linux/tw"), b"linux-tw").unwrap();
    fs::write(dir.join("linux/server"), b"linux-rust-server").unwrap();
    fs::write(dir.join("linux/thievesworld"), b"linux-cpp-server").unwrap();
    fs::write(dir.join("image.tar.zst"), b"candidate-archive").unwrap();
    fs::write(dir.join("rollback.tar.zst"), b"rollback-archive").unwrap();
    fs::write(dir.join("macos/tw"), b"macos-tw").unwrap();
    fs::write(dir.join("macos/server"), b"macos-rust-server").unwrap();
    let needs = list();
    let rows = conformance::inventory::list();
    let linux_only = vec![(On::Linux, whole(&needs, On::Linux))];
    let (problems, _) = conformance::evidence::rehearsal::review(
        &dir,
        commit,
        &rows,
        &needs,
        &linux_only,
        &[],
        None,
    )
    .unwrap();
    assert!(
        problems.iter().any(|p| p == "no macos rehearsal"),
        "{problems:?}"
    );
    fs::remove_dir_all(&dir).unwrap();
}

fn synthetic_timing_json(tw_digest: &str, server_digest: &str) -> String {
    let tw = tw_digest.strip_prefix("sha256:").unwrap_or(tw_digest);
    let server = server_digest
        .strip_prefix("sha256:")
        .unwrap_or(server_digest);
    serde_json::json!({
        "workload": {
            "watchers": ["Dockhand", "Jetbell"],
            "writers": ["Bowsun", "Hullsong", "Bayhelm", "Quayside"],
            "answers_per_watcher": 101,
            "save_rounds_per_writer": 16,
            "pulse_us": 250_000,
            "units": {
                "boot_ms": "ms",
                "ready_ms": "ms",
                "memory_kib": "KiB",
                "replies_us": "us",
                "save_reply_us": "us"
            },
            "observation_boundary": "client-observed over localhost TCP + web relay"
        },
        "clean": {
            "seed": 1767180000,
            "reference": {
                "image": "sha256:ref0001",
                "container": "c-ref-1",
                "tw": tw,
                "game": "cpp-ref-hash",
                "preparation_ms": 15,
                "boot_ms": 380,
                "ready_ms": 395,
                "shutdown_ms": 110,
                "memory_kib": {
                    "ready": {"RSS": 38000, "HWM": 40000},
                    "playing": {"RSS": 42000, "HWM": 44000}
                },
                "replies": [
                    {
                        "first_us": 250000,
                        "gaps_us": {"n": 100, "p50": 250000, "p95": 255000, "p99": 260000, "max": 280000},
                        "slip_us": {"n": 101, "p50": 1000, "p95": 15000, "p99": 20000, "max": 25000},
                        "final_slip_us": 12000,
                        "overdue_replies": {"n": 101, "p50": 0, "p95": 0, "p99": 1, "max": 1}
                    }
                ],
                "save_reply_us": {"n": 64, "p50": 120000, "p95": 255000, "p99": 265000, "max": 300000},
                "save_checked_us": {"n": 64, "p50": 150000, "p95": 290000, "p99": 310000, "max": 340000}
            },
            "candidate": {
                "image": "sha256:cand0001",
                "container": "c-cand-1",
                "tw": tw,
                "game": server,
                "preparation_ms": 16,
                "boot_ms": 220,
                "ready_ms": 236,
                "shutdown_ms": 90,
                "memory_kib": {
                    "ready": {"RSS": 36000, "HWM": 38000},
                    "playing": {"RSS": 40000, "HWM": 42000}
                },
                "replies": [
                    {
                        "first_us": 250000,
                        "gaps_us": {"n": 100, "p50": 250000, "p95": 254000, "p99": 258000, "max": 270000},
                        "slip_us": {"n": 101, "p50": 800, "p95": 12000, "p99": 18000, "max": 22000},
                        "final_slip_us": 10000,
                        "overdue_replies": {"n": 101, "p50": 0, "p95": 0, "p99": 1, "max": 1}
                    }
                ],
                "save_reply_us": {"n": 64, "p50": 115000, "p95": 252000, "p99": 260000, "max": 290000},
                "save_checked_us": {"n": 64, "p50": 140000, "p95": 280000, "p99": 295000, "max": 320000}
            }
        },
        "recovery": {
            "seed": 1767180060,
            "reference": {
                "image": "sha256:ref0001",
                "container": "c-ref-2",
                "tw": tw,
                "game": "cpp-ref-hash",
                "preparation_ms": 35,
                "preparation_minus_clean_ms": 20,
                "boot_ms": 390,
                "ready_ms": 425,
                "shutdown_ms": 115,
                "memory_kib": {
                    "ready": {"RSS": 38000, "HWM": 40000},
                    "playing": {"RSS": 42500, "HWM": 44500}
                },
                "replies": [
                    {
                        "first_us": 250000,
                        "gaps_us": {"n": 100, "p50": 250000, "p95": 256000, "p99": 262000, "max": 285000},
                        "slip_us": {"n": 101, "p50": 1000, "p95": 16000, "p99": 21000, "max": 26000},
                        "final_slip_us": 13000,
                        "overdue_replies": {"n": 101, "p50": 0, "p95": 0, "p99": 1, "max": 1}
                    }
                ],
                "save_reply_us": {"n": 64, "p50": 122000, "p95": 258000, "p99": 268000, "max": 305000},
                "save_checked_us": {"n": 64, "p50": 152000, "p95": 292000, "p99": 312000, "max": 345000}
            },
            "candidate": {
                "image": "sha256:cand0001",
                "container": "c-cand-2",
                "tw": tw,
                "game": server,
                "preparation_ms": 38,
                "preparation_minus_clean_ms": 22,
                "boot_ms": 230,
                "ready_ms": 268,
                "shutdown_ms": 95,
                "memory_kib": {
                    "ready": {"RSS": 36500, "HWM": 38500},
                    "playing": {"RSS": 40500, "HWM": 42500}
                },
                "replies": [
                    {
                        "first_us": 250000,
                        "gaps_us": {"n": 100, "p50": 250000, "p95": 255000, "p99": 260000, "max": 275000},
                        "slip_us": {"n": 101, "p50": 900, "p95": 13000, "p99": 19000, "max": 23000},
                        "final_slip_us": 11000,
                        "overdue_replies": {"n": 101, "p50": 0, "p95": 0, "p99": 1, "max": 1}
                    }
                ],
                "save_reply_us": {"n": 64, "p50": 118000, "p95": 254000, "p99": 264000, "max": 295000},
                "save_checked_us": {"n": 64, "p50": 144000, "p95": 284000, "p99": 300000, "max": 325000}
            }
        }
    })
    .to_string()
}

/// Issue #24: reviewed timing budgets feed into the combined rehearsal verdict.
/// Demonstrates:
/// 1. a normal comparable reference-vs-candidate report passes,
/// 2. a deliberately slow candidate/sample fails the named metric,
/// 3. a missing report earns no performance credit,
/// 4. a report from a different candidate executable is rejected.
#[test]
fn timing_budgets_gate_rehearsal_verdict() {
    use conformance::evidence::timing;

    let budgets = timing::default_budgets().unwrap();
    let tw = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
    let srv = "sha256:2222222222222222222222222222222222222222222222222222222222222222";
    let base = synthetic_timing_json(tw, srv);

    // 1. Passing normal comparison.
    let (problems, summary) = timing::judge(Some(&base), &budgets, tw, srv);
    assert_eq!(problems, Vec::<String>::new(), "{summary}");
    assert!(summary.contains("clean.save_reply_p95_us"), "{summary}");

    // 2. Missing report earns no performance credit.
    let (missing, _) = timing::judge(None, &budgets, tw, srv);
    assert_eq!(missing.len(), 1);
    assert!(missing[0].contains("missing timing.json"), "{missing:?}");

    // 3. Deliberately slow candidate cases each fail their named metric.
    type Mutator = fn(&mut serde_json::Value);
    let slow_cases: &[(&str, Mutator)] = &[
        ("clean.save_reply_p95_us", |v| {
            v["clean"]["candidate"]["save_reply_us"]["p95"] = serde_json::json!(999_999);
        }),
        ("clean.boot_ms", |v| {
            v["clean"]["candidate"]["boot_ms"] = serde_json::json!(9_500);
        }),
        ("recovery.preparation_minus_clean_ms", |v| {
            v["recovery"]["candidate"]["preparation_minus_clean_ms"] = serde_json::json!(2_500);
        }),
        ("clean.overdue_replies_max", |v| {
            v["clean"]["candidate"]["replies"][0]["overdue_replies"]["max"] = serde_json::json!(8);
        }),
        ("clean.memory_playing_rss_kib", |v| {
            v["clean"]["candidate"]["memory_kib"]["playing"]["RSS"] = serde_json::json!(200_000);
        }),
    ];
    for &(expected_metric, mutate) in slow_cases {
        let mut val: serde_json::Value = serde_json::from_str(&base).unwrap();
        mutate(&mut val);
        let (bad, _) = timing::judge(Some(&val.to_string()), &budgets, tw, srv);
        assert!(
            bad.iter().any(|p| p.contains(expected_metric)),
            "expected {expected_metric} failure, got {bad:?}"
        );
    }

    // 4. Report bound to a different candidate binary is rejected.
    let other_srv = "sha256:3333333333333333333333333333333333333333333333333333333333333333";
    let (wrong_bin, _) = timing::judge(Some(&base), &budgets, tw, other_srv);
    assert!(
        wrong_bin
            .iter()
            .any(|p| p.contains("candidate.game") && p.contains("does not match")),
        "{wrong_bin:?}"
    );
}
