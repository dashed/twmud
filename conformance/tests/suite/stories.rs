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
//! A command or a procedure that the server in Rust does now gets a line in [`COMMANDS`], or in a story
//! of its own with what it needs, as [`trade`]:
//!
//! ```text
//! ("they eat", &[(ANN, "eat {thing:bread}"), (ANN, "eat {thing:sword}")]),
//! ```
//!
//! This is `eat bread` and `eat sword` here. [`dealt`](crate::dealt) deals the same lines out to anybody
//! in any order, with other things in the braces. Until somebody adds a line, [`commands_do_the_same`]
//! fails. It is not enough that the server knows the word: the command has to be done, and not refused
//! because of their level or because they lie there.
//!
//! The first number that is drawn differently changes all that are drawn later. So a failure says what
//! differs in the first pulse in which anything does, and what was typed last. Everything that was
//! observed is in the files that it names.

#![cfg(target_os = "linux")]

use std::collections::BTreeSet;
use std::fs;

use conformance::compare::{FILES, Finding, History, Side, findings, record};
use conformance::compile::Build;
use conformance::lockstep::Seen;
use conformance::playable::{PASSWORD, item, plain_character};
use conformance::save::{Object, Save};
use conformance::server::World;
use game::commands::Command;
use server::game::Called;

use crate::knowing::Changes;
use crate::sweep::{DUMMY, edit, toughen, with_ways};

pub const ANN: &str = "propann";
pub const BOB: &str = "propbob";
pub const CID: &str = "propcid";
pub const GOD: &str = "propgod";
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
pub const GUARDS: i32 = 3110;
const KEY: i16 = 3120;
const ROAD: i32 = 3111;
pub const PARK: i32 = 3112;
pub const BANK: i32 = 2638;
pub const GROCER: i32 = 3010;

/// The board where players write to each other. One hangs in the bank of this city.
const BOARD: i32 = 3096;

/// The first of those whom the bank sends after somebody.
const HUNTER: i32 = 12_010;

/// Any word ends a long text that somebody reads page by page. This one does no harm if they read none.
const ENOUGH: &str = "look";

/// A small city that nobody can leave. From the park it goes up to the bank and down to the grocer.
/// A monster stands with the guards that does nothing. The hunter does nothing either: what monsters do by
/// themselves is not in the server in Rust yet.
pub fn city(label: &str) -> World {
    let board = format!("O 0 {BOARD} 1 {BANK}");
    let world = world_with(label, &["M 0 545 1 3110", "M 0 3002 1 3010", &board]);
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
    leads(GROCER, "012345", &[('4', PARK)]);
    world
}

/// Who types what in a step of a story. What is in braces is something of this kind, and this one if
/// nobody deals.
type Lines = &'static [(&'static str, &'static str)];

/// Every command that the server in Rust does.
pub const COMMANDS: &[(&str, Lines)] = &[
    (
        "what is there",
        &[
            (ANN, "look"),
            (ANN, "look {who:dummy}"),
            (ANN, "examine {who:bob}"),
            (ANN, "exits"),
            (BOB, "scan"),
            (BOB, "farlook {who:dummy}"),
            (GOD, "where"),
            (GOD, "where {who:dummy}"),
        ],
    ),
    (
        "what they are and have",
        &[
            (ANN, "inventory"),
            (ANN, "equipment"),
            (ANN, "gold"),
            (ANN, "score"),
            (ANN, "affects"),
            (BOB, "attribute"),
            (BOB, "points"),
            (BOB, "levels {words:}"),
            (BOB, "allspells"),
            (BOB, "allskills {words:}"),
            (GOD, "wizhelp"),
            (GOD, "name {words:}"),
        ],
    ),
    (
        "they size each other up",
        &[
            (ANN, "consider {who:bob}"),
            (ANN, "consider {who:self}"),
            (ANN, "consider {who:nobody}"),
            (ANN, "consider {who:dummy}"),
            (ANN, "pkill on"),
            (ANN, "pkill stat"),
            // Nobody is meant by what somebody types.
            (BOB, "emote {words:waves at $N}"),
            (BOB, ": {words:bows}"),
            (BOB, "score"),
        ],
    ),
    (
        "the door",
        &[
            (ANN, "open {door:door}"),
            (ANN, "unlock {door:door}"),
            (ANN, "open {door:door}"),
        ],
    ),
    (
        "bob is behind it",
        &[(BOB, "{way:east}"), (ANN, "farlook {who:bob}")],
    ),
    (
        "they lock it",
        &[
            (BOB, "{way:west}"),
            (ANN, "look {way:east}"),
            (ANN, "close {door:door}"),
            (ANN, "lock {door:door}"),
        ],
    ),
    (
        "they talk",
        &[
            (ANN, "say {words:hello}"),
            (ANN, "rpsay {words:hello}"),
            (ANN, "ask {who:bob} {words:why}"),
            (ANN, "whisper {who:bob} {words:psst}"),
            (ANN, "tell {who:bob} {words:where}"),
            (BOB, "{social:yawn}"),
            (BOB, "{social:smile} {who:ann}"),
            (BOB, "insult {who:ann}"),
            (BOB, "pose"),
            // Without paper, which comes with the letters.
            (GOD, "write {words:}"),
        ],
    ),
    ("bob answers", &[(BOB, "reply {words:here}")]),
    (
        "the channels",
        &[
            (ANN, "channels"),
            (ANN, "{channel:rumor} {words:hear me}"),
            (ANN, "{channel:shout} {words:hear me}"),
            (BOB, "deafen"),
            (ANN, "{channel:rumor} {words:bob is deaf}"),
            (BOB, "{channel:rumor} {words:I am not}"),
            (BOB, "deafen"),
            (GOD, "qcontrol {who:}"),
        ],
    ),
    (
        "they are a group",
        &[
            (BOB, "follow {who:ann}"),
            (ANN, "group"),
            (ANN, "group {who:bob}"),
            (ANN, "gtell {words:now}"),
            (ANN, "split {number:10}"),
            // It obeys nobody. Nobody can charm yet.
            (ANN, "order {who:dummy} {line:smile}"),
            (ANN, "order followers {line:smile}"),
            (BOB, "group"),
            (ANN, "lose {who:bob}"),
            (BOB, "follow {who:bob}"),
        ],
    ),
    (
        "a god writes the news",
        &[
            (GOD, "fsave"),
            (GOD, "fedit news"),
            // Both words are commands as well, for whoever writes nothing.
            (GOD, "look out, it rains.@"),
            (GOD, "fedit report"),
            (GOD, "fsave"),
        ],
    ),
    (
        "they read",
        &[
            (ANN, "help"),
            (ANN, ENOUGH),
            (ANN, "help {words:look}"),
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
    ),
    (
        "they read on",
        &[
            (ANN, "info"),
            (ANN, ENOUGH),
            (ANN, "credits"),
            (ANN, ENOUGH),
            (BOB, "policy"),
            (BOB, ENOUGH),
            (BOB, "zonehelp {number:}"),
            (BOB, ENOUGH),
            (BOB, "twstory"),
            (BOB, ENOUGH),
        ],
    ),
    (
        "they stay or go",
        &[
            (ANN, "afk"),
            (ANN, "say {words:back}"),
            (BOB, "qui"),
            (BOB, "buy {thing:}"),
            (BOB, "save"),
            (GOD, "quit"),
        ],
    ),
];

pub const AT_THE_BANK: Lines = &[
    (ANN, "balance"),
    (ANN, "deposit {number:2000}"),
    (ANN, "deposit {number:900}"),
    (ANN, "withdraw {number:901}"),
    (ANN, "withdraw {number:100}"),
    (ANN, "list"),
];

pub const AT_THE_BOARD: Lines = &[
    (ANN, "look at board"),
    (ANN, "read {number:1}"),
    (ANN, "write {words:for friends}"),
    (ANN, "look out, it rains.@"),
    (BOB, "read {number:1}"),
    (BOB, "remove {number:1}"),
];

pub const AT_THE_GROCER: Lines = &[
    (ANN, "balance"),
    (ANN, "list"),
    (ANN, "buy {thing:crown}"),
    (ANN, "buy {thing:torch}"),
    (ANN, "value {thing:torch}"),
    (ANN, "sell {thing:torch}"),
    (ANN, "sell {thing:torch}"),
    (ANN, "sell {thing:key}"),
    (ANN, "cast 'light'"),
];

/// Two parts of a line in turn: what stands there, and what is in braces, if there is any.
pub fn parts(line: &str) -> impl Iterator<Item = (&str, Option<(&str, &str)>)> {
    line.split_inclusive('}').map(|part| {
        let Some((before, braces)) = part.split_once('{') else {
            return (part, None);
        };
        let braces = braces.strip_suffix('}').and_then(|it| it.split_once(':'));
        (before, Some(braces.expect("{kind:one}")))
    })
}

/// These lines as they stand there, and time for what the last one takes.
fn told(story: History, name: &str, lines: Lines) -> History {
    let as_it_stands = |line| -> String {
        let parts = parts(line).map(|(text, one)| [text, one.map_or("", |(_, one)| one)].concat());
        parts.collect()
    };
    let lines = lines.iter().map(|(who, line)| (*who, as_it_stands(line)));
    let lines: Vec<_> = lines.collect();
    let lines: Vec<_> = lines
        .iter()
        .map(|(who, line)| (*who, line.as_str()))
        .collect();
    let pulses = most_of_one(&lines) + 3;
    story.step(name, &lines, pulses)
}

/// How many lines whoever types most has.
pub fn most_of_one(lines: &[(&str, &str)]) -> usize {
    let of = |who| lines.iter().filter(|(one, _)| *one == who).count();
    lines.iter().map(|(who, _)| of(*who)).max().unwrap_or(0)
}

/// Three mortals and a god who slept in these rooms for an hour. One has the key of the guards, and one
/// had more of everything than they can have.
pub fn people(story: History, rooms: [i32; 4]) -> History {
    let [mut ann, mut bob, cid, god] = {
        let mut rooms = rooms.into_iter();
        [ANN, BOB, CID, GOD].map(|name| Save {
            in_room: rooms.next().unwrap(),
            home: GUARDS,
            ..in_room(GUARDS, name)
        })
    };
    ann.objects = vec![key()];
    ann.points.gold = 1000;
    (bob.points.hit, bob.points.mana, bob.points.moves) = (9_000, 9_000, 9_000);
    let god = Save {
        trust: 9,
        god_info: [1, -1],
        // What gods read of the log is missing: `Part::GodsLog`.
        log_flags: 0,
        ..god
    };
    story
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .player(GOD, god, false)
}

/// Rooms where nobody can sleep: one that is gone from the world, and 0, which means none.
pub const GONE: i32 = 31_999;
pub const NONE: i32 = 0;

fn commands(seed: u64) -> History {
    let dee = Save {
        trust: 9,
        ..in_room(GUARDS, DEE)
    };
    let story = History::new("commands", seed, city);
    let story = people(story, [GUARDS, GUARDS, GONE, NONE])
        .player(DEE, dee, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(GOD)
        // Dee only looks at the menu.
        .connects(DEE, &[DEE, PASSWORD, "", "0"]);
    let story = COMMANDS
        .iter()
        .fold(story, |story, (name, lines)| told(story, name, lines));
    story.step("time passes", &[], 320).stop()
}

/// The first pulse in which the servers were not the same, and the worlds of both to look at.
pub struct Different {
    pub text: String,
    worlds: [World; 2],
}

impl Different {
    pub fn delete(self) {
        self.worlds.into_iter().for_each(World::delete);
    }
}

/// What is left of a story that both servers told in the same way.
pub struct Told {
    pub seen: Seen,
    /// What each of them knew, the one in C++ first.
    pub changes: [Changes; 2],
}

/// Tells it to both servers. Whatever differs and nobody knows of is an error.
pub fn tell(history: &History) -> Result<Told, Different> {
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
    let mut text = String::new();
    if let Some(first) = new.first().map(|one| one.at()) {
        if let Some((pulse, typed)) = history.typed_before(first) {
            text += &format!("In pulse {pulse} {typed}.\n");
        }
        let in_the_same = new.iter().filter(|one| one.at().pulse == first.pulse);
        for finding in in_the_same.take(12) {
            text += &format!("{finding}\n");
        }
    }
    for (place, (what, why)) in KNOWN.iter().enumerate() {
        if new.is_empty() && !is_needed.contains(&place) {
            text += &format!("no longer different: {what} ({why})\n");
        }
    }
    let seen = here.seen.clone();
    let changes = [&there, &here].map(|side| side.changes.clone());
    let worlds = [("C++", there), ("Rust", here)].map(|(side, record)| {
        if !text.is_empty() {
            let file = record.world.root.join("record");
            fs::write(&file, record.dump()).unwrap();
            text += &format!("{side}: {}\n", file.display());
        }
        record.world
    });
    if !text.is_empty() {
        return Err(Different { text, worlds });
    }
    worlds.into_iter().for_each(World::delete);
    Ok(Told { seen, changes })
}

/// Tells it with each seed. What the server in Rust came to and does not do yet is this, no more and no
/// less: whoever ports a part takes it off the list.
fn tell_all(story: impl Fn(u64) -> History, not_yet: &[&str]) -> Seen {
    let unknown: Vec<_> = story(1)
        .commands()
        .map(|line| line.split(' ').next().unwrap_or_default().to_owned())
        // A number is for the menu.
        .filter(|word| word.parse::<u32>().is_err() && Command::find(word.as_bytes()).is_none())
        .collect();
    assert_eq!(unknown, [""; 0], "are no commands");
    let mut all = Seen::default();
    for seed in SEEDS {
        let told = tell(&story(seed)).unwrap_or_else(|it| panic!("seed {seed}\n{}", it.text));
        all.called.extend(told.seen.called);
        all.missing.extend(told.seen.missing);
    }
    let missing: Vec<&str> = all.missing.iter().map(String::as_str).collect();
    assert_eq!(missing, not_yet, "is not ported yet");
    all
}

/// Of the door of the guards.
fn key() -> Object {
    Object {
        vnum: KEY,
        type_flag: 18,
        ..item(0, -1)
    }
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
    let story = History::new("trade", seed, city)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID);
    let story = told(story, "the bank", AT_THE_BANK)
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
        .step("to the grocer", &[(ANN, "down"), (ANN, "down")], 6);
    let story = told(story, "the grocer", AT_THE_GROCER);
    story.step("time passes", &[], 320).stop()
}

/// Something breaks in the server. Everybody in the game has a new save beside their last one: whoever
/// plays, whoever has lost their link, and a god. Whoever is at the menu has none.
fn crash(seed: u64) -> History {
    people(
        History::new("crash", seed, city),
        [GUARDS, PARK, GONE, GUARDS],
    )
    .log_in(ANN)
    .log_in(BOB)
    .log_in(GOD)
    .connects(CID, &[CID, PASSWORD, ""])
    .step(
        "they walk",
        &[(ANN, "open door"), (BOB, "west"), (ANN, "rumor hear me")],
        9,
    )
    .hangs_up(BOB, 5)
    .step("time passes", &[], 45)
    .crash()
}

/// Nobody types anything for so long that they are taken to the void, and learn there. One is in the middle
/// of a message for a board, one has lost their link, and a god does not count as idle. It takes hours of
/// the game, so plants grow as well.
fn waiting(seed: u64) -> History {
    const HOUR: usize = 300;
    let story = History::new("waiting", seed, city);
    let story = people(story, [BANK, PARK, GONE, GUARDS])
        .log_in(ANN)
        .log_in(BOB)
        .log_in(GOD)
        .step(
            "one stays, one goes",
            &[(ANN, "write for later"), (ANN, "look up"), (BOB, "look")],
            4,
        )
        .hangs_up(BOB, 5);
    let hours = (0..19).fold(story, |story, _| story.step("an hour", &[], HOUR));
    hours
        .step(
            "in the void",
            &[(ANN, "look"), (GOD, "look"), (ANN, "say me")],
            5,
        )
        .log_in(BOB)
        .step("where they were", &[(BOB, "look"), (BOB, "points")], 5)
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

#[test]
fn a_crash_leaves_the_same_saves() {
    let not_yet = [
        "Part(Gmcp)",
        "Part(Lists)",
        "Part(Mail)",
        "Part(Messages)",
        "Part(Readings)",
        "Part(SpecialProcedures)",
    ];
    tell_all(crash, &not_yet);
}

#[test]
fn whoever_waits_goes_to_the_same_void() {
    let not_yet = [
        "Part(Gmcp)",
        "Part(Lists)",
        "Part(Mail)",
        "Part(Messages)",
        "Part(Readings)",
        "Part(SpecialProcedures)",
    ];
    tell_all(waiting, &not_yet);
}

/// Each of these has been done in what was seen.
fn are_done(seen: &Seen, all: impl Iterator<Item = Called>) {
    let all: BTreeSet<_> = all.map(|what| format!("{what:?}")).collect();
    let never: Vec<_> = all.difference(&seen.called).collect();
    assert_eq!(never, [""; 0], "are never done");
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
        "Part(SpecialProcedures)",
    ];
    let seen = tell_all(commands, &not_yet);
    let is_command = |what: &Called| matches!(what, Called::Command(_));
    are_done(&seen, Called::all().filter(is_command));
}

/// And whoever connects a procedure to this one.
#[test]
fn procedures_do_the_same() {
    let not_yet = [
        "Part(Gmcp)",
        "Part(Lists)",
        "Part(Mail)",
        "Part(Readings)",
        "Part(SpecialProcedures)",
    ];
    let seen = tell_all(trade, &not_yet);
    let is_procedure = |what: &Called| matches!(what, Called::Procedure(_));
    are_done(&seen, Called::all().filter(is_procedure));
}
