//! Every item in the game is in the server's list of all items once, and counts as one of its kind. It
//! weighs what it weighs itself, and what is in it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use conformance::compile::{Build, sources};
use conformance::session::Game;

const ROOM: i64 = 373;
/// "A pair of tin sleeves", of which a zone brings one and the limit is 999, so that two in three spells
/// that clone it succeed.
const SLEEVES: i64 = 1821;
/// A bag, which can hold them.
const BAG: i64 = 3032;

/// A god who may do everything, alone in the room, in a game where all fits.
fn begin() -> (Game, u32) {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let god = game.make("zorbane");
    game.types(god, "1");
    game.see(&format!("place zorbane {ROOM}"));
    game.see("set zorbane trust 9");
    all_fit(&mut game, "at the start");
    (game, god)
}

fn all_fit(game: &mut Game, when: &str) {
    let wrong = game.ask("items");
    assert!(wrong.is_empty(), "{when}: {wrong:?}");
}

/// A copy comes from the "clone" spell, or from the shop of a clan, which sells copies of what was given
/// to the clan. For who is in no clan, that lies in the void. A copy of a bag weighed as much as the bag
/// with all that was in it, and nothing is in a copy.
#[test]
fn a_copy_is_an_item_like_any_other() {
    let (mut game, god) = begin();

    let mut copies = 0;
    for _ in 0..6 {
        for line in [
            &format!("load obj {SLEEVES}"),
            "drop all",
            "restore zorbane",
        ] {
            game.types(god, line);
        }
        let read = game.types(god, "cast 'clone' sleeves").text();
        assert!(read.contains("clone"), "{read:?}");
        copies += usize::from(read.contains("You clone"));
        all_fit(&mut game, &read);
    }
    assert!(copies > 0);
    for tries in 0.. {
        assert!(tries < 40, "no copy of a bag");
        for line in [
            "purge",
            "junk all",
            "@set con zorbane 18", // each spell takes one
            "restore zorbane",
            &format!("load obj {SLEEVES}"),
            &format!("load obj {BAG}"),
        ] {
            game.types(god, line);
        }
        let read = game.types(god, "put sleeves bag").text();
        assert!(read.contains("You put"), "{read:?}");
        let read = game.types(god, "cast 'clone' bag").text();
        all_fit(&mut game, &read);
        if read.contains("You clone") {
            break;
        }
    }
    game.types(god, "junk all");
    game.types(god, "purge");
    all_fit(&mut game, "when the copies are gone");

    game.see("place zorbane 10422");
    game.see("set zorbane gold 1000");
    game.types(god, &format!("load obj {SLEEVES}"));
    for (line, answer) in [
        ("donate sleeves", "You generously donate"),
        ("buy sleeves", "You buy"),
        ("buy sleeves", "You buy"),
        ("junk sleeves", ""),
    ] {
        let read = game.types(god, line).text();
        assert!(read.contains(answer), "{line}: {read:?}");
        all_fit(&mut game, line);
    }
    game.end();
}

/// What a god makes, corpses, samples of them and pieces of bodies come from no zone.
#[test]
fn what_comes_from_no_zone_is_there_once() {
    let (mut game, god) = begin();
    for line in ["make thing", "junk thing"] {
        game.types(god, line);
        all_fit(&mut game, line);
    }

    game.see("set zorbane sampling 50");
    let mut tries = 0;
    loop {
        assert!(tries < 40, "no sample");
        for line in ["purge", "restore zorbane", "load mob 3061", "slay janitor"] {
            game.types(god, line);
        }
        let read = game.types(god, "sample corpse").text();
        all_fit(&mut game, &read);
        if read.contains("cut out a clean wafer") {
            break;
        }
        tries += 1;
    }
    game.types(god, "junk all");
    game.types(god, "purge");
    all_fit(&mut game, "when the sample is gone");

    // One in ten who die in a fight loses a piece, which is told before their last cry.
    for tries in 0.. {
        assert!(tries < 200, "nobody loses a piece");
        for line in ["purge", "restore zorbane", "load mob 3061"] {
            game.types(god, line);
        }
        let read = game.types(god, "cast 'fireball' janitor").text();
        all_fit(&mut game, &read);
        let (_, last) = read.split_once("is dead! R.I.P.\n\r").expect("they die");
        if last
            .lines()
            .take_while(|line| !line.trim().is_empty())
            .count()
            == 2
        {
            break;
        }
    }
    game.types(god, "purge");
    all_fit(&mut game, "when the dead are gone");
    game.end();
}

/// The function that a line of C is in: the last one before it that begins at the edge.
fn function(lines: &[&str], at: usize) -> String {
    let mut before = lines[..at].iter().rev();
    let begins = |line: &&&str| {
        line.starts_with(|c: char| c.is_ascii_alphabetic())
            && line.contains('(')
            && !line.ends_with(';')
    };
    let line = before.find(begins).expect("a function");
    let name = line.split('(').next().unwrap();
    let name = name.rsplit(|c: char| !c.is_alphanumeric() && c != '_');
    name.into_iter().next().unwrap().to_owned()
}

/// Whoever makes or ends an item in another way would have to write to the list or to the count.
#[test]
fn nobody_else_writes_the_list_or_the_count() {
    let mut writers: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for entry in fs::read_dir(sources(Build::Normal)).unwrap() {
        let path = entry.unwrap().path();
        // Two files are in the folder and not in the server.
        if path.extension().is_none_or(|e| e != "c") || !path.with_extension("o").exists() {
            continue;
        }
        let text = fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&text);
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            let mut lists = line.split("object_list").skip(1);
            if lists.any(|rest| !rest.starts_with('_')) && *line != "array_t object_list;" {
                let by = writers.entry("list").or_default();
                by.insert(function(&lines, at));
            }
            let count = line.split_once("obj_index[").and_then(|(before, rest)| {
                let after = rest.split_once("].number")?.1.trim_start();
                let changes = ["++", "--", "+=", "-="]
                    .iter()
                    .any(|c| after.starts_with(c))
                    || after.starts_with('=') && !after.starts_with("==")
                    || before.ends_with("++")
                    || before.ends_with("--");
                changes.then_some(())
            });
            if count.is_some() {
                let by = writers.entry("count").or_default();
                by.insert(function(&lines, at));
            }
        }
    }
    let set = |names: &[&str]| names.iter().map(|&n| n.to_owned()).collect::<BTreeSet<_>>();
    // The two at the start make the list, and close its gaps when the players have been read.
    let list = [
        "boot_objects",
        "boot_players",
        "enter_object",
        "extract_obj",
    ];
    assert_eq!(writers["list"], set(&list));
    // What is in the save of who is away counts, too, and what is in a letter: recept.c.
    let count = [
        "count_from",
        "count_letter",
        "count_save",
        "enter_object",
        "extract_obj",
        "uncount",
    ];
    assert_eq!(writers["count"], set(&count));
}

/// Nobody read what was gone, unless somebody had asked for more than there were.
#[test]
fn whoever_junks_something_reads_what_is_gone() {
    let (mut game, god) = begin();
    let player = game.make("mirabel");
    game.types(player, "1");
    game.see(&format!("place mirabel {ROOM}"));
    game.see("empties mirabel");
    // The first one is cursed, and is the last one that they carry.
    for n in 0..5 {
        game.types(god, &format!("load obj {SLEEVES}"));
        if n == 0 {
            game.types(god, "fiddle sleeves restrictions 128");
        }
        let read = game.types(god, "give sleeves mirabel").text();
        assert!(read.contains("You give"), "{read:?}");
    }
    let (gone, cursed) = (
        "You junk sleeves",
        "You can't let go of it, it must be CURSED!",
    );
    for (line, reads, never) in [
        (
            "junk sleeves",
            &["You junk sleeves "][..],
            &["CURSED", "(1)"][..],
        ),
        ("junk 2*sleeves", &["You junk sleeves (2)."], &["CURSED"]),
        ("junk 3*sleeves", &["You junk sleeves ", cursed], &["(2)"]),
        ("junk sleeves", &[cursed], &[gone, "You don't have"]),
        (
            "junk bread",
            &["You don't have anything like that"],
            &[gone, cursed],
        ),
    ] {
        game.send(player, line);
        let seen = game.see("pulse");
        let [read, other] = [player, god].map(|client| seen.clients[&client].text());
        for text in reads {
            assert!(read.contains(text), "{line}: no {text:?} in {read:?}");
        }
        for text in never {
            assert!(!read.contains(text), "{line}: {text:?} in {read:?}");
        }
        let is_told = other.contains("Mirabel junks sleeves.");
        assert_eq!(is_told, read.contains(gone), "{line}: {other:?}");
        all_fit(&mut game, line);
    }
    let left = game.types(player, "inventory").text();
    assert!(
        left.contains("sleeves") && !left.contains("[2]"),
        "{left:?}"
    );
    game.end();
}
