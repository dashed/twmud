//! Which copy of a character counts: the real server does what spec/character.spock says.
//!
//! The steps come from that model, and src/bin/character-driver.rs takes them on the real
//! server. First the shortest way into each fault that the model knows, of the server before
//! patch 0076 and of that patch without one of its parts. Then steps that spock chooses.

use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use crate::side_by_side;
use conformance::compile::{self, Build};
use conformance::playable::{PASSWORD, character, named};
use conformance::repo;
use conformance::save::{Object, Save};
use conformance::server::{World, tail};
use ephyra::Source;
use serde_json::{Value, json};
use spock_trace::{Spec, Trace};

const FILE: &str = "spec/character.spock";
const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/character.spock");
const DRIVER: &str = env!("CARGO_BIN_EXE_character-driver");
/// Each has a server of its own.
const AT_ONCE: usize = 4;
const SEEDS: usize = 12;

/// Run spock on the model, and return the JSON on its standard output.
fn spock(args: &[&str]) -> String {
    let output = Command::new("spock")
        .current_dir(repo())
        .args(args)
        .output()
        .expect("run spock, version 0.18: these tests need it on the PATH");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!text.is_empty(), "spock {args:?} says nothing:\n{said}");
    // Shown when the test fails: why a driver ended early stands only here.
    println!("{said}");
    text
}

/// A model with a fault, and the shortest way there.
struct Fault {
    model: String,
    steps: Vec<(String, Vec<Value>)>,
}

fn faults() -> Vec<Fault> {
    let mut faults = Vec::new();
    for line in spock(&["check", FILE, "--no-cache", "--json"]).lines() {
        let report: Value = serde_json::from_str(line).unwrap();
        assert_eq!(report["passed"], true, "{report:#}");
        if report["expected"] == "ok" {
            continue;
        }
        let trace = report["trace"].as_array().unwrap();
        assert_eq!(
            trace[0]["state"]["account"]["Some"]["password"], "rose",
            "the driver's character starts with that password"
        );
        let steps = trace[1..].iter().map(|step| {
            let action = step["action"].as_str().unwrap().to_string();
            (action, step["args"].as_array().unwrap().clone())
        });
        faults.push(Fault {
            model: report["model"].as_str().unwrap().to_string(),
            steps: steps.collect(),
        });
    }
    faults
}

/// Take the steps on a new server. Returns what it did, without the steps that it refused, and
/// the number of those.
fn replay(steps: &[(String, Vec<Value>)]) -> (Trace, usize) {
    let mut driver = Command::new(DRIVER)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = driver.stdin.take().unwrap();
    let mut answers = BufReader::new(driver.stdout.take().unwrap()).lines();
    let mut ask = |request: Value| -> Value {
        writeln!(input, "{request}").unwrap();
        let answer = answers.next().expect("an answer from the driver").unwrap();
        serde_json::from_str(&answer).unwrap()
    };
    let trace = Trace::new();
    trace.init(&ask(json!({"op": "reset"}))["state"]);
    let mut refused = 0;
    for (action, args) in steps {
        let answer = ask(json!({"op": "step", "action": action, "args": args}));
        match answer["outcome"].as_str().unwrap() {
            "took" => trace.step(action, args, &answer["state"]),
            "refused" => refused += 1,
            other => panic!("{action}: {other}"),
        }
    }
    drop(input);
    assert!(driver.wait().unwrap().success());
    (trace, refused)
}

/// Whoever goes this way gets into none of the faults. The model with the fault does not agree
/// with what the server did, so this test sees each of them.
#[test]
fn no_known_way_leads_to_an_old_copy() {
    compile::server(Build::Normal); // once, and not by each driver
    let faults = faults();
    assert!(faults.len() >= 15, "only {} faults", faults.len());
    let jobs: Vec<Box<dyn FnOnce() -> Vec<String> + Send + '_>> = faults
        .chunks(faults.len().div_ceil(AT_ONCE))
        .map(|some| Box::new(move || some.iter().filter_map(wrong).collect()) as Box<_>)
        .collect();
    let wrong: Vec<String> = side_by_side(jobs).into_iter().flatten().collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// What is wrong with what the server does on the way to this fault, if anything is.
fn wrong(fault: &Fault) -> Option<String> {
    let model = &fault.model;
    let (trace, refused) = replay(&fault.steps);
    if let Err(e) = Spec::new(SPEC, Some("driven")).check(&trace) {
        return Some(format!("{model}: the server went wrong:\n{e}"));
    }
    let agrees = Spec::new(SPEC, Some(model)).check(&trace).is_ok();
    (agrees && refused == 0).then(|| format!("{model}: no difference:\n{}", trace.text()))
}

/// Spock makes up what two connections, a god and another player do, and compares every step.
/// Every fifth step is one that the model has no place for, which the server must refuse too.
#[test]
fn the_server_does_what_the_spec_says() {
    compile::server(Build::Normal); // once, and not by each driver
    let each = SEEDS / AT_ONCE;
    let jobs: Vec<Box<dyn FnOnce() -> Value + Send>> = (0..AT_ONCE)
        .map(|i| Box::new(move || drive(i * each, each)) as Box<_>)
        .collect();
    let mut never: Option<BTreeSet<String>> = None;
    for report in side_by_side(jobs) {
        assert_eq!(
            report["actual"],
            "ok",
            "{}",
            report["detail"].as_str().unwrap_or_default()
        );
        assert_eq!(report["seeds_run"], each);
        let missing: BTreeSet<String> =
            serde_json::from_value(report["missing_actions"].clone()).unwrap();
        never = Some(match never {
            Some(before) => &before & &missing,
            None => missing,
        });
    }
    assert_eq!(never, Some(BTreeSet::new()), "steps that no seed took");
}

/// Play `seeds` seeds from `first` on, and return spock's report.
fn drive(first: usize, seeds: usize) -> Value {
    let text = spock(&[
        "test",
        FILE,
        "--test",
        "character_drive",
        "--json",
        "--seed-start",
        &first.to_string(),
        "--seeds",
        &seeds.to_string(),
        "--entry-bin",
        &format!("character-driver={DRIVER}"),
    ]);
    let report: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    report[0].clone()
}

/// What the model leaves out: a description from the menu, and the item and the price when an
/// auction ends. The buyer and the seller are both dead by then, and at the menu.
#[test]
fn what_somebody_gets_at_the_menu_is_saved() {
    const SELLER: &str = "propaseller";
    const BUYER: &str = "propabuyer";
    const GOD: &str = "propagod";
    let world = World::new("atmenu");
    for name in [SELLER, BUYER, GOD] {
        let mut save = named(character(&mut Source::new(3, 30)), name);
        save.flags = 0;
        save.channels = 0;
        save.affects.clear();
        save.objects.clear();
        save.level = [0; 16];
        save.level[2] = 20;
        save.max_level = save.level;
        save.points.gold = 0;
        save.points.bank = 0;
        if name == SELLER {
            save.objects = vec![Object {
                vnum: 8,
                type_flag: 5,
                wear_flags: 1,
                weight: 1,
                durability: 100,
                name: "dagger".into(),
                short: "a dagger".into(),
                description: "A dagger lies here.".into(),
                position: -1,
                ident: 1,
                ..Object::default()
            }];
        }
        if name == BUYER {
            save.points.gold = 1_000;
        }
        if name == GOD {
            save.trust = 9;
            save.god_info = [1, -1];
        }
        fs::write(world.save_path(name), save.encode()).unwrap();
    }
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, 20_000));
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    let [mut seller, mut buyer, mut god] = [SELLER, BUYER, GOD].map(|name| {
        let mut client = server.connect();
        client.log_in(name, PASSWORD);
        client.enter_game();
        client
    });

    seller.send("auction dagger 100");
    seller.expect("A new item has been received");
    buyer.send("auction bid 600");
    buyer.expect("A bid of");
    for (name, client) in [(BUYER, &mut buyer), (SELLER, &mut seller)] {
        god.send(format!("kill {name}"));
        client.expect("Pick one: ");
    }
    god.expect("Auction Concluded.");
    buyer.send("2");
    buyer.expect("Terminate with a '@'.");
    buyer.send("Somebody quiet.@");
    buyer.expect("Pick one: ");
    for client in [&mut buyer, &mut seller] {
        client.send("0");
        assert!(!client.is_open(std::time::Duration::from_secs(10)));
    }

    let load = |name| Save::decode(&fs::read(world.save_path(name)).unwrap()).unwrap();
    let (buyer, seller) = (load(BUYER), load(SELLER));
    let names = |save: &Save| -> Vec<String> {
        let name = |o: &Object| String::from_utf8_lossy(&o.name).into_owned();
        save.objects.iter().map(name).collect()
    };
    assert_eq!(names(&buyer), ["dagger"], "what the buyer has");
    assert_eq!(names(&seller), [""; 0], "what the seller has");
    assert_eq!((buyer.points.gold, buyer.points.bank), (0, 400));
    assert_eq!((seller.points.gold, seller.points.bank), (600, 0));
    assert_eq!(buyer.description, b"Somebody quiet.");
    server.stop();
    world.delete();
}
