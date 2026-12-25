//! Stories told to both servers, the one in C++ and the one in Rust, which have to be the same.
//!
//! A [`History`] says who types what, and in which pulse. The time, the seed and what each pulse
//! hears are the same on both sides. After each pulse all that somebody reads is compared, and between
//! which bounds each number is drawn and what comes of it; after each step the saves, and at the end
//! every file.
//!
//! What is left out: that the C++ server offers GMCP to each client, for these clients take no notice of
//! it (`Part::Gmcp`); what gods read of the log (`Part::GodsLog`); the files in [`KNOWN`]; and the
//! bounds where the C++ server names none, as in `random() % 3`. What else a story came to and is not
//! ported is in the list beside it.
//!
//! A command that the server in Rust does now gets an entry in [`COMMANDS`], where its name stands in the
//! alphabet:
//!
//! ```text
//! ("eat", &[(ANN, "eat bread"), (ANN, "eat sword")]),
//! ```
//!
//! Until somebody adds it, [`commands_do_the_same`] fails. It is not enough that the server knows the
//! word: the command has to be done, and not refused because of their level or because they lie there.
//! What needs a world or people of its own is a story of its own, as [`trade`], and so is a procedure.
//!
//! The first number that is drawn differently changes all that are drawn later. So a failure says what
//! differs in the first pulse in which anything does, and what was typed last. Everything that was
//! observed is in the files that it names.

#![cfg(target_os = "linux")]

use std::collections::BTreeSet;
use std::fs;

use conformance::compare::{FILES, Finding, History, Record, Side, Value, findings, record};
use conformance::compile::Build;
use conformance::lockstep::Seen;
use conformance::playable::{PASSWORD, item, plain_character};
use conformance::save::{Object, Save};
use conformance::server::World;
use game::class::Class;
use game::commands::Command;
use game::skills::Skill;
use game::slot::Slot;
use game::world::code::{Code, ItemKind};
use server::game::Called;

use crate::sweep::{DUMMY, edit, toughen, with_ways};

const ANN: &str = "propann";
const BOB: &str = "propbob";
const CID: &str = "propcid";
const GOD: &str = "propgod";
/// A god as well.
const DEE: &str = "propdee";

const SEEDS: [u64; 2] = [1, 2];

/// What the server in Rust does not do yet and a story shows. Whoever ports it takes the line away: one
/// that is no longer needed is a failure too.
const KNOWN: [(&str, &str); 4] = [
    ("PLAYERS.LOG", READINGS),
    ("OBJECTSBYPLAYER.LOG", READINGS),
    ("OBJECTSBYOBJECT.LOG", READINGS),
    ("OBJECTSBYSITE.LOG", READINGS),
];
const READINGS: &str = "whoever is read, and what they have, goes into a log for the gods";

/// Here the C++ server takes a number without `number` or `dice`, and nothing knows its bounds.
const BARE: [&str; 1] = ["do_insult"];

/// Who types what.
type Lines = &'static [(&'static str, &'static str)];

/// What a command does that is in no other step of [`commands`]: each by its name, in the order of the
/// alphabet, so that two who add one do not meet. Ann, Bob and Cid are with the guards, and a god is. Each
/// entry is a step of its own, and whatever it changes is so for those after it.
const COMMANDS: &[(&str, Lines)] = &[
    ("brief", &[(ANN, "brief"), (ANN, "look"), (ANN, "brief")]),
    (
        "cast",
        &[
            (ANN, "cast armor"),
            (ANN, "cast 'armor' bob"),
            (BOB, "affects"),
        ],
    ),
    ("color", &[(BOB, "color"), (BOB, "look"), (BOB, "color")]),
    (
        "flags",
        &[(ANN, "display"), (ANN, "flags"), (ANN, "display")],
    ),
    ("mask", &[(GOD, "mask")]),
    ("more", &[(BOB, "more"), (BOB, "flags"), (BOB, "more")]),
    ("quaff", &[(ANN, "quaff potion")]),
    ("recite", &[(ANN, "recite scroll bob")]),
    ("sing", &[(BOB, "sing 'blur'"), (BOB, "affects")]),
    ("title", &[(ANN, "title of the guards"), (BOB, "look ann")]),
    ("use", &[(ANN, "use wand bob"), (ANN, "affects")]),
    ("who", &[(ANN, "who"), (BOB, "whozone"), (GOD, "who")]),
];

/// Time for all of these lines, and for what the last one takes.
fn told(story: History, name: &str, lines: Lines) -> History {
    let of = |who| lines.iter().filter(|(one, _)| *one == who).count();
    let most = lines.iter().map(|(who, _)| of(*who)).max().unwrap_or(0);
    story.step(name, lines, most + 3)
}

/// The world as it is shipped, but nobody and nothing is in it until these commands bring them, which
/// are for the zone where the guards of the city are.
fn world_with(label: &str, resets: &[&str]) -> World {
    const ZONE: &[u8] = b"Sanctuary South~\n";
    let world = World::new(label);
    let zones = world.lib().join("tinyworld.zon");
    let text = fs::read(&zones).unwrap();
    let is_command = |line: &[u8]| {
        // S ends a zone, and in one place a space comes after it.
        let is_letter = matches!(line, [letter, b' ', ..] if letter.is_ascii_uppercase());
        is_letter && line[0] != b'S' && !line.contains(&b'~')
    };
    let mut kept = Vec::new();
    let mut lines = text.split_inclusive(|c| *c == b'\n');
    while let Some(line) = lines.next() {
        if !is_command(line) {
            kept.extend(line);
        }
        if line == ZONE {
            kept.extend(lines.next().unwrap());
            for reset in resets {
                kept.extend(format!("{reset}\n").bytes());
            }
        }
    }
    fs::write(&zones, kept).unwrap();
    world
}

fn empty_world(label: &str) -> World {
    world_with(label, &[])
}

/// Two who come for the first time, leave and come back in every way that there is.
fn comings_and_goings(seed: u64) -> History {
    History::new("comings", seed, empty_world)
        .newcomer(ANN)
        .newcomer(BOB)
        .makes(ANN)
        .step("ann comes in", &[(ANN, "1")], 4)
        .makes(BOB)
        .step("bob comes in", &[(BOB, "1")], 4)
        .step("they look", &[(ANN, "look"), (BOB, "look")], 3)
        .step("ann speaks", &[(ANN, "say hello")], 3)
        .step("bob walks", &[(BOB, "down"), (BOB, "up")], 5)
        .step(
            "what they have",
            &[(ANN, "inventory"), (BOB, "equipment")],
            3,
        )
        .step("ann leaves", &[(ANN, "quit")], 3)
        .step("ann is back", &[(ANN, "1"), (ANN, "look")], 5)
        .hangs_up(BOB, 5)
        .log_in(BOB)
        .step("bob is back", &[(BOB, "say back"), (BOB, "look")], 5)
        .log_in(BOB)
        .step("bob is there twice", &[(BOB, "say again")], 5)
        .older_hangs_up(BOB, 3)
        .step("bob is still there", &[(BOB, "say still")], 3)
        .step("ann saves", &[(ANN, "save")], 3)
        .step("ann goes", &[(ANN, "quit"), (ANN, "0")], 5)
        // Once with a password that is not theirs.
        .connects(ANN, &[ANN, "simsim", PASSWORD, "", "1"])
        .step("time passes", &[], 320)
        .stop()
}

/// The guards of the city, where a door with a lock leads to the road, and the road to the park.
const GUARDS: i32 = 3110;
const KEY: i16 = 3120;
const ROAD: i32 = 3111;
const PARK: i32 = 3112;
const BANK: i32 = 2638;
const GROCER: i32 = 3010;
const DONATIONS: i32 = 2625;

/// The board where players write to each other. One hangs in the bank of this city.
const BOARD: i32 = 3096;

/// The first of those whom the bank sends after somebody.
const HUNTER: i32 = 12_010;

/// Any word ends a long text that somebody reads page by page. This one does no harm if they read none.
const ENOUGH: &str = "look";

/// The chests for weapons, armor and everything else that somebody donates.
const CHESTS: [i32; 3] = [553, 554, 555];

/// A small city that nobody can leave. From the park it goes up to the bank and down to the grocer, and
/// from there down to the chests.
/// A monster stands with the guards that does nothing. The hunter does nothing either, so that they
/// stay.
fn city(label: &str) -> World {
    let board = format!("O 0 {BOARD} 1 {BANK}");
    let [weapons, armor, rest] = CHESTS.map(|chest| format!("O 0 {chest} 1 {DONATIONS}"));
    let monsters = ["M 0 545 1 3110", "M 0 3002 1 3010"];
    let things = [&*board, &weapons, &armor, &rest];
    let world = world_with(label, &[&monsters[..], &things].concat());
    fs::remove_file(world.lib().join(format!("{BOARD}.messages"))).unwrap();
    edit(&world, "tinyworld.mob", DUMMY, toughen);
    edit(&world, "tinyworld.mob", HUNTER, toughen);
    let leads = |room, closed, ways: &[(char, i32)]| {
        edit(&world, "tinyworld.wld", room, |room| {
            with_ways(room, closed, ways)
        });
    };
    // West is the door of the guards.
    leads(ROAD, "01245", &[('1', PARK)]);
    let park = [('3', ROAD), ('4', BANK), ('5', GROCER)];
    leads(PARK, "012345", &park);
    leads(BANK, "012345", &[('5', PARK)]);
    leads(GROCER, "012345", &[('4', PARK), ('5', DONATIONS)]);
    leads(DONATIONS, "012345", &[('4', GROCER)]);
    world
}

/// Of the door of the guards.
fn key() -> Object {
    Object {
        vnum: KEY,
        type_flag: 18,
        ..item(0, -1)
    }
}

/// A human who has this class alone, and never fails with this spell.
fn knows(save: Save, class: Class, spell: Skill) -> Save {
    let place = usize::from(spell.number());
    let mut skills = vec![(0, 0); place + 1];
    skills[place].0 = 101;
    Save {
        race: 1,
        class: 1 << class as i32,
        skills,
        ..save
    }
}

/// One for each command that lets out the spell of a thing, which has level 20.
fn magic_things() -> Vec<Object> {
    let thing = |number, position, kind: ItemKind, value| Object {
        type_flag: kind.number() as u8,
        value,
        name: format!("{kind:?}").to_lowercase().into_bytes(),
        ..item(number, position)
    };
    // The wand has five charges.
    let wand = [20, 5, 5, Skill::Strength.number().into()];
    let [potion, scroll] =
        [Skill::CureLight, Skill::Bless].map(|spell| [20, spell.number().into(), -1, -1]);
    vec![
        thing(1, HELD, ItemKind::Wand, wand),
        thing(2, -1, ItemKind::Potion, potion),
        thing(3, -1, ItemKind::Scroll, scroll),
    ]
}

const HELD: i16 = Slot::Held as i16;

/// Something to play on.
fn saxophone() -> Object {
    Object {
        vnum: 32_312,
        ..item(0, HELD)
    }
}

/// It is as large as the one that every newcomer has.
fn bag() -> Object {
    Object {
        vnum: 3_032,
        type_flag: 15,
        name: b"bag".to_vec(),
        value: [8, 0, 0, 0],
        ..item(4, -1)
    }
}

/// Every command that the server in Rust does, by two mortals and a god. A monster stands by that does
/// nothing. All have slept for an hour before they come: one who had more of everything than they can
/// have, one in a room that is gone from the world, and the god in room 0, which means none.
fn commands(seed: u64) -> History {
    let someone = |name| in_room(GUARDS, name);
    let mut ann = knows(someone(ANN), Class::Cleric, Skill::Armor);
    ann.objects = magic_things();
    ann.objects.extend([key(), bag()]);
    let mut bob = knows(someone(BOB), Class::Bard, Skill::Blur);
    bob.objects = vec![saxophone()];
    (bob.points.hit, bob.points.mana, bob.points.moves) = (9_000, 9_000, 9_000);
    let mut cid = someone(CID);
    cid.in_room = 31_999;
    let god = Save {
        trust: 9,
        god_info: [1, -1],
        // What gods read of the log is missing: `Part::GodsLog`.
        log_flags: 0,
        in_room: 0,
        ..someone(GOD)
    };
    let dee = Save {
        trust: 9,
        ..someone(DEE)
    };
    let story = History::new("commands", seed, city)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .player(GOD, god, false)
        .player(DEE, dee, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(GOD)
        // Dee only looks at the menu.
        .connects(DEE, &[DEE, PASSWORD, "", "0"])
        .step(
            "what is there",
            &[
                (ANN, "look"),
                (ANN, "look dummy"),
                (ANN, "examine bob"),
                (ANN, "exits"),
                (BOB, "scan"),
                (BOB, "farlook dummy"),
                (GOD, "where"),
                (GOD, "where dummy"),
            ],
            12,
        )
        .step(
            "what they are and have",
            &[
                (ANN, "inventory"),
                (ANN, "equipment"),
                (ANN, "gold"),
                (ANN, "score"),
                (ANN, "affects"),
                (BOB, "attribute"),
                (BOB, "points"),
                (BOB, "levels"),
                (BOB, "allspells"),
                (BOB, "allskills"),
                (GOD, "wizhelp"),
                (GOD, "name"),
            ],
            12,
        )
        .step(
            "they size each other up",
            &[
                (ANN, "consider bob"),
                (ANN, "consider self"),
                (ANN, "consider nobody"),
                (ANN, "consider dummy"),
                (ANN, "pkill on"),
                (ANN, "pkill stat"),
                // Nobody is meant by what somebody types.
                (BOB, "emote waves at $N"),
                (BOB, ": bows"),
                (BOB, "score"),
            ],
            9,
        )
        .step(
            "the door",
            &[(ANN, "open door"), (ANN, "unlock door"), (ANN, "open door")],
            5,
        )
        .step(
            "bob is behind it",
            &[(BOB, "east"), (ANN, "farlook bob")],
            4,
        )
        .step(
            "they lock it",
            &[
                (BOB, "west"),
                (ANN, "look"),
                (ANN, "close door"),
                (ANN, "lock door"),
            ],
            6,
        )
        .step(
            "ann lets things go",
            &[(ANN, "drop thing"), (ANN, "drop 10 coins")],
            4,
        )
        .step(
            "bob has them",
            &[(BOB, "take thing"), (BOB, "get coins"), (BOB, "drop all")],
            5,
        )
        .step(
            "ann puts one away",
            &[
                (ANN, "get all"),
                (ANN, "put thing bag"),
                (ANN, "put thing bag"),
                (ANN, "get thing bag"),
            ],
            6,
        )
        .step(
            "ann has enough of them",
            &[
                (ANN, "donate bag"),
                (ANN, "donate bag"),
                (ANN, "junk thing"),
                (ANN, "junk thing"),
            ],
            6,
        )
        .step(
            "they talk",
            &[
                (ANN, "say hello"),
                (ANN, "rpsay hello"),
                (ANN, "ask bob why"),
                (ANN, "whisper bob psst"),
                (ANN, "tell bob where"),
                (BOB, "yawn"),
                (BOB, "smile ann"),
                (BOB, "insult ann"),
                (BOB, "pose"),
                // Without paper, which comes with the letters.
                (GOD, "write"),
            ],
            14,
        )
        .step("bob answers", &[(BOB, "reply here")], 3)
        .step(
            "the channels",
            &[
                (ANN, "channels"),
                (ANN, "rumor hear me"),
                (ANN, "shout hear me"),
                (BOB, "deafen"),
                (ANN, "rumor bob is deaf"),
                (BOB, "rumor I am not"),
                (BOB, "deafen"),
                (GOD, "qcontrol"),
            ],
            10,
        )
        .step(
            "they are a group",
            &[
                (BOB, "follow ann"),
                (ANN, "group"),
                (ANN, "group bob"),
                (ANN, "gtell now"),
                (ANN, "split 10"),
                // It obeys nobody. Nobody can charm yet.
                (ANN, "order dummy smile"),
                (ANN, "order followers smile"),
                (BOB, "group"),
                (ANN, "lose bob"),
                (BOB, "follow bob"),
            ],
            12,
        )
        .step(
            "a god writes the news",
            &[
                (GOD, "fsave"),
                (GOD, "fedit news"),
                (GOD, "look out, it rains.@"),
                (GOD, "fedit report"),
                (GOD, "fsave"),
            ],
            7,
        )
        .step(
            "they read",
            &[
                (ANN, "help"),
                (ANN, ENOUGH),
                (ANN, "help look"),
                (ANN, ENOUGH),
                (ANN, "commands"),
                (ANN, ENOUGH),
                (ANN, "time"),
                (ANN, "weather"),
                (ANN, "terrain"),
                (BOB, "helptopics"),
                (BOB, ENOUGH),
                (BOB, "news"),
                (BOB, ENOUGH),
                (BOB, "motd"),
                (BOB, ENOUGH),
                (GOD, "imotd"),
                (GOD, ENOUGH),
            ],
            12,
        )
        .step(
            "they read on",
            &[
                (ANN, "info"),
                (ANN, ENOUGH),
                (ANN, "credits"),
                (ANN, ENOUGH),
                (BOB, "policy"),
                (BOB, ENOUGH),
                (BOB, "zonehelp"),
                (BOB, ENOUGH),
                (BOB, "twstory"),
                (BOB, ENOUGH),
            ],
            8,
        );
    let each = COMMANDS.iter();
    each.fold(story, |story, (name, lines)| told(story, name, lines))
        .step(
            "they stay or go",
            &[
                (ANN, "afk"),
                (ANN, "say back"),
                (BOB, "qui"),
                (BOB, "buy"),
                (BOB, "save"),
                (GOD, "quit"),
            ],
            8,
        )
        // It ends before the hour in which plants grow, as they do not yet: `Part::Plants`.
        .step("time passes", &[], 200)
        .stop()
}

/// The bounds of every other number are known, or nothing would compare them.
fn names_its_bounds(there: &Record) {
    let drawn = there.observed.iter().filter_map(|(_, seen)| match seen {
        Ok(Value::Draws(drawn)) => Some(drawn),
        _ => None,
    });
    let (bounded, bare): (Vec<_>, Vec<_>) = drawn.flatten().partition(|one| one.between.is_some());
    assert!(!bounded.is_empty(), "no number has bounds");
    let places: BTreeSet<_> = bare.iter().map(|one| one.place.function.as_str()).collect();
    let new: Vec<_> = places.iter().filter(|it| !BARE.contains(it)).collect();
    assert!(new.is_empty(), "nobody knows between what {new:?} draws");
}

/// Tells it to both servers, and says what differs and nobody knows of. If nothing does, what the server
/// in Rust wrote to its log comes back as well.
fn tell(history: &History) -> (Seen, String) {
    let [there, here] = std::thread::scope(|scope| {
        let there = scope.spawn(|| record(history, &Side::of(Build::Normal)));
        let here = record(history, &Side::of(Build::Port));
        [there.join().expect("the server in C++ failed"), here]
    });
    let known = |finding: &Finding| {
        let Finding::Differs { at, part, .. } = finding else {
            return None;
        };
        let is_known = |(file, _): &(&str, &str)| at.field == FILES && part == file;
        KNOWN.iter().position(is_known)
    };
    let all = findings(&there, &here);
    let is_needed: BTreeSet<usize> = all.iter().filter_map(known).collect();
    let new: Vec<_> = all.iter().filter(|one| known(one).is_none()).collect();
    if let Some(first) = new.first().map(|one| one.at()) {
        if let Some((pulse, typed)) = history.typed_before(first) {
            println!("In pulse {pulse} {typed}.");
        }
        let in_the_same = new.iter().filter(|one| one.at().pulse == first.pulse);
        for finding in in_the_same.take(12) {
            println!("{finding}");
        }
        for (side, record) in [("C++", &there), ("Rust", &here)] {
            let file = record.world.root.join("record");
            fs::write(&file, record.dump()).unwrap();
            println!("{side}: {}", file.display());
        }
    }
    let (name, seed) = (history.name, history.seed);
    assert!(new.is_empty(), "{name} {seed}: {} differences", new.len());
    for (place, (what, why)) in KNOWN.iter().enumerate() {
        let is_needed = is_needed.contains(&place);
        assert!(is_needed, "no longer different: {what} ({why})");
    }
    // Only there: see `interpose/asked.cc`.
    if cfg!(target_arch = "x86_64") {
        names_its_bounds(&there);
    }
    let log = here.world.log();
    there.world.delete();
    here.world.delete();
    (here.seen, log)
}

/// Tells it with each seed. What the server in Rust came to and does not do yet is this, no more and no
/// less: whoever ports a part takes it off the list. The logs come back as well, one after the other.
fn tell_all(story: impl Fn(u64) -> History, not_yet: &[&str]) -> (Seen, String) {
    let unknown: Vec<_> = story(1)
        .commands()
        .map(|line| line.split(' ').next().unwrap_or_default().to_owned())
        // A number is for the menu.
        .filter(|word| word.parse::<u32>().is_err() && Command::find(word.as_bytes()).is_none())
        .collect();
    assert_eq!(unknown, [""; 0], "are no commands");
    let (mut all, mut logs) = (Seen::default(), String::new());
    for seed in SEEDS {
        let (seen, log) = tell(&story(seed));
        logs += &log;
        all.called.extend(seen.called);
        all.missing.extend(seen.missing);
    }
    let missing: Vec<&str> = all.missing.iter().map(String::as_str).collect();
    assert_eq!(missing, not_yet, "is not ported yet");
    (all, logs)
}

/// Monsters that have their turns, and nobody to fight: a cleric, a mage, a druid, one who reads minds, a thief
/// and a dog.
const WITH_PROCEDURES: [i32; 6] = [790, 1507, 780, 787, 9102, 9008];

/// All of these are with the guards, and nobody can leave.
fn company(label: &str) -> World {
    let resets = WITH_PROCEDURES.map(|kind| format!("M 0 {kind} 1 {GUARDS}"));
    let world = world_with(label, &resets.each_ref().map(String::as_str));
    edit(&world, "tinyworld.wld", GUARDS, |room| {
        with_ways(room, "012345", &[])
    });
    world
}

/// Two have gold that the thief likes, and one of them sleeps.
fn turns_of_monsters(seed: u64) -> History {
    let rich = |name| {
        let mut save = in_room(GUARDS, name);
        save.points.gold = 50_000;
        save
    };
    History::new("monsters", seed, company)
        .player(ANN, rich(ANN), false)
        .player(BOB, rich(BOB), false)
        .log_in(ANN)
        .log_in(BOB)
        .step("bob sleeps", &[(ANN, "look"), (BOB, "sleep")], 3)
        .step("they have their turns", &[], 330)
        .step(
            "what is left",
            &[
                (ANN, "look"),
                (ANN, "score"),
                (ANN, "consider elrond"),
                (BOB, "wake"),
                (BOB, "score"),
            ],
            6,
        )
        .stop()
}

/// One deals with the bank of the city, writes on the board there, and walks to the grocer. Two are wanted
/// for killing players: now and then the bank sends somebody after them, but there is nobody for level 50.
fn trade(seed: u64) -> History {
    const PKILLER: i32 = 1 << 3;
    let mut ann = in_room(BANK, ANN);
    ann.points.gold = 1000;
    ann.objects = vec![key()];
    let wanted = |name, level| {
        let mut save = in_room(BANK, name);
        save.flags |= PKILLER;
        (save.level, save.max_level) = ([level; 16], [level; 16]);
        save
    };
    let [bob, cid] = [(BOB, 5), (CID, 50)].map(|(name, level)| wanted(name, level));
    let often = [(BOB, "balance"), (CID, "balance")].repeat(40);
    History::new("trade", seed, city)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .step(
            "the bank",
            &[
                (ANN, "balance"),
                (ANN, "deposit 2000"),
                (ANN, "deposit 900"),
                (ANN, "withdraw 901"),
                (ANN, "withdraw 100"),
                (ANN, "list"),
            ],
            8,
        )
        .step("the wanted", &often, 42)
        .step(
            "ann writes on the board",
            &[
                (ANN, "look at board"),
                (ANN, "read 1"),
                (ANN, "write for friends"),
            ],
            5,
        )
        .step(
            "nobody else has a pen",
            &[(BOB, "write for all"), (ANN, "look out, it rains.@")],
            4,
        )
        .step(
            "bob writes",
            &[
                (BOB, "read 1"),
                (BOB, "remove 1"),
                (BOB, "write of the rain"),
                (BOB, "look up"),
            ],
            6,
        )
        // What there is of the text is on the board.
        .hangs_up(BOB, 3)
        .step(
            "what is there",
            &[
                (ANN, "look at board"),
                (ANN, "read 1"),
                (ANN, "read 2"),
                (ANN, "remove 2"),
            ],
            6,
        )
        .step("to the grocer", &[(ANN, "down"), (ANN, "down")], 6)
        .step(
            "the grocer",
            &[
                (ANN, "balance"),
                (ANN, "list"),
                (ANN, "buy crown"),
                (ANN, "buy torch"),
                (ANN, "value torch"),
                (ANN, "sell torch"),
                (ANN, "sell torch"),
                (ANN, "sell key"),
                (ANN, "cast 'light'"),
                (ANN, "down"),
            ],
            12,
        )
        .step(
            "the chests",
            &[
                (ANN, "get all misc"),
                (ANN, "donate thing"),
                (ANN, "get thing misc"),
            ],
            5,
        )
        .step("time passes", &[], 320)
        .stop()
}

/// Somebody who slept in this room, and is not hungry.
fn in_room(room: i32, name: &str) -> Save {
    Save {
        in_room: room,
        home: room,
        conditions: [0, 24, 24],
        ..plain_character(name)
    }
}

#[test]
fn comings_and_goings_are_the_same() {
    let not_yet = ["Part(Gmcp)", "Part(Lists)", "Part(Mail)", "Part(Readings)"];
    tell_all(comings_and_goings, &not_yet);
}

/// Which of these are never done in what was seen.
fn never_done(seen: &Seen, all: impl Iterator<Item = Called>) -> Vec<String> {
    let all: BTreeSet<_> = all.map(|what| format!("{what:?}")).collect();
    all.difference(&seen.called).cloned().collect()
}

/// Whoever connects a command to the server in Rust adds it to this story.
#[test]
fn commands_do_the_same() {
    let not_yet = [
        "Part(Gmcp)",
        "Part(Lists)",
        "Part(Mail)",
        "Part(Messages)",
        "Part(Readings)",
    ];
    assert!(
        COMMANDS.is_sorted_by_key(|(name, _)| name),
        "COMMANDS in conformance/tests/suite/stories.rs is in the order of the alphabet"
    );
    let (seen, _) = tell_all(commands, &not_yet);
    let is_command = |what: &Called| matches!(what, Called::Command(_));
    let never = never_done(&seen, Called::all().filter(is_command));
    assert!(
        never.is_empty(),
        "The server in Rust does these commands, and nothing compares them with C++: {never:?}. Give each \
         an entry in COMMANDS, in conformance/tests/suite/stories.rs. If it has one, it was refused there."
    );
}

/// What monsters do by themselves in peace. Each kind of procedure is compared by itself in
/// `procedures::turns`, and here it is seen that the server in Rust asks for them when the other one does.
#[test]
fn monsters_do_the_same() {
    let not_yet = ["Part(Gmcp)", "Part(Lists)", "Part(Mail)", "Part(Readings)"];
    tell_all(turns_of_monsters, &not_yet);
}

/// And whoever connects a procedure to this one.
#[test]
fn procedures_do_the_same() {
    let not_yet = ["Part(Gmcp)", "Part(Lists)", "Part(Mail)", "Part(Readings)"];
    let (seen, log) = tell_all(trade, &not_yet);
    let is_procedure = |what: &Called| matches!(what, Called::Procedure(_));
    let never = never_done(&seen, Called::all().filter(is_procedure));
    assert!(
        never.is_empty(),
        "The server in Rust does these procedures, and nothing compares them with C++: {never:?}. Give \
         each a step in a story in conformance/tests/suite/stories.rs."
    );
    // The bank sends them now and then, and 160 times in all somebody is wanted there.
    for line in [
        "Launching bounty hunter 12010",
        "Problem loading bounty hunter: 10760",
    ] {
        assert!(log.contains(line), "never in a log: {line}");
    }
}
