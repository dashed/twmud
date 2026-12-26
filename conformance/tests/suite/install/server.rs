//! How the C++ server puts a save in the place of the last one (`install_save` in recept.c, compat/0240):
//! by the steps of `rules::install`, so the same model says it for both. Only the saves of experience are
//! not flushed.

use std::fs;

use serde_json::{Value, json};
use spock_trace::{CoverageSuite, Trace};

use conformance::compile::{self, Build};
use conformance::counts::{self, Counts, Who};
use conformance::fileops::{self, Fault};
use conformance::saved::Server;
use conformance::session::{Game, hex};

use super::spec;
use crate::save_trace::{SAVE, killed_at_the_end, recordings};

/// A quiet bend in a hallway, and a drunk who is no match for anybody.
const ROOM: u32 = 1531;
const DRUNK: u32 = 3064;
/// A long sword.
const SWORD: u32 = 3022;
/// In structs.h: one round of all fights.
const PULSE_VIOLENCE: usize = 12;

/// The operations of the server on a character's own files by the names of the spec, up to the deletion
/// of the character. What the test does in the place of `tw` is there too.
pub(super) fn trace(events: &[Value]) -> Trace {
    with_listing(events, None)
}

/// For one attempt, take the last value of live from what players see instead.
/// The recorder still says whether the new file is left over, also after a refused rename.
fn with_listing(events: &[Value], new: Option<bool>) -> Trace {
    let trace = Trace::new();
    let mut known: Vec<(Value, usize)> = Vec::new();
    let mut count = 0;
    trace.init(json!({"live": 0, "fresh": 0}));
    let first = &events[0]["files"]["live"];
    if !first.is_null() {
        // The save that the test has put there counts as one that went well.
        count = 1;
        known.push((first.clone(), count));
        for step in ["open", "flush", "swapped", "flush_folder"] {
            trace.step(step, (), json!({}));
        }
    }
    let mut started = true;
    for (at, (before, event)) in events.iter().zip(&events[1..]).enumerate() {
        let from = event["a"].as_str().unwrap_or_default();
        let ok = event["ok"] != json!(false);
        let of_the_file = from.ends_with(".tmp");
        let action = match event["op"].as_str().unwrap() {
            // The copy of a god's is another file, with a name of its own.
            _ if from.contains("gods.d/") => continue,
            "open" => {
                count += 1;
                "open"
            }
            "flush" if !ok => "fail",
            // A save has two, and only after the last one it is whole. The model does not look at that.
            "flush" => {
                known.push((event["files"]["tmp"].clone(), count));
                continue;
            }
            "fsync" if of_the_file => ["fail", "flush"][usize::from(ok)],
            "fsync" => ["flush_folder_fails", "flush_folder"][usize::from(ok)],
            "rename" => ["swap_fails", "swapped"][usize::from(ok)],
            "kill" => {
                started = false;
                "kill"
            }
            "recovery" | "cleanup" | "restart" => {
                if !started {
                    trace.step("start", (), json!({}));
                    started = true;
                }
                if event["files"]["tmp"] == before["files"]["tmp"] {
                    continue;
                }
                "clear"
            }
            "unlink" if !ok => continue,
            "unlink" if of_the_file => "clear",
            "unlink" => break,
            "login" => continue,
            op => panic!("no step for {op}"),
        };
        let file = |file: &Value| {
            let is_it = known.iter().find(|(known, _)| known == file);
            // What is not known yet is being written, or was when the server ended.
            is_it.map_or(if file.is_null() { 0 } else { count }, |(_, n)| *n)
        };
        let files = &event["files"];
        let mut live = file(&files["live"]);
        if at + 2 == events.len()
            && let Some(new) = new
        {
            live = usize::from(!first.is_null()) + usize::from(new);
        }
        let state = json!({"live": live, "fresh": file(&files["tmp"])});
        trace.step(action, (), state);
    }
    trace
}

/// The recordings of tests/suite/save_trace.rs against the model of the Rust writer and of `tw`. A crash
/// is not in it, and neither is a save that was cut off.
#[test]
fn the_server_saves_by_the_same_steps() {
    let mut suite = CoverageSuite::new();
    for (events, _) in recordings() {
        if events[0].get("labels").is_some() || events.iter().any(|event| event["op"] == "panic") {
            continue;
        }
        let trace = trace(events);
        let matched = spec("trace_install").check(&trace);
        suite.record(&matched.unwrap_or_else(|e| panic!("{e}\n{}", trace.text())));
    }
    let missing = suite.missing_actions().join(" ");
    for step in [
        "clear",
        "open",
        "flush",
        "fail",
        "swapped",
        "swap_fails",
        "flush_folder",
        "flush_folder_fails",
        "kill",
        "start",
    ] {
        let step = format!("::{step}");
        assert!(!missing.split(' ').any(|m| m.ends_with(&step)), "{missing}");
    }
}

/// The copy of a god's save and a crash save come into their places by the same operations, each on the
/// file or the folder that is meant. The model has neither of the two.
#[test]
fn copies_and_crash_saves_are_made_by_the_same_steps() {
    let made = |folder: &str, steps: &[&str]| {
        let mut whole = 0;
        for (events, _) in recordings() {
            let mut done = Vec::new();
            // What `tw` does with these files is not looked at.
            let mut is_server = true;
            for event in events {
                let op = event["op"].as_str().unwrap();
                let of = event["a"].as_str().unwrap_or_default();
                match op {
                    "kill" | "recovery" | "cleanup" | "restart" | "start" => {
                        is_server = !matches!(op, "kill" | "recovery");
                        done.clear();
                    }
                    _ if is_server && of.contains(folder) => {
                        let what = [" folder", ""][usize::from(of.ends_with(".tmp"))];
                        done.push(format!("{op}{what}"));
                        assert_eq!(done, steps[..done.len()], "{event}");
                        if done.len() == steps.len() {
                            whole += 1;
                            done.clear();
                        }
                    }
                    _ => {}
                }
            }
        }
        whole
    };
    let copy = ["unlink", "open", "flush", "fsync", "rename", "fsync folder"];
    assert!(made("gods.d/", &copy) > 5);
    // The first flush is in `write_player`.
    let save = [&copy[..2], &["flush"], &copy[2..]].concat();
    assert!(made("panic.d", &save) > 1);
}

/// The step at which the model refuses it.
fn refused(events: &[Value]) -> String {
    let trace = trace(events);
    let rejected = spec("trace_install").assert_diverges(&trace);
    let line = trace
        .text()
        .lines()
        .nth(rejected.line.unwrap() as usize - 1)
        .map(str::to_owned);
    let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
    line["action"].as_str().unwrap().to_owned()
}

/// Each step of a real save has to be there. Without the first flush the server is the one from before
/// patch 0240.
#[test]
fn a_flush_that_is_not_there_is_noticed() {
    let (events, _) = killed_at_the_end();
    spec("trace_install").assert_conforms(&trace(events));
    // The first save was killed. The one after the login is whole.
    let login = events.iter().position(|e| e["op"] == "login").unwrap();
    let nth =
        |from: usize, op: &str| from + events[from..].iter().position(|e| e["op"] == op).unwrap();
    let file = nth(login, "fsync");
    let rename = nth(file, "rename");
    let folder = nth(rename, "fsync");

    let without = |n: usize| {
        let mut events = events.clone();
        events.remove(n);
        events
    };
    assert_eq!(refused(&without(file)), "swapped");
    assert_eq!(refused(&without(rename)), "flush_folder");
    // The next save begins before the folder is flushed.
    assert_eq!(refused(&without(folder)), "open");
    let mut late = events.clone();
    late.swap(file, rename);
    assert_eq!(refused(&late), "swapped");
}

const GROUP: [&str; 5] = ["corvin", "corvan", "corven", "corvil", "corvos"];

/// Five in a group kill three drunks in one pulse, and one of them saves after it. What the server does in
/// that pulse to the files of those whose name begins like this, and what before and after.
fn a_group_kills(watched: &str) -> [Vec<Value>; 3] {
    let mut game = Game::recorded(Build::Normal, watched);
    game.start_again(1);
    let clients = GROUP.map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("set {name} level 40"));
        game.see(&format!("place {name} {ROOM}"));
        game.see(&format!("give {name} {SWORD}"));
        game.types(client, "wield sword");
        client
    });
    for follower in &clients[1..] {
        game.types(*follower, &format!("follow {}", GROUP[0]));
    }
    for name in GROUP {
        game.types(clients[0], &format!("group {name}"));
    }
    let drunks = ["asta", "bello", "cassy"];
    for (drunk, client) in drunks.iter().zip(clients) {
        game.see(&format!("comes {drunk} {DRUNK} {ROOM}"));
        game.see(&format!("set {drunk} hit 1000"));
        game.send(client, &format!("kill {drunk}"));
    }
    game.see("pulse");
    // In the next round each blow is the last one.
    for drunk in drunks {
        game.see(&format!("set {drunk} hit -10"));
    }
    let before = game.operations().len();
    let is_over = (0..PULSE_VIOLENCE).any(|_| {
        game.see("run 1");
        game.operations().len() > before
    });
    assert!(is_over, "nobody was saved in a whole round");
    let after = game.operations().len();
    // They read of it in the next one.
    let read = game.see("pulse").clients[&clients[4]].text();
    assert_eq!(read.matches("is dead!").count(), 3, "{read}");
    assert_eq!(game.operations().len(), after);
    // The clock of the game stands still, and no two saves should be the same.
    game.see(&format!("set {} gold 777", GROUP[0]));
    game.see(&format!("do {} {}", GROUP[0], hex(b"save")));
    let mut all = game.operations();
    game.end();
    let last = all.split_off(after);
    let pulse = all.split_off(before);
    [all, pulse, last]
}

/// Each kill saves everybody in the group, so that a pulse has as many saves as kills times players. None
/// of them is flushed, and any other save is.
#[test]
fn a_kill_saves_the_group_and_does_not_wait_for_the_disk() {
    let [_, pulse, last] = a_group_kills("corv");
    let ops = |events: &[Value], op: &str| events.iter().filter(|e| e["op"] == op).count();
    for name in GROUP {
        let is_theirs = |e: &&Value| e["b"].as_str().unwrap().ends_with(&format!("/{name}"));
        assert_eq!(
            pulse.iter().filter(is_theirs).count(),
            3,
            "{name}: {pulse:?}"
        );
    }
    assert_eq!([ops(&pulse, "rename"), ops(&pulse, "fsync")], [15, 0]);
    assert_eq!([ops(&last, "rename"), ops(&last, "fsync")], [1, 2]);

    // One of them, from their first save on. All five have the same folder: the flush of it is theirs if
    // it comes after their rename. To the model of the other saves, what the kill does is wrong.
    let none = json!({"live": null, "tmp": null});
    let mut events = vec![json!({"op": "start", "files": none})];
    for event in a_group_kills(GROUP[0]).concat() {
        let is_folder = event["op"] == "fsync" && event["a"].as_str().unwrap().ends_with("/c");
        if !is_folder || events.last().unwrap()["op"] == "rename" {
            events.push(event);
        }
    }
    spec("trace_cpp").assert_conforms(&trace(&events));
    assert_eq!(refused(&events), "swapped");
}

/// What somebody gets who is away, as from an auction, is in their save, and the world counts it there. It
/// does so too when only the last step fails: the new file is there already.
#[test]
fn the_world_counts_what_the_file_has_whatever_fails() {
    let program = compile::driver("save", Build::Normal);
    let watched = format!("{}/{}", &counts::NAME[..1], counts::NAME);
    let gift = |fault: Fault| {
        let mut log = None;
        let mut counts = Counts::new(Who::Cpp, |world| {
            let log = log.insert(world.root.join("operations"));
            Server::recorded(&program, &world.lib(), log, &watched, fault)
        });
        assert!(counts.step("zone", &["sword"]) && counts.step("gift", &["sword"]));
        let events = fileops::read(&log.unwrap());
        let has = counts.state()["saved"]["sword"].as_i64().unwrap();
        let mistakes = counts.mistakes();
        counts.stop();
        (events, has, mistakes)
    };
    let (events, has, mistakes) = gift(Fault::None);
    let ops: Vec<&str> = events.iter().map(|e| e["op"].as_str().unwrap()).collect();
    assert_eq!(ops, SAVE);
    assert_eq!((has, mistakes), (1, Vec::new()));
    // The recorder lets nothing fail before the first byte is written.
    for at in 3..=SAVE.len() {
        let (events, has, mistakes) = gift(Fault::Fails(at));
        let last = events.last().unwrap();
        assert!(last["n"] == at && last["ok"] == false, "{at}: {last}");
        let is_there = i64::from(at == SAVE.len());
        assert_eq!((has, mistakes), (is_there, Vec::new()), "step {at} failed");
    }
}

/// Whoever dies leaves the game when their save has gone well, and stays in it otherwise. That is so when only
/// the last step fails too: the new file is there already, but nobody knows for how long.
#[test]
fn whoever_dies_stays_until_the_last_step_of_their_save() {
    let dies = |fault: Fault| {
        let mut game = Game::with_a_fault(Build::Normal, "c/corvin", fault);
        game.start_again(1);
        let client = game.make("corvin");
        game.types(client, "1");
        // Whoever is new is only brought to a healer.
        game.see("set corvin level 40");
        game.see(&format!("place corvin {ROOM}"));
        let plays = game.see("pulse").clients[&client].state;
        let before = game.operations().len();
        game.see("kill corvin");
        let events = game.operations().split_off(before);
        // They read of it in the next one.
        let after = game.see("pulse").clients[&client].clone();
        game.end();
        let told = after.text().contains("SAVE FAILED");
        assert_eq!(after.state == plays, told, "{}", after.text());
        (events, told)
    };
    let (events, stays) = dies(Fault::None);
    assert!(!stays);
    let ops: Vec<&str> = events.iter().map(|e| e["op"].as_str().unwrap()).collect();
    assert!(ops.ends_with(&SAVE), "{ops:?}");
    // The recorder lets nothing fail before the first byte is written.
    for event in &events[events.len() - SAVE.len() + 2..] {
        let at = event["n"].as_u64().unwrap().try_into().unwrap();
        let (events, stays) = dies(Fault::Fails(at));
        let failed = |e: &Value| e["n"] == at && e["ok"] == false;
        assert!(events.iter().any(failed) && stays, "{event}");
    }
}

fn checks_listing(events: &[Value], new: bool) {
    let model = spec("trace_install");
    model.assert_conforms(&trace(events));
    model.assert_conforms(&with_listing(events, Some(new)));
    model.assert_diverges(&with_listing(events, Some(!new)));
}

/// What somebody changes at the menu is changed if they are told so, and only then, whichever step of the save
/// is refused.
#[test]
fn whoever_is_told_so_has_changed_it() {
    // The first save decides whether the new name counts while its player is still at the menu.
    for (step, known) in [(SAVE.len() - 1, 1), (SAVE.len(), 2)] {
        let mut game = Game::recorded(Build::Normal, "corvin");
        game.start_again(1);
        let reader = game.make("rella");
        game.types(reader, "1");
        let (failed, _) = game.refused(step as u64, |game| game.make("corvin"));
        let events = game.operations();
        assert_eq!(failed.unwrap()["op"], SAVE[step - 1]);
        let read = game.types(reader, "world").text();
        let counted = read.contains("Total number of registered players: 2\n");
        checks_listing(&events, counted);
        let line = format!("Total number of registered players: {known}\n");
        assert!(read.contains(&line), "{read}");
        assert_eq!(game.lib().join("players.d/c/corvin").is_file(), known == 2);
        game.end();
    }

    // Listwiz still reads the last save when the new one cannot take its place.
    for (step, listed) in [(SAVE.len() - 1, false), (SAVE.len(), true)] {
        let mut game = Game::recorded(Build::Normal, "corvin");
        game.start_again(1);
        let client = game.make("corvin");
        game.types(client, "1");
        game.see("set corvin trust 8");
        let before = game.operations().len();
        let (failed, answer) = game.refused(step as u64, |game| game.types(client, "save"));
        assert_eq!(failed.unwrap()["op"], SAVE[step - 1]);
        assert!(answer.text().contains("SAVE FAILED"));
        let read = game.types(client, "listwiz").text();
        let expected = usize::from(listed);
        let counted = read.contains("Total Immortals: 1");
        checks_listing(&game.operations()[before..], counted);
        assert!(
            read.contains(&format!("Total Immortals: {expected}")),
            "{read}"
        );
        assert!(!game.types(client, "save").text().contains("SAVE FAILED"));
        let read = game.types(client, "listwiz").text();
        assert!(read.contains("Total Immortals: 1"), "{read}");
        game.end();
    }

    let mut game = Game::recorded(Build::Normal, "corvin");
    game.start_again(1);
    let client = game.make("corvin");
    let path = game.lib().join("players.d/c/corvin");
    let before = fs::read(&path).unwrap();
    for lines in [["4", "another", "another"], ["2", "Tall and quiet.", "@"]] {
        let mut changed = Vec::new();
        for operation in 1.. {
            fs::write(&path, &before).unwrap();
            let (refused, read) = game.refused(operation, |game| {
                lines.map(|line| game.types(client, line).text())
            });
            let Some(refused) = refused else { break };
            let is_changed = fs::read(&path).unwrap() != before;
            let is_told = !read[2].contains("could not be changed");
            assert_eq!(is_told, is_changed, "{refused}: {read:?}");
            changed.push(is_changed);
        }
        // After the rename it is there.
        assert_eq!(changed, [false, false, false, false, false, false, true]);
    }
    game.end();
}

/// Whoever saves for another reason has the flush: only the two functions that write experience leave it
/// out, by way of one.
#[test]
fn only_experience_is_left_to_the_system() {
    let mut function = String::new();
    let mut found = Vec::new();
    for (file, line) in compile::lines(Build::Normal) {
        // A function begins at the margin, with a type.
        let name = line
            .split('(')
            .next()
            .unwrap()
            .rsplit([' ', '*'])
            .next()
            .unwrap();
        let begins = line.starts_with(|c: char| c.is_ascii_alphabetic())
            && line.contains('(')
            && !name.is_empty();
        if begins {
            name.clone_into(&mut function);
        }
        if line.contains("LEAVE_TO_SYSTEM") || (!begins && line.contains("save_experience(")) {
            found.push((file, function.clone()));
        }
    }
    found.sort();
    let of = ["gain_exp", "gain_exp_heal", "save_experience"];
    let expected = of.map(|name| ("utility.c".to_owned(), name.to_owned()));
    assert_eq!(found, expected);
}
