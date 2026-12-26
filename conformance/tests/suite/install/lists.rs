//! What the C++ server writes besides the saves and puts in the place of the last one by `install_save`:
//! who came from which address (compat/0271), the banned addresses, and the last corpse of a player
//! (compat/0280).

use std::fs;

use serde_json::{Value, json};
use spock_trace::CoverageSuite;

use conformance::compile::Build;
use conformance::fileops::Fault;
use conformance::session::{Game, hex};

use super::server::trace;
use super::spec;

const ROOM: u32 = 1531;
/// Where the corpses of players are brought (`RM_MORGUE_HOLDING`).
const MORGUE: u32 = 3032;
/// A long sword.
const SWORD: u32 = 3022;

/// A file of which there is one, and what has the server write the next.
struct List {
    file: &'static str,
    /// What is in the first one, and only in the second.
    has: [&'static str; 2],
    first: fn(&mut Game),
    second: fn() -> String,
}

impl List {
    fn game(&self, fault: Fault) -> Game {
        let mut game = Game::with_a_fault(Build::Normal, &format!("./{}", self.file), fault);
        game.start_again(1);
        game
    }
}

fn plays(game: &mut Game, name: &str) -> u32 {
    let client = game.make(name);
    game.types(client, "1");
    client
}

fn said(name: &str, line: &str) -> String {
    format!("do {name} {}", hex(line.as_bytes()))
}

/// Two with a sword each, in one room.
fn two_with_swords(game: &mut Game) {
    for name in ["korbath", "azure"] {
        plays(game, name);
        game.see(&format!("place {name} {ROOM}"));
        game.see(&format!("give {name} {SWORD}"));
    }
}

const LISTS: [List; 3] = [
    List {
        file: "trackchar.list",
        has: ["Korbath", "Azure"],
        first: |game| {
            plays(game, "korbath");
            let next = game.make("azure");
            game.send(next, "1");
        },
        second: || "pulse".to_owned(),
    },
    List {
        file: "ban.list",
        has: ["one.example", "two.example"],
        first: |game| {
            plays(game, "melkorin");
            game.see("set melkorin trust 9");
            game.see("set melkorin level 60");
            game.see(&said("melkorin", "ban all one.example"));
        },
        second: || said("melkorin", "ban all two.example"),
    },
    List {
        file: "corpsedata.dat",
        has: ["korbath", "azure"],
        first: |game| {
            two_with_swords(game);
            game.see("kill korbath");
        },
        second: || "kill azure".to_owned(),
    },
];

/// How things stood before the second file and the operations for it, what the file has before and after, and
/// whether the server has lived through it.
struct Written {
    events: Vec<Value>,
    files: [Vec<u8>; 2],
    lives: bool,
}

impl Written {
    /// The number and the name of each operation for the second file.
    fn steps(&self) -> Vec<(usize, &str)> {
        let step = |event: &Value| event["n"].as_u64().unwrap().try_into().unwrap();
        self.events[1..]
            .iter()
            .map(|event| (step(event), event["op"].as_str().unwrap()))
            .collect()
    }

    /// The number of the last operation with this name.
    fn last(&self, name: &str) -> usize {
        let steps = self.steps();
        steps.iter().rfind(|(_, op)| *op == name).unwrap().0
    }
}

fn written(list: &List, fault: Fault) -> Written {
    let mut game = list.game(fault);
    (list.first)(&mut game);
    let file = game.lib().join(list.file);
    let before = fs::read(&file).unwrap();
    let first = game.operations();
    let lives = game.survives(&(list.second)());
    let start = json!({"op": "start", "files": first.last().unwrap()["files"]});
    let mut events = game.operations().split_off(first.len());
    events.insert(0, start);
    let after = fs::read(&file).unwrap();
    if !lives {
        // The next one starts with what there is.
        game.crash();
    }
    game.end();
    Written {
        events,
        files: [before, after],
        lives,
    }
}

fn holds(file: &[u8], name: &str) -> bool {
    let name = name.as_bytes();
    file.windows(name.len())
        .any(|part| part.eq_ignore_ascii_case(name))
}

/// Killed before any step or with any step refused, the server leaves the last file or the new one, whole. All
/// its steps are those of the model that the Rust code is proved for.
#[test]
fn whatever_happens_the_last_file_or_the_new_one_is_there() {
    for list in &LISTS {
        let whole = written(list, Fault::None);
        let [one, two] = &whole.files;
        let has = |file: &[u8]| list.has.map(|name| holds(file, name));
        assert_eq!(has(one), [true, false], "{}", list.file);
        assert!(has(two)[1], "{}", list.file);
        let mut suite = CoverageSuite::new();
        let mut conforms = |written: Written| {
            let trace = trace(&written.events);
            let matched = spec("trace_install").check(&trace);
            let matched =
                matched.unwrap_or_else(|e| panic!("{}: {e}\n{}", list.file, trace.text()));
            suite.record(&matched);
        };
        let steps = whole.steps();
        let ops: Vec<&str> = steps.iter().map(|(_, op)| *op).collect();
        let all = ["unlink", "open", "flush", "fsync", "rename", "fsync"];
        assert_eq!(ops, all, "{}", list.file);
        for (at, op) in &steps {
            // The rename is the step before the last one.
            let is_last = *at == steps.last().unwrap().0;
            let there = if is_last { two } else { one };
            let killed = written(list, Fault::Dies(*at));
            assert!(!killed.lives, "{} {op}", list.file);
            assert!(killed.files[1] == *there, "{}: killed at {op}", list.file);
            conforms(killed);
            if *op != "unlink" {
                let failed = written(list, Fault::Fails(*at));
                assert!(failed.lives, "{} {op}", list.file);
                let last = failed.events.last().unwrap();
                let ended = if *op == "open" {
                    // The fseek in a corpse has met the full disk before, and leaves nothing to flush.
                    last["op"] == "flush"
                } else {
                    last["n"] == *at && last["ok"] == false
                };
                assert!(ended, "{} {op}: {last}", list.file);
                assert!(failed.files[1] == *there, "{}: no {op}", list.file);
                conforms(failed);
            }
        }
        conforms(whole);
        let missing = suite.missing_actions();
        for step in [
            "flush",
            "fail",
            "swapped",
            "swap_fails",
            "flush_folder",
            "flush_folder_fails",
            "kill",
        ] {
            assert!(
                !missing.iter().any(|name| name == step),
                "{}: {step}",
                list.file
            );
        }
    }
}

/// The server keeps a copy of the last corpse for a start after a crash. When something is taken out of that
/// corpse the copy has to go, or all of it would come a second time; and what is taken out of another corpse
/// does nothing to it. So it is also when the copy of a new corpse could not be written.
#[test]
fn the_copy_goes_with_the_first_thing_out_of_its_corpse() {
    let list = &LISTS[2];
    let whole = written(list, Fault::None);
    for (fault, is_of) in [
        (Fault::None, "azure"),
        (Fault::Fails(whole.last("open")), "korbath"),
        (Fault::Fails(whole.last("flush")), "korbath"),
        (Fault::Fails(whole.last("rename")), "korbath"),
        // It is there, and only a loss of power could take it.
        (Fault::Fails(whole.last("fsync")), "azure"),
    ] {
        for out_of in ["azure", "korbath"] {
            let mut game = list.game(fault);
            (list.first)(&mut game);
            game.see(&(list.second)());
            let taker = plays(&mut game, "zorbane");
            game.see(&format!("place zorbane {MORGUE}"));
            let copy = game.lib().join(list.file);
            assert!(holds(&fs::read(&copy).unwrap(), is_of), "{fault:?}");
            let told = game.types(taker, &format!("get sword {out_of}")).text();
            assert!(told.contains("You get"), "{told}");
            assert_eq!(copy.exists(), out_of != is_of, "{fault:?}, {out_of}");
            game.end();
        }
    }
}

/// The corpse of Korbath is in this room. Somebody takes it, and it is not in their save (compat/0364).
fn takes_and_does_not_keep(game: &mut Game, room: u32) {
    let taker = plays(game, "zorbane");
    game.see(&format!("place zorbane {room}"));
    game.see(&format!("give zorbane {SWORD}"));
    // As much strength as there can be, to carry it: APPLY_STR.
    game.see("under zorbane 39 1 25");
    let told = game.types(taker, "get korbath").text();
    assert!(told.contains("You get the corpse of Korbath"), "{told}");
    game.types(taker, "save");
    let save = fs::read(game.lib().join("players.d/z/zorbane")).unwrap();
    assert!(holds(&save, "a long sword"), "it is their save");
    assert!(!holds(&save, "corpse of korbath"), "it is kept");
}

/// With more than 8 KB of things in the corpse the server notices in the middle that the disk is full.
#[test]
fn nobody_keeps_a_corpse_without_a_copy() {
    /// A pair of pixie wings, which weighs nothing.
    const WINGS: u32 = 30308;
    let list = &LISTS[2];
    let dies = |fault: Fault| {
        let mut game = list.game(fault);
        plays(&mut game, "korbath");
        game.see(&format!("place korbath {ROOM}"));
        for _ in 0..45 {
            game.see(&format!("give korbath {WINGS}"));
        }
        game.see("kill korbath");
        let copy = fs::read(game.lib().join(list.file)).unwrap_or_default();
        (game, copy)
    };
    let (game, copy) = dies(Fault::None);
    assert!(copy.len() > 8192, "{} bytes", copy.len());
    let operations = game.operations();
    let opened = operations.iter().rfind(|event| event["op"] == "open");
    let opened = opened.unwrap()["n"].as_u64().unwrap();
    game.end();

    let (mut game, copy) = dies(Fault::Fails(opened.try_into().unwrap()));
    assert!(copy.is_empty(), "the disk is full");
    takes_and_does_not_keep(&mut game, MORGUE);
    game.end();
}

/// What is before the damage is there after the next start, and so is the copy.
#[test]
fn nobody_keeps_a_corpse_of_a_damaged_copy() {
    let list = &LISTS[2];
    let mut game = list.game(Fault::None);
    (list.first)(&mut game);
    let file = game.lib().join(list.file);
    let copy = fs::read(&file).unwrap();
    fs::write(&file, &copy[..copy.len() - 1]).unwrap();
    game.crash();
    takes_and_does_not_keep(&mut game, ROOM);
    assert!(file.exists(), "nothing has been taken out of the corpse");
    game.end();
}
