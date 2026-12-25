//! `guild` and the bank of the guilds: `game::guilds` must say, do and write what the server's own
//! guilds.c does.

use std::fs;
use std::path::Path;

use conformance::bank::Visit;
use conformance::guilds::{FILES, State};
use conformance::land::Own;
use conformance::scratch_for_process;
use conformance::telling::PLR_CONTINUOUS;
use conformance::world::NOW;
use game::save::InFile;

use super::looking::{does, in_one, shown};
use super::socials::server;
use super::*;
use crate::shapes::{takes_shape, waits};

const DEPOSIT: u16 = 219;
const WITHDRAW: u16 = 220;
const BALANCE: u16 = 221;

const MASTER: i32 = 1;
const ASSISTANT: i32 = 2;

const ANN: usize = 0;
const BEN: usize = 1;
const GOD: usize = 4;
const SHAPE: usize = 5;

#[derive(Clone, Debug)]
enum Step {
    Types(usize, String),
    Visits(Visit),
}

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    /// What the two files have at the start.
    files: [String; 2],
    roles: Vec<(usize, i32)>,
    /// Which of the two files can be written, and whether a player can be saved.
    can_write: [bool; 2],
    can_save: bool,
    steps: Vec<Step>,
}

const NAMES: [&str; 5] = ["IMMORTAL", "FOO", "BARS", "G", "OLDEST"];
/// Of the guilds at the start, whether they are there or not.
const NUMBERS: [i64; 5] = [1, 2, 3, 24, 25];

fn some_files(g: &mut Source) -> [String; 2] {
    let mut guilds = String::new();
    for (number, name) in NUMBERS.into_iter().zip(NAMES) {
        // The first two are nearly always there, as people are in them.
        if !g.bool_with(if number < 3 { 0.95 } else { 0.5 }) {
            continue;
        }
        let state = *g.pick(&[2, 2, 2, 2, 2, 4]);
        let gold = *g.pick(&[
            0,
            4_999_999,
            5_000_000,
            23_000_000,
            -10_000_000,
            3_000_000_000_i64,
        ]);
        let experience = *g.pick(&[0, 0, 12_345, 5_000_000_000_i64]);
        let more = *g.pick(&["", "", "", "AND LONGER THAN THAT"]);
        let about = *g.pick(&[
            "",
            "  ",
            "the best",
            "a text of more than thirty letters is cut",
        ]);
        guilds +=
            &format!("{number}\n{state}\n{name}{more}\n{about}\n{gold}\n{experience}\n1\n0\n");
    }
    let mut log = String::new();
    for n in 0..*g.pick(&[0, 1, 3, 499, 500, 501]) {
        let (deed, guild) = (g.int(0..=4), *g.pick(&[1, 1, 2, 26]));
        log += &format!("Somebody\n{deed}\n{n}\n{guild}\n");
    }
    [guilds, log].map(|file| file + "69\n")
}

fn some_name(g: &mut Source) -> &'static str {
    g.pick(&[
        "ann", "ben", "cid", "dee", "gee", "wolf", "dog", "nobody", "", "the",
    ])
}

fn some_number(g: &mut Source) -> String {
    let known = *g.pick(&NUMBERS);
    let other = *g.pick(&[0, 4, 26, -1, 99_999_999, 4_294_967_297_i64]);
    match g.int(0..10) {
        0 => String::new(),
        1 | 2 => other.to_string(),
        3 => format!("{known}rd"),
        _ => known.to_string(),
    }
}

fn some_guild(g: &mut Source) -> String {
    let name = *g.pick(&NAMES);
    match g.int(0..10) {
        0 => String::new(),
        1 => "nothing".to_owned(),
        2..5 => name.to_owned(),
        _ => name.to_lowercase(),
    }
}

/// What somebody types behind `guild`.
fn some_words(g: &mut Source) -> String {
    let [name, number, guild] = [some_name(g).to_owned(), some_number(g), some_guild(g)];
    let new = *g.pick(&[
        "new",
        "newer",
        "eightlet",
        "ninelette",
        "",
        "the",
        "a$n",
        "foo",
    ]);
    let about = *g.pick(&[
        "",
        " ",
        " brave",
        " $CRred",
        " of thirty letters, with a space",
        " x of thirty letters, as it is",
    ]);
    let amount = *g.pick(&[
        "",
        "0",
        "1",
        "-5",
        "12345",
        "5000000",
        "2147483647",
        "99999999999",
    ]);
    let words = match g.int(0..24) {
        0 | 1 => format!("{} {new}", g.pick(&["add", "a", "Add"])),
        2 | 3 => format!("{} {number}{about}", g.pick(&["delete", "d", "del", "de"])),
        4 | 5 => format!("{} {number}", g.pick(&["undelete", "u", "und"])),
        6 | 7 => format!("{} {number}{about}", g.pick(&["desc", "description"])),
        8 | 9 => format!("{} {name} {number}", g.pick(&["gm", "g"])),
        10..13 => format!("{} {name} {number}", g.pick(&["initiate", "i"])),
        13..15 => format!("{} {name} {number}", g.pick(&["premote", "p"])),
        15 | 16 => format!("{} {name}", g.pick(&["demote", "dem"])),
        17 => format!("{} {name}", g.pick(&["ungm", "ung"])),
        18 => format!("{} {guild}", g.pick(&["balance", "b"])),
        19 | 20 => {
            let what = *g.pick(&["gold", "gold", "exp", "exp", "go", ""]);
            format!("{} {what} {guild} {amount}", g.pick(&["charge", "c"]))
        }
        21 => format!("last {}", g.pick(&["", "2", "7", "600", "-1", "x"])),
        22 => (*g.pick(&["list", "l", "la"])).to_owned(),
        _ => (*g.pick(&["help", "h", "", " ", "nothing", "the"])).to_owned(),
    };
    match words.trim().is_empty() {
        true => words,
        false => format!(" {words}"),
    }
}

fn some_visit(g: &mut Source, who: usize) -> Visit {
    let sums = [
        "1",
        "5000",
        "2000000",
        "5000000",
        "0",
        "-1",
        "",
        "x",
        "4294967295",
        "2147483647",
    ];
    let (sum, guild) = (*g.pick(&sums), some_guild(g));
    let (command, argument) = match g.int(0..12) {
        0..6 => {
            let what = *g.pick(&["gold", "gold", "g", "exp", "exp", "e", "x", ""]);
            let whose = if g.bool() {
                String::new()
            } else {
                format!(" {guild}")
            };
            (DEPOSIT, format!(" {what} {sum}{whose}"))
        }
        6..9 => (WITHDRAW, format!(" {sum}")),
        9..11 => (BALANCE, some_number(g)),
        _ => (218, String::new()),
    };
    Visit {
        who,
        command,
        argument,
    }
}

fn some_case(g: &mut Source) -> Case {
    let mut somebody_in = |name: &str, trust: i64, guild: i32| Character {
        words: name.to_lowercase().as_str().into(),
        name: name.into(),
        flags: some_of(g, &[PLR_COLOR, PLR_CONTINUOUS], 0.5),
        affected: some_of(g, &[AFF_INVISIBLE], 0.1),
        trust,
        level: *g.pick(&[10, 49, 50, 51]),
        guild,
        own: Some(Own {
            gold: [*g.pick(&[0, 6_000, 2_000_000, 7_000_000, i32::MAX]), 0],
            experience: *g.pick(&[0, 4_999, 3_000_000, 6_000_000_000]),
            since: NOW.0,
            ..Own::default()
        }),
        ..somebody(name)
    };
    let mut characters = vec![
        somebody_in("Ann", 0, 1),
        somebody_in("Ben", 0, 1),
        somebody_in("Cid", 0, 2),
        somebody_in("Dee", 0, 0),
        somebody_in("Gee", 9, 0),
        somebody_in("Wolf", 0, 0),
        somebody_in("Dog", 0, 0),
    ];
    for monster in [SHAPE, SHAPE + 1] {
        characters[monster].body = ACT_ISNPC;
        characters[monster].own = None;
    }
    // Now and then the first thing is that a master would take in somebody who is too young.
    let is_young = g.bool_with(0.06);
    if is_young {
        characters[3].level = 10;
    }
    let mut roles = vec![(ANN, MASTER), (BEN, ASSISTANT)];
    if g.bool_with(0.2) {
        roles.push((4, MASTER));
    }
    let own = *g.pick(&[ANN, BEN]);
    let is_shape = g.bool_with(0.2);
    if is_shape {
        takes_shape(&mut characters, own, SHAPE, None);
        let role = if own == ANN { MASTER } else { ASSISTANT };
        roles.push((SHAPE, role));
    }
    for (who, role) in &roles {
        characters[*who].role = *role;
    }
    let mut scene = scene(characters);
    scene.land.items.clear();
    scene.land.ask_monsters();
    let play = (0..7).filter(|who| !is_shape || *who != own);
    scene.connections = play.map(Some).collect();
    let steps = (0..12).map(|_| {
        let who = match g.int(0..10) {
            0..5 => 4,
            5 | 6 if is_shape => SHAPE,
            5 | 6 => own,
            7 => 1 - own,
            _ => g.int(2..4),
        };
        match g.bool_with(0.6) {
            // Nobody changes whoever has another shape: `a_shape_is_in_its_guild_what_its_owner_is`.
            true if is_shape => {
                let own = if own == ANN { " ann" } else { " ben" };
                Step::Types(who, some_words(g).replace(own, " nobody"))
            }
            true => Step::Types(who, some_words(g)),
            // The other one has their own body, and is in the guild.
            false => {
                let who = if g.bool() { 1 - own } else { who };
                Step::Visits(some_visit(g, who))
            }
        }
    });
    let master = if is_shape && own == ANN { SHAPE } else { ANN };
    let first = is_young.then(|| Step::Types(master, " initiate dee".to_owned()));
    Case {
        steps: first.into_iter().chain(steps).collect(),
        files: some_files(g),
        roles,
        can_write: [g.bool_with(0.8), g.bool_with(0.95)],
        can_save: g.bool_with(0.7),
        scene,
    }
}

/// Of whoever has a shape, the server knows in the own body what they were before.
fn compared(case: &Case, (guilds, mut people): State) -> State {
    for (who, person) in people.iter_mut().enumerate() {
        if waits(&case.scene.land.characters, who) || case.scene.land.characters[who].is_monster() {
            *person = (0, 0, 0);
        }
    }
    (guilds, people)
}

const SEEN: [(&str, &str); 38] = [
    ("a new guild", "Found an empty slot"),
    ("a full disk", "Unable to write"),
    ("a long name", "Guild name too long"),
    ("closed", "Guild deleted."),
    ("not open", "That is not an active guild."),
    ("opened again", "Guild updated successfully."),
    ("never closed", "you can only restore deleted"),
    ("no text", "Need a description"),
    ("a long text", "description is too long"),
    ("a master", "they're now a guildmaster"),
    ("no such guild", "Thats an invalid guild number"),
    ("no monster", "a mobile into a guild"),
    ("a member", "now they're initiated"),
    ("too poor", "Deposit some gold!"),
    ("too young", "only gods can initiate"),
    ("nobody", "I cannot find that person"),
    ("an assistant", "premoted to an assistant"),
    ("of another guild", "is not in your guild"),
    ("no assistant any more", "they're now demoted"),
    ("a list", "Guild Name"),
    ("a closed one in it", "[*DELETED*]"),
    ("help for a god", "undeletes a guild"),
    ("what a guild has", "currently has"),
    ("a god takes something", "has been collected from"),
    ("no guild of that name", "Maybe you should type"),
    ("who has brought gold", "deposited"),
    ("who has taken gold", "withdrew"),
    ("a god reads whose", "Gold from"),
    ("something brought", "Thank you."),
    ("to their own", "balance is"),
    ("to a closed one", "specify an active guild"),
    ("more than they have", "have enough for that"),
    ("more than it has", "enough in the bank"),
    ("not trusted", "not allowed to withdraw"),
    ("hands too full", "not possibly carry"),
    ("the balance", "Your guild has collected"),
    ("no monsters", "deal with monsters"),
    ("a file is refused", "nothing has changed hands"),
];

/// What the log says of the bank.
const LOGGED: [(&str, &str); 2] = [
    ("the guilds are behind", "In two files until the guilds"),
    (
        "a player is behind",
        "can be saved: what went to the guilds.",
    ),
];

/// The two files are the same. One that cannot be written is as it was.
fn written(dir: &Path, ours: &Ours, case: &Case) {
    for (place, (file, name)) in FILES.into_iter().enumerate() {
        if !case.can_write[place] {
            assert_eq!(ours.written(file), None);
        }
        let has = fs::read(dir.join(name)).unwrap();
        let before = case.files[place].as_bytes();
        let our = ours.written(file).unwrap_or(before);
        assert_eq!(String::from_utf8_lossy(our), String::from_utf8_lossy(&has));
    }
}

/// While there is a folder where a new file is made, none can be.
fn lay_out(dir: &Path, case: &Case) {
    for (at, (_, name)) in FILES.into_iter().enumerate() {
        fs::write(dir.join(name), &case.files[at]).unwrap();
        let new = dir.join(format!("{name}.tmp"));
        match (case.can_write[at], new.is_dir()) {
            (true, true) => fs::remove_dir(new).unwrap(),
            (false, false) => fs::create_dir(new).unwrap(),
            _ => {}
        }
    }
}

/// In C++ a shape has its own copy of what its owner was in their guild when they took it. A god who ends
/// that ends it for the owner alone, and the shape goes on as the master of the guild. Here it is one fact.
#[test]
fn a_shape_is_in_its_guild_what_its_owner_is() {
    let mut server = server();
    let dir = scratch_for_process("shape-in-guild");
    let mut characters: Vec<_> = ["Ann", "Ben", "Cid", "Dee", "Gee", "Wolf"]
        .map(|name| Character {
            words: name.to_lowercase().as_str().into(),
            ..somebody(name)
        })
        .to_vec();
    characters[SHAPE].body = ACT_ISNPC;
    characters[GOD].trust = 9;
    (characters[ANN].guild, characters[ANN].role) = (1, MASTER);
    takes_shape(&mut characters, ANN, SHAPE, None);
    characters[SHAPE].role = MASTER;
    let mut scene = scene(characters);
    scene.land.items.clear();
    scene.connections = [BEN, GOD, SHAPE].map(Some).to_vec();
    let files = ["1\n2\nFOO\n\n0\n0\n1\n0\n69\n", "69\n"];
    for ((_, name), file) in FILES.into_iter().zip(files) {
        fs::write(dir.join(name), file).unwrap();
    }
    server.lay_out(&scene);
    server.has_a_disk(true);
    server.opens_guilds(&dir, &[(ANN, MASTER), (SHAPE, MASTER)]);
    let mut ours = Ours::new(&scene);
    ours.opens_guilds(files.map(str::as_bytes));

    let poor = [Event::Read(SHAPE, "Deposit some gold!\n\r".into())];
    let takes_in = does(SHAPE, "guild", " initiate ben");
    assert_eq!(shown(&mut server, &mut ours, &takes_in), poor);
    // The god reads nothing of it.
    let ended = Event::Log("Player: ann cleared from guild number: 1.".into());
    let ends = does(GOD, "guild", " ungm ann");
    assert!(shown(&mut server, &mut ours, &ends).contains(&ended));
    assert_eq!(server.say(&takes_in), poor);
    assert!(ours.say(&takes_in).is_empty());
}

/// Everybody reads the same, and the guilds, their members and their files are the same afterwards.
#[test]
fn guilds_are_kept_as_the_server_keeps_them() {
    let mut server = server();
    let dir = scratch_for_process("guildhall");
    let outcomes = [
        &SEEN.map(|(outcome, _)| outcome)[..],
        &LOGGED.map(|(outcome, _)| outcome),
    ];
    let outcomes = outcomes.concat();
    reaches(&outcomes, 3_000, some_case, |case| {
        let case = &case;
        lay_out(&dir, case);
        server.lay_out(&case.scene);
        server.has_a_disk(case.can_save);
        server.opens_guilds(&dir, &case.roles);
        let mut ours = Ours::new(&case.scene);
        ours.mail.cannot_save = (!case.can_save).then_some(InFile::Last);
        let [guilds, log] = &case.files;
        ours.opens_guilds([guilds.as_bytes(), log.as_bytes()]);
        let files = FILES.into_iter().zip(case.can_write);
        let refused = files.filter(|(_, can_write)| !can_write);
        ours.cannot_write = refused.map(|((file, _), _)| file).collect();
        for step in &case.steps {
            let events = match step {
                Step::Types(who, words) => {
                    shown(&mut server, &mut ours, &does(*who, "guild", words))
                }
                Step::Visits(visit) => {
                    let (theirs, took) = server.visits_vault(visit);
                    let (our, we_took) = ours.visits_vault(visit);
                    let [theirs, our] = [theirs, our].map(in_one);
                    assert_eq!((&our, we_took), (&theirs, took), "{visit:?}");
                    our
                }
            };
            let [theirs, our] = [server.state_of_guilds(), ours.state_of_guilds()];
            assert_eq!(compared(case, our), compared(case, theirs), "{step:?}");
            assert_eq!(ours.land.world.check(), Vec::<String>::new());
            written(&dir, &ours, case);
            for event in events {
                let (text, known) = match &event {
                    Event::Read(_, text) => (text, &SEEN[..]),
                    Event::Log(text) => (text, &LOGGED[..]),
                    _ => continue,
                };
                let text = String::from_utf8_lossy(text.as_bytes()).into_owned();
                for (outcome, words) in known {
                    cover(text.contains(words), *outcome);
                }
            }
        }
    });
}
