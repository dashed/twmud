//! What chance alone explains of how often an outcome came up.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

use conformance::asked::Asked;
use conformance::evidence::{Id, Kind, Need, On, Outcome, Ran};
use conformance::monsters::abilities::{CASES, available, choice};
use conformance::programs::shipped::{Code, Trial};
use conformance::properties::{self, ENOUGH, Property, fewest};
use conformance::{repo, scratch};
use ephyra::gens;

use crate::{cover, reaches};

/// How likely it is that less than `bar` of `cases` have an outcome which each has with `chance`.
fn less_than(bar: u64, cases: u64, chance: f64) -> f64 {
    let (hit, miss) = (chance.ln(), (1.0 - chance).ln());
    let mut ways = 0.0;
    let mut sum = 0.0;
    for k in 0..bar {
        sum += f64::exp(ways + k as f64 * hit + (cases - k) as f64 * miss);
        ways += ((cases - k) as f64 / (k + 1) as f64).ln();
    }
    sum
}

/// Inputs that give an outcome often enough fail once in 10,000 runs at most, and those that give it
/// half as often fail nearly always.
#[test]
fn chance_alone_fails_no_test() {
    for cases in [
        ENOUGH, 1_200, 1_800, 2_000, 4_000, 10_000, 12_000, 30_000, 60_000,
    ] {
        let by_chance = less_than(fewest(cases), cases, 0.01);
        assert!(by_chance < 1e-4, "{cases}: {by_chance}");
    }
    for cases in [12_000, 30_000, 60_000] {
        let noticed = less_than(fewest(cases), cases, 0.005);
        assert!(noticed > 0.95, "{cases}: {noticed}");
    }
    for cases in [1, 30, 250, 1_000] {
        assert_eq!(fewest(cases), 1);
    }
    // What failed on `main` on 2026-12-24, with 114 of 12,000: every other run would.
    assert!(less_than(120, 12_000, 0.01) > 0.4);
}

/// One case in a hundred has it, so that most runs of 25 do not.
#[test]
fn a_rare_outcome_is_waited_for() {
    let mut cases = 0;
    reaches(&["rare"], 25, gens::int(0..=99), |number: i32| {
        cases += 1;
        cover(number == 42, "rare");
    });
    assert!(cases >= 25);
}

#[test]
#[should_panic(expected = "never: 0 of 1000 cases")]
fn an_outcome_that_never_comes_up_is_missed() {
    let outcomes = ["always", "never"];
    reaches(&outcomes, 25, gens::int(0..=99), |number: i32| {
        cover(true, "always");
        cover(number > 99, "never");
    });
}

/// What a property leaves behind when somebody wants to know: this one, with these variables.
fn left_by(name: &str, environment: &[(&str, &str)]) -> Vec<Property> {
    let folder = scratch("properties");
    let log = folder.join(properties::LOG);
    assert_eq!(properties::folder(&folder), Ok(Vec::new()));
    let mut test = Command::new(std::env::current_exe().unwrap());
    test.args(["--exact", name])
        .env(Asked::PropertiesLog.name(), &log);
    let output = test.envs(environment.iter().copied()).output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("running 1 test"), "{said}");
    let left = properties::folder(&folder).unwrap();
    if environment.is_empty() {
        one_call_cannot_answer_for_another(&folder);
    }
    fs::remove_dir_all(folder).unwrap();
    left
}

/// Begin with a real request and result. Two tests can use one helper, and one
/// test can call it repeatedly. Even complete results have to answer the right call.
fn one_call_cannot_answer_for_another(folder: &Path) {
    let requests = folder.join(properties::REQUESTS);
    let results = folder.join(properties::LOG);
    let request = fs::read_to_string(&requests).unwrap();
    let result = fs::read_to_string(&results).unwrap();
    // Each line still ends in the genuine value. Losing an earlier key must
    // be an error even if the request and decoded result would agree.
    let reject = |file: &Path, text: &str, changed: String, why: &str| {
        assert_ne!(text, changed);
        fs::write(file, changed).unwrap();
        let problem = properties::folder(folder).expect_err(why);
        assert!(problem.contains("repeated JSON field"), "{problem}");
        fs::write(file, text).unwrap();
    };
    reject(
        &requests,
        &request,
        request.replacen('{', r#"{"\u0063all":4,"#, 1),
        "two call numbers",
    );
    reject(
        &results,
        &result,
        result.replacen('{', r#"{"ran":0,"#, 1),
        "two result counts",
    );
    let row: serde_json::Value = serde_json::from_str(&request).unwrap();
    let first = &row["outcomes"][0];
    let wrong = format!(r#""outcomes":{{{first}:2000,"#);
    reject(
        &results,
        &result,
        result.replacen(r#""outcomes":{"#, &wrong, 1),
        "two outcome counts",
    );
    let second = |text: &str| {
        let mut row: serde_json::Value = serde_json::from_str(text).unwrap();
        row["call"] = 1.into();
        format!("{row}\n")
    };
    let both = format!("{request}{}", second(&request));
    fs::write(&requests, &both).unwrap();
    let problem = || properties::folder(folder).unwrap_err();
    assert!(problem().contains("no result for"));
    fs::write(&results, result.repeat(2)).unwrap();
    assert!(problem().contains("no request left"));
    fs::write(&results, format!("{}{result}", second(&result))).unwrap();
    assert_eq!(properties::folder(folder).unwrap().len(), 2);

    for (field, different) in [
        ("test", serde_json::json!("another::test")),
        ("at", serde_json::json!("here:2")),
        ("asked", serde_json::json!(1)),
        ("outcomes", serde_json::json!({})),
    ] {
        let mut row: serde_json::Value = serde_json::from_str(&second(&result)).unwrap();
        row[field] = different;
        fs::write(&results, format!("{result}{row}\n")).unwrap();
        assert!(problem().contains("does not match"), "ignored {field}");
    }
    fs::write(&requests, second(&request)).unwrap();
    fs::write(&results, second(&result)).unwrap();
    assert!(problem().contains("call number is missing"));
    fs::write(&requests, request.repeat(2)).unwrap();
    assert!(problem().contains("repeated request"));
    fs::write(&requests, request.trim()).unwrap();
    assert!(problem().contains("breaks off"));
    fs::remove_file(requests).unwrap();
    assert!(problem().contains("no request left"));
}

/// Fewer cases than the source asks for, or one of another run, pass like all of them. What the property
/// leaves says so, and that is refused; so is one that leaves nothing, or that nobody asks for.
#[test]
fn a_property_says_what_it_did() {
    const NAME: &str = "chance::a_rare_outcome_is_waited_for";
    let places = properties::places(repo(), "conformance/tests/suite").unwrap();

    let ran = left_by(NAME, &[]);
    let [property] = &ran[..] else {
        panic!("not one line: {ran:?}")
    };
    assert_eq!((property.test.as_str(), property.asked), (NAME, 25));
    assert!(property.ran >= 25 && !property.replay && !property.seeds.is_empty());
    assert!(property.outcomes["rare"] >= 1 && property.took.as_nanos() > 0);
    assert!(places.contains(&property.at), "{}", property.at);
    let on = |system, places: &BTreeSet<String>, ran: &[Property]| {
        properties::judge(places, &[(system, ran.to_vec())], &[]).0
    };
    let only = BTreeSet::from([property.at.clone()]);
    let judge = |ran: &[Property]| on(On::Linux, &only, ran);
    assert_eq!(judge(&ran), [""; 0]);

    // All the others are missed, and no place is known by another name than Rust has for it. A Mac does
    // not run all of them, and its lines are none for Linux.
    let missed = on(On::Linux, &places, &ran);
    assert_eq!(missed.len(), places.len() - 1);
    let says = |problem: &String| problem.contains("no line says");
    assert!(missed.iter().all(says), "{missed:?}");
    assert_eq!(on(On::Macos, &places, &ran), [""; 0]);
    let both = [(On::Linux, Vec::new()), (On::Macos, ran.clone())];
    let (missed, report) = properties::judge(&only, &both, &[]);
    let why = format!("{}: no line says that this property ran", property.at);
    assert_eq!(missed, [format!("on linux: {why}")]);
    assert!(report.contains(&format!("- {why}\n")), "{report}");
    assert!(report.contains("on macos: 1 properties at 1 of the 1 places"));
    let unknown = on(On::Macos, &BTreeSet::new(), &ran);
    assert!(unknown[0].contains("the source has none there"));

    // A shared test passed, but where is its generated work on the Mac? A different caller
    // of the same helper or a record without the requested outcome cannot replace it.
    let need = Need {
        capability: "evidence".into(),
        kind: Kind::Live,
        id: Id {
            source: "suite".into(),
            name: NAME.into(),
        },
        outcome: "ok".into(),
        on: On::Any,
    };
    let paired = |mac, need: Need| {
        let both = [(On::Linux, ran.clone()), (On::Macos, mac)];
        properties::judge(&only, &both, &[need]).0
    };
    assert!(paired(ran.clone(), need.clone()).is_empty());
    let absent = paired(Vec::new(), need.clone());
    assert_eq!(absent.len(), 1);
    assert!(absent[0].starts_with("on macos:") && absent[0].contains(NAME));
    let mut other = property.clone();
    other.test = "another::test".into();
    assert_eq!(paired(vec![other], need.clone()), absent);
    let mut incomplete = property.clone();
    // A check with no named outcomes must stop after the first round.
    // The real run above may have needed more, depending on its seed.
    incomplete.outcomes.clear();
    incomplete.ran = incomplete.asked;
    incomplete.seeds.truncate(1);
    assert_eq!(paired(vec![incomplete.clone()], need.clone()), absent);
    incomplete.ran *= 2;
    incomplete.seeds = vec![2, 3];
    assert!(judge(&[incomplete])[0].contains("more attempts"));
    let local = Need {
        on: On::Linux,
        ..need
    };
    assert!(paired(Vec::new(), local).is_empty());

    // A second record for one monster skill cannot stand in for another, even with
    // the same requested outcomes, and even when only one system supplied records.
    let all = conformance::evidence::needs(include_str!("../../evidence.tsv")).unwrap();
    let mut records = Vec::new();
    for what in available() {
        let mut row = property.clone();
        row.test = "?".into();
        (row.asked, row.ran) = (CASES, CASES);
        row.seeds = vec![records.len() as u64];
        row.outcomes.insert(choice(what), CASES);
        records.push(row);
    }
    let skills =
        |host, records: &[Property]| properties::judge(&only, &[(host, records.to_vec())], &all).0;
    let first = choice(available()[0]);
    for host in [On::Linux, On::Macos] {
        assert!(skills(host, &records).is_empty());
        let mut fewer = records.clone();
        fewer[0] = records[1].clone();
        fewer[0].seeds = records[0].seeds.clone();
        let missing = skills(host, &fewer);
        assert!(matches!(missing.as_slice(), [problem] if problem.contains(&first)));
        let mut short = records.clone();
        short[0].outcomes.insert(first.clone(), CASES - 1);
        assert_eq!(skills(host, &short), missing);
    }
    let read = properties::read(&format!("{}\n", records[0])).unwrap();
    assert_eq!(read[0].test, first);

    registrations(&all);
    spell_comparisons();
    fixed_comparisons();
    program_comparisons();
    skill_comparisons();
    property_job(property);
    adaptive_comparisons();

    // A replay token needs its seed, and no outcome can occur in more cases than ran.
    let mut broken = property.clone();
    broken.seeds.clear();
    assert!(matches!(judge(&[broken]).as_slice(), [problem] if problem.contains("no seed")));
    let mut empty = property.clone();
    (empty.asked, empty.ran) = (0, 0);
    assert!(
        matches!(judge(&[empty]).as_slice(), [problem] if problem.contains("no cases requested"))
    );
    let mut too_many = property.clone();
    too_many.outcomes.insert("rare".into(), property.ran + 1);
    assert!(
        matches!(judge(&[too_many]).as_slice(), [problem] if problem.contains("more cases than ran"))
    );

    let mut repeated = property.clone();
    repeated.ran = 50;
    repeated.seeds = vec![4, 4];
    assert!(judge(&[repeated])[0].contains("repeated seed"));
    let mut partial = property.clone();
    partial.ran = 26;
    partial.seeds = vec![4, 5];
    assert!(judge(&[partial])[0].contains("wrong number of cases"));
    let mut over = property.clone();
    over.asked = u64::MAX;
    over.ran = u64::MAX;
    over.seeds = vec![4, 5];
    assert!(judge(&[over])[0].contains("wrong number of cases"));
    let mut extra = property.clone();
    extra.asked = ENOUGH;
    extra.ran = ENOUGH * 2;
    extra.seeds = vec![4, 5];
    assert!(judge(&[extra])[0].contains("more attempts"));
    let mut never = property.clone();
    never.outcomes.insert("rare".into(), 0);
    assert!(judge(&[never])[0].contains("rare in 0 cases"));
    let mut scarce = property.clone();
    scarce.asked = 30_000;
    scarce.ran = scarce.asked;
    scarce.seeds = vec![4];
    scarce
        .outcomes
        .insert("rare".into(), fewest(scarce.ran) - 1);
    assert!(judge(&[scarce])[0].contains("rare in "));

    // What came up seldom, but often enough, is named, and is no problem.
    let mut seldom = property.clone();
    seldom.seeds = vec![7];
    seldom.test = "another::test".into();
    (seldom.asked, seldom.ran) = (1000, 1000);
    let outcomes = [("once", 1), ("in 19", 19), ("in 20", 20), ("in 3", 3)];
    seldom.outcomes = outcomes
        .map(|(name, times)| (name.to_owned(), times))
        .into();
    let (wrong, report) = properties::judge(&only, &[(On::Linux, vec![seldom.clone()])], &[]);
    assert_eq!(wrong, [""; 0]);
    let first = "3 outcomes came up in less than 2 % of their cases, the rarest in 0.10 %: once<";
    assert!(report.contains(first), "{report}");
    let named = report.lines().filter(|line| line.starts_with("- "));
    let named: Vec<_> = named.collect();
    let expected = [("0.10", "once"), ("0.30", "in 3"), ("1.90", "in 19")];
    let expected = expected.map(|(share, name)| format!("- {share} % another::test: {name}"));
    assert_eq!(named, expected);
    // Those of these tests are rare on purpose.
    seldom.test = NAME.into();
    let (_, report) = properties::judge(&only, &[(On::Linux, vec![seldom])], &[]);
    assert!(!report.contains("outcomes came up"), "{report}");

    let deliberate = left_by("chance::an_outcome_that_never_comes_up_is_missed", &[]);
    let here = BTreeSet::from([deliberate[0].at.clone()]);
    assert!(on(On::Linux, &here, &deliberate).is_empty());
    let mut false_failure = deliberate[0].clone();
    false_failure.outcomes.insert("never".into(), 1);
    assert!(on(On::Linux, &here, &[false_failure])[0].contains("deliberate failure"));

    let point = format!("{}:3", property.seeds[0]);
    let again = left_by(NAME, &[("EPHYRA_REPLAY", &point)]);
    assert!(judge(&again)[0].contains("done again"), "{again:?}");
    const MANY: &str = "telnet::arbitrary_bytes_are_safe";
    let few = left_by(MANY, &[("EPHYRA_TESTS", "50")]);
    let of_it = BTreeSet::from([few[0].at.clone()]);
    let why = format!("{MANY}: 50 cases, and it asks for 30000");
    let wrong = on(On::Macos, &of_it, &few);
    assert!(wrong[0].ends_with(&why), "{wrong:?}");
    let stopped = left_by(MANY, &[("EPHYRA_BUDGET_MS", "0")]);
    let wrong = on(On::Linux, &of_it, &stopped);
    assert!(wrong[0].contains("it asks for 30000"), "{stopped:?}");

    for (text, why) in [
        (property.to_string(), "breaks off"),
        ("{\"at\": \"here\"}\n".into(), "no property"),
        (format!("{property}\n[]\n"), "no property"),
    ] {
        assert!(properties::read(&text).unwrap_err().contains(why));
    }
}

/// Synthetic results go only to the same reader as the actual comparisons.
fn completed(tests: &[&str]) -> Ran {
    tests
        .iter()
        .map(|&test| {
            let item = Id {
                source: "suite".into(),
                name: test.into(),
            };
            (item, Outcome::As("ok".into()))
        })
        .collect()
}

fn spell_comparisons() {
    use properties::magic::{ITEM, TYPED};

    let mut rows = Vec::new();
    for plan in [TYPED, ITEM] {
        let cases = plan.cases;
        let mut outcomes = serde_json::Map::new();
        for name in plan.labels() {
            outcomes.insert(name.into(), cases.into());
        }
        let call = rows.len();
        let row = serde_json::json!({
            "at": "conformance/tests/suite/magic.rs:1", "test": plan.test, "call": call,
            "asked": cases, "ran": cases, "seeds": [call], "seconds": 1.0,
            "replay": false, "outcomes": outcomes,
        });
        rows.extend(properties::read(&format!("{row}\n")).unwrap());
    }
    let both = completed(&[TYPED.test, ITEM.test]);
    let judge = |rows: &[Property]| properties::scenarios(rows, &both);
    judge(&rows).unwrap();
    judge(&rows[1..]).expect_err("lost the typed spell");
    judge(&rows[..1]).expect_err("lost the item spell");
    judge(&[]).expect_err("lost both spell comparisons");
    properties::scenarios(&rows[..1], &completed(&[TYPED.test])).unwrap();
    properties::scenarios(&rows, &completed(&[ITEM.test])).expect_err("moved to another job");

    let mut changed = rows.clone();
    changed[0].asked = ITEM.cases;
    judge(&changed).expect_err("asked for too few casts");
    changed[0] = rows[0].clone();
    changed[0].outcomes.remove("dies of it").unwrap();
    judge(&changed).expect_err("dropped a required spell outcome");
    rows.push(another(&rows[1], rows.len()));
    judge(&rows).expect_err("counted an item comparison twice");
}

/// A fresh call number and seed must not disguise an extra comparison.
fn another(row: &Property, call: usize) -> Property {
    let mut extra: serde_json::Value = serde_json::from_str(&row.to_string()).unwrap();
    extra["call"] = call.into();
    extra["seeds"] = serde_json::json!([call]);
    properties::read(&format!("{extra}\n"))
        .unwrap()
        .pop()
        .unwrap()
}

/// The calls of a shared helper can land in different jobs. Each successful
/// caller must have its own full comparison in the job which reported it.
fn fixed_comparisons() {
    for plan in properties::fixed() {
        let test = plan.test;
        let cases = plan.cases;
        let mut outcomes = serde_json::Map::new();
        for label in plan.labels {
            assert!(outcomes.insert(label.into(), cases.into()).is_none());
        }
        let row = serde_json::json!({
            "at": format!("conformance/tests/suite/{}:1", plan.file),
            "test": test, "call": 0, "asked": cases, "ran": cases, "seconds": 1.0,
            "seeds": [1], "replay": false, "outcomes": outcomes,
        });
        let mut rows = properties::read(&format!("{row}\n")).unwrap();
        let ran = completed(&[test]);
        let judge = |rows: &[Property]| properties::scenarios(rows, &ran);
        judge(&rows).unwrap();
        judge(&[]).expect_err(test);
        rows[0].asked -= 1;
        judge(&rows).expect_err(test);
        rows[0].asked = cases;
        let (_, count) = rows[0].outcomes.pop_first().unwrap();
        judge(&rows).expect_err(test);
        rows[0].outcomes.insert("a different reply".into(), count);
        judge(&rows).expect_err(test);
    }
}

fn registrations(all: &[Need]) {
    use conformance::programs::shipped::{FLAGS, TEST, WORLD};
    use properties::magic::TYPED;

    properties::registered(all).unwrap();
    let with = |test: &str, change: fn(&mut Need)| {
        let mut list = all.to_vec();
        let need = list
            .iter_mut()
            .find(|n| n.id.source == "suite" && n.id.name == test)
            .unwrap();
        change(need);
        properties::registered(&list)
    };
    with(WORLD, |n| n.on = On::Linux).expect_err("lost the original world");
    with(TEST, |n| n.on = On::Any).unwrap();
    with(TEST, |n| n.on = On::Macos).expect_err("lost the Linux programs");
    with(FLAGS, |n| n.id.name.push('x')).expect_err("lost the flag game");
    with(TYPED.test, |n| n.on = On::Linux).expect_err("lost the Mac spells");
    with(TYPED.test, |n| n.capability = "commands".into()).expect_err("wrong capability");
    with(TYPED.test, |n| n.kind = Kind::Trace).expect_err("unearned trace");
}

/// Check the plan against the actual definitions. Using that same plan to
/// drive and read the cases alone would let an omitted owner go unnoticed.
fn all_triggers(trials: &[(Trial, Code<'_>)]) {
    use conformance::programs::play::Owner;
    use conformance::programs::shipped::started;
    use game::world::template::Script;

    let texts = &conformance::world::shipped().programs;
    let mut next = trials.iter();
    let mut check = |owner, number, script: &Script| {
        for trigger in &script.functions {
            if !started(trigger) {
                let name = &trigger.name;
                assert!(
                    !conformance::program_list::new_trigger(name.as_bytes()),
                    "missing inventory trigger {name} of {owner:?} {number}"
                );
                continue;
            }
            let Some((trial, Code::New(source, function))) = next.next() else {
                panic!("missing trigger of {owner:?} {number}");
            };
            assert_eq!(trial.owner, (owner, number), "wrong owner");
            assert!(std::ptr::eq(*source, script) && std::ptr::eq(*function, trigger));
        }
    };
    for (n, script) in &texts.monsters {
        check(Owner::Mob, i64::from(n.0), script);
    }
    for (n, script) in &texts.items {
        check(Owner::Object, i64::from(n.0), script);
    }
    for (n, script) in &texts.rooms {
        check(Owner::Room, n.0, script);
    }
    for (n, script) in &texts.zones {
        check(Owner::Zone, i64::from(n.0), script);
    }
    for (n, list) in &texts.old {
        for program in list {
            let Some((trial, Code::Old(source))) = next.next() else {
                panic!("missing old trigger of {n:?}");
            };
            assert_eq!(trial.owner, (Owner::Mob, i64::from(n.0)), "wrong owner");
            assert!(std::ptr::eq(*source, program));
        }
    }
    assert!(next.next().is_none(), "extra shipped trigger");
}

/// One record from the right site cannot answer for another trigger.
/// Use different request numbers and seeds, and let results arrive backwards.
fn program_comparisons() {
    use conformance::programs::host::Reached;
    use conformance::programs::shipped::{self, CASES, TEST};
    use properties::Reply;

    let ran = completed(&[TEST]);
    let judge = |rows: &[Property]| properties::scenarios(rows, &ran);
    let mut rows = Vec::new();
    let mut search = None;
    let mut silent = None;
    let flags = shipped::flag_zone();
    let trials = shipped::trials(&conformance::world::shipped().programs);
    all_triggers(&trials);
    for (trial, _) in trials {
        if trial.by_hand(flags) {
            continue;
        }
        let limit = if trial.quiet() {
            silent = Some(rows.len());
            trial.limit()
        } else if search.is_none() {
            search = Some(rows.len());
            2
        } else {
            1
        };
        for number in 1..=limit {
            let call = rows.len();
            let label = trial.label(number);
            let acts = !trial.quiet() && number == limit;
            let row = serde_json::json!({
                "at": "conformance/tests/suite/programs/generated.rs:1",
                "test": TEST, "call": call, "asked": CASES, "ran": CASES, "seconds": 1.0,
                "seeds": [call], "replay": false, "outcomes": {(label): CASES},
                "actions": [false, acts],
            });
            rows.extend(properties::read(&format!("{row}\n")).unwrap());
        }
    }
    judge(&rows).unwrap();
    let again = properties::read(&format!("{}\n", rows[0])).unwrap();
    assert_eq!(again, rows[..1]);
    judge(&rows[..1]).expect_err("one attempt stood for all shipped programs");
    let start = search.unwrap();
    let end = start + 1;
    // A complaint alone is silent. A call, a message or a write counts
    // even on the second scene, after the first one did nothing.
    let mut replies = rows[end].clone();
    for action in [
        Reached {
            calls: 1,
            ..Reached::default()
        },
        Reached {
            said: vec![b"hello".to_vec()],
            ..Reached::default()
        },
        Reached {
            changes: 1,
            ..Reached::default()
        },
    ] {
        replies.actions.clear();
        replies.record(Reply::Trigger(Reached {
            complaints: vec![1],
            ..Reached::default()
        }));
        replies.record(Reply::Trigger(action));
        assert_eq!(replies.actions, [false, true], "typed trigger replies");
    }
    rows[end].actions = vec![true];
    judge(&rows).expect_err("lost one case after the first acted");
    rows[end].actions = vec![false, true];
    rows[start].actions[0] = true;
    judge(&rows).expect_err("kept trying after an action");
    rows[start].actions[0] = false;
    rows[end].actions[1] = false;
    judge(&rows).expect_err("lost the terminal action");
    rows[end].actions[1] = true;
    let silent = silent.unwrap();
    rows[silent].actions[0] = true;
    judge(&rows).expect_err("a silent program acted");
    rows[silent].actions[0] = false;
    let first = rows[start].outcomes.clone();
    let second = rows[end].outcomes.clone();
    rows[start].outcomes = second.clone();
    judge(&rows).expect_err("repeated a completed attempt");
    rows[end].outcomes = first.clone();
    judge(&rows).expect_err("attempts in the wrong order");
    rows[start].outcomes = first;
    rows[end].outcomes = second;
    rows[end].actions = vec![true, false];
    rows.reverse();
    judge(&rows).expect("results may arrive backwards");
    rows.push(another(&rows[0], rows.len()));
    judge(&rows).expect_err("an extra trial after the last trigger");
}

/// The two skill tests need their own choices. Within one comparison the
/// marker records the skill and the remaining labels say what was required.
fn skill_comparisons() {
    use properties::skills::{FIGHT, PEACE, choices, expected};

    let (peace, fight) = choices();
    let split = peace.len();
    let mut rows = Vec::new();
    for skill in peace.into_iter().chain(fight) {
        let call = rows.len();
        let name = choice(skill);
        let mut outcomes = serde_json::Map::new();
        outcomes.insert(name.clone(), CASES.into());
        for &label in expected(skill) {
            outcomes.insert(label.into(), CASES.into());
        }
        let row = serde_json::json!({
            "at": "conformance/tests/suite/abilities/doing.rs:1", "test": name, "call": call,
            "asked": CASES, "ran": CASES, "seeds": [call], "seconds": 1.0,
            "replay": false, "outcomes": outcomes,
        });
        rows.extend(properties::read(&format!("{row}\n")).unwrap());
    }
    let judge = |rows: &[Property], tests: &[&str]| properties::scenarios(rows, &completed(tests));
    judge(&rows[..split], &[PEACE]).unwrap();
    judge(&rows[split..], &[FIGHT]).unwrap();
    judge(&rows[..split], &[FIGHT]).expect_err("wrong worker group");
    let both = [PEACE, FIGHT];
    rows.reverse();
    judge(&rows, &both).unwrap();
    judge(&rows[1..], &both).expect_err("lost a skill");
    rows.push(another(&rows[0], rows.len()));
    judge(&rows, &both).expect_err("compared the same skill twice");
    rows.pop().unwrap();
    let row = rows.iter_mut().find(|row| row.outcomes.len() > 1).unwrap();
    let marker = &row.test;
    row.outcomes.retain(|name, _| name == marker);
    judge(&rows, &both).expect_err("lost a skill response");
}

/// The line is genuine. A different test in this same job cannot claim it.
fn property_job(row: &Property) {
    let rows = std::slice::from_ref(row);
    let this = completed(&[&row.test]);
    properties::scenarios(rows, &this).unwrap();
    let other = completed(&["chance::chance_alone_fails_no_test"]);
    properties::scenarios(rows, &other).expect_err("property in another job");
    let mut skipped = this;
    skipped[0].1 = Outcome::Ignored("not on this machine".into());
    properties::scenarios(rows, &skipped).expect_err("an ignored comparison");
}

/// One host may finish in one round while the other needs several. A
/// valid final round is still insufficient if an earlier one is missing.
fn adaptive_comparisons() {
    use properties::search::{MORE, STORMS, ids, initial, label};

    let test = "spells::families::storms";
    let at = "conformance/tests/suite/seldom.rs:1";
    let ran = completed(&[test]);
    let judge = |rows: &[Property]| properties::scenarios(rows, &ran);
    let all = ids(&STORMS.spells());
    let round = |number: usize, of: &[u16], left: &[u16]| {
        let cases = if number == 1 { initial(of.len()) } else { MORE };
        let mark = label(STORMS.name, number, of);
        let row = serde_json::json!({
            "at": at, "test": test, "call": number - 1, "asked": cases, "ran": cases,
            "seconds": 1.0, "seeds": [number - 1], "replay": false,
            "outcomes": {(mark): cases}, "remaining": left,
        });
        properties::read(&format!("{row}\n"))
            .unwrap()
            .pop()
            .unwrap()
    };
    let once = [round(1, &all, &[])];
    let still = &all[1..];
    let last = &all[2..];
    let three = [
        round(1, &all, still),
        round(2, still, last),
        round(3, last, &[]),
    ];
    judge(&once).unwrap();
    judge(&three).unwrap();
    let mut reversed = three.clone();
    reversed.reverse();
    judge(&reversed).unwrap();
    let places = BTreeSet::from([at.to_owned()]);
    let both = [(On::Linux, three.to_vec()), (On::Macos, once.to_vec())];
    let (issues, _) = properties::judge(&places, &both, &[]);
    assert!(issues.is_empty(), "{issues:?}");

    judge(&three[..1]).expect_err("unfinished search");
    let gap = [three[0].clone(), another(&three[2], 1)];
    judge(&gap).expect_err("lost the middle round");
    let mut changed = three.clone();
    changed[1] = round(2, &all[..2], last);
    judge(&changed).expect_err("same count but another target");
    let mut missing = once.clone();
    missing[0].remaining = None;
    judge(&missing).expect_err("no last reply");
    let mut too_many = three.clone();
    too_many[0].remaining = Some(Vec::new());
    judge(&too_many).expect_err("continued after the last reply");
    let mut wrong = three.clone();
    wrong[1] = round(2, still, &all[..1]);
    wrong[2] = round(3, &all[..1], &[]);
    judge(&wrong).expect_err("an answered skill returned");
}
