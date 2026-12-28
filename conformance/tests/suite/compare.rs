//! One history on two servers is observed to be the same on both, and each kind of difference
//! is found where it is (src/compare.rs).
//!
//! The candidate is the server in which the rules in `rules/` decide, until COMPARE_CANDIDATE
//! names another.

#![cfg(target_os = "linux")]

use conformance::asked::Asked;
use conformance::compare::{
    DRAWS, FILES, Finding, History, RUNNING, Record, Reviewed, SAVE, SERVER, Side, TEXT,
    Value as Observed, compare, findings, judge, record, unexplained,
};
use conformance::compile::Build;
use conformance::lockstep::{Calls, Fault, Held, Kind, Outside, Seen};
use conformance::playable::character;
use conformance::save::{Affect, Save};
use conformance::server::World;
use ephyra::Source;
use game::random::generators::{Given, Library};
use rules_bridge::KEPT;
use serde_json::{Value, json};
use spock_trace::{Coverage, CoverageSuite, Spec, Trace};

use crate::side_by_side;
use crate::sweep::{ARENA, DUMMY, KNOWN_UNDEFINED, QUIET_ROOM, edit, quiet_world, toughen};

const ANN: &str = "propann";
const BOB: &str = "propbob";
const CID: &str = "propcid";
const GOD: &str = "propgod";

/// Fountain Square.
const SQUARE: i32 = 3005;

/// `CONFORMANCE_SEED` runs one seed instead of these.
fn seeds(usual: std::ops::RangeInclusive<u64>) -> Vec<u64> {
    match Asked::ConformanceSeed.number() {
        Some(seed) => vec![seed],
        None => usual.collect(),
    }
}

/// Someone with these hit points, sober, and the rest from the seed.
pub(crate) fn someone(seed: u64, home: i32, hit: i32, max_hit: i32) -> Save {
    let mut save = character(&mut Source::new(seed, 30));
    save.home = home;
    save.points.hit = hit;
    save.points.max_hit = max_hit;
    save.points.moves = 100;
    save.conditions = [0, 24, 24];
    save
}

/// Two players on the square: one walks, cannot walk, talks and saves. The other is drunk and
/// goes wherever `xrand.c` says. Then the server restarts, and they look at what is left.
fn walk(seed: u64) -> History {
    let mut drunk = someone(seed * 10 + 1, SQUARE, 20, 20);
    drunk.conditions = [24, 24, 24];
    let steps = [(BOB, "north"); 4];
    History::new("walk", seed, World::new)
        .player(ANN, someone(seed * 10, SQUARE, 20, 20), true)
        .player(BOB, drunk, false)
        .log_in(ANN)
        .log_in(BOB)
        .step("ann speaks", &[(ANN, "say hello there")], 3)
        .step("ann walks", &[(ANN, "east")], 3)
        .step("ann cannot walk", &[(ANN, "east")], 3)
        .step("bob staggers", &steps, 8)
        .step("ann saves", &[(ANN, "save")], 3)
        .step("time passes", &[], 320)
        .restart()
        .log_in(ANN)
        .log_in(BOB)
        .step(
            "they read",
            &[(ANN, "score"), (BOB, "score"), (ANN, "look")],
            3,
        )
        .stop()
}

/// One fights a monster and dies of it, in every state that there is on the way, while a second looks on.
/// A third lies stunned, and gets up at the next tick of the game. Then those two kill the monster together.
///
/// None of it hangs on what is drawn:
///
/// - A blow of the monster takes one hit point, or two if it is a critical one. No state is of fewer than
///   three (`rules::position`), so Bob comes into each. He begins with one, and whoever lies there is hit by
///   every blow (`HitOrMiss`). The monster has 120, and he is dead after twelve, or after some more if a
///   tick helps him up.
/// - Ann hits with every blow (`chance_to_hit` is above 100), and each hurts by 5 at least: 4 for her strength
///   and 1 for her bare hands. She has sixteen rounds for the 60 hit points of the monster. Bob is far too
///   weak to kill it before.
fn fight(seed: u64) -> History {
    fn world(name: &str) -> World {
        let world = quiet_world(name);
        edit(&world, "tinyworld.mob", DUMMY, |monster| {
            let monster = toughen(monster);
            let (once, strong) = ("2 0 0 A 1", "50 20 -30 30000 1d1+0");
            assert!(monster.contains(once) && monster.contains(strong));
            let twice = monster.replace(once, "2 0 0 A 2");
            twice.replace(strong, "2 20 20 60 1d1+0")
        });
        world
    }
    let mut ann = someone(seed * 10, ARENA, 60, 60);
    (ann.level, ann.max_level) = ([50; 16], [50; 16]);
    // Strength is 18/100, and dexterity 18.
    (ann.abilities[0], ann.abilities[1], ann.abilities[4]) = (18, 100, 18);
    let mut bob = someone(seed * 10 + 1, ARENA, 1, 10);
    (bob.level, bob.max_level) = ([1; 16], [1; 16]);
    bob.abilities[0] = 3;
    for who in [&mut ann, &mut bob] {
        // One die with two sides, and no weapon.
        (who.points.bhnum, who.points.bhsize) = (0, 0);
        who.objects.clear();
    }
    History::new("fight", seed, world)
        .player(ANN, ann, true)
        .player(BOB, bob, true)
        .player(CID, someone(seed * 10 + 2, ARENA, -1, 10), false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .step("bob attacks", &[(BOB, "hit dummy")], 40)
        .step("bob tries to get up", &[(BOB, "stand"), (CID, "stand")], 4)
        .step("ann looks on", &[(ANN, "look")], 60)
        .step("time passes", &[(ANN, "look")], 620)
        .step(
            "ann and cid strike",
            &[(ANN, "hit dummy"), (CID, "hit dummy")],
            200,
        )
        .step(
            "they look",
            &[(ANN, "look"), (BOB, "score"), (CID, "score")],
            4,
        )
        .restart()
        .log_in(ANN)
        .log_in(BOB)
        .step("they read", &[(ANN, "score"), (BOB, "score")], 4)
        .stop()
}

/// A steed, and one of the monsters of the world whose position is 10, which does not exist, each with
/// the name that finds it.
const HORSE: (&str, &str) = ("3012", "horse");
const NOWHERE: (&str, &str) = ("9518", "beardog");
/// What `look` shows of it in that position, and of nobody in another.
const NOWHERE_LOOKS: &str = "A beardog, part of Guild security, snarls, and leaps at you.";
/// One for each answer of the rule for positions. That the server and Rust give the same for every number
/// is proved in `equal::position`. Here is seen that the server asks the one that it was built with.
const WOUNDS: [(&str, &str); 4] = [
    ("0", "stunned"),
    ("-3", "incapacitated"),
    ("-6", "mortally wounded"),
    ("-11", "dead"),
];

/// A god wounds and heals somebody on a horse, somebody who is paralysed, a third, and a monster, so
/// that they come to lie in each way that there is, and looks at them each time. Then
/// time passes, in which the stunned heal. All of it happens again after a restart.
fn wounds(seed: u64) -> History {
    let mortal = |n, hit| {
        let mut save = someone(seed * 10 + n, QUIET_ROOM, hit, 20);
        save.title.clear();
        save.affects.clear();
        save.class = 0x7ff;
        save.level = [0; 16];
        save.level[..11].fill(20);
        save.max_level = save.level;
        save.skills = vec![(90, 0); 200]; // riding among them
        save
    };
    let mut god = mortal(0, 20);
    god.trust = 9;
    god.god_info = [1, -1]; // position, and every command group
    // PLR_NOHASSLE: the monster that they wound attacks whom it sees, whenever it has its turn, and would be
    // shown in a fight, or be dead.
    god.flags |= 1 << 5;
    let mut paralysed = mortal(2, 20);
    paralysed.affects = vec![Affect {
        kind: 64, // SPELL_PARALYSIS
        duration: 500,
        modifier: 0,
        location: 0,
        bitvector: 0x4000, // AFF_PARALYSIS
    }];
    let mut history = History::new("wounds", seed, quiet_world)
        .player(GOD, god, true)
        .player(ANN, mortal(1, 20), true)
        .player(BOB, paralysed, true)
        .player(CID, mortal(3, 20), false);
    for round in ["before", "after"] {
        for who in [GOD, ANN, BOB, CID] {
            history = history.log_in(who);
        }
        let load = format!("load mob {}", HORSE.0);
        let mount = format!("mount {}", HORSE.1);
        history = history
            .step(&format!("{round}: a horse"), &[(GOD, &load)], 4)
            .step(&format!("{round}: ann mounts"), &[(ANN, &mount)], 12);
        for hit in WOUNDS.map(|(hit, _)| hit).into_iter().chain(["5"]) {
            let lines = [ANN, BOB, CID].map(|who| format!("@set hitpts {who} {hit}"));
            let mut typed: Vec<_> = lines.iter().map(|line| (GOD, line.as_str())).collect();
            typed.push((GOD, "look"));
            history = history.step(&format!("{round}: at {hit}"), &typed, 5);
        }
        // Stunned, on the horse and paralysed, until the game heals them by itself.
        let lines = [ANN, BOB, CID].map(|who| format!("@set hitpts {who} -1"));
        let typed: Vec<_> = lines.iter().map(|line| (GOD, line.as_str())).collect();
        history = history
            .step(&format!("{round}: stunned"), &typed, 4)
            .step(&format!("{round}: time heals"), &[], 310)
            .step(&format!("{round}: healed"), &[(GOD, "look")], 3);
        // Where only the god is.
        let there = format!("goto {ARENA}");
        history = history.step(&format!("{round}: elsewhere"), &[(GOD, &there)], 3);
        let (number, name) = NOWHERE;
        let load = format!("load mob {number}");
        let typed = [(GOD, load.as_str()), (GOD, "look")];
        history = history.step(&format!("{round}: a {name}"), &typed, 3);
        for hit in ["1", "-4", "5"] {
            let set = format!("@set hitpts {name} {hit}");
            let typed = [(GOD, set.as_str()), (GOD, "look")];
            history = history.step(&format!("{round}: the {name} at {hit}"), &typed, 3);
        }
        history = match round {
            "before" => history.restart(),
            _ => history.stop(),
        };
    }
    history
}

fn same(history: &History, test: &str) -> Record {
    let sides = [Build::Normal, Build::Candidate].map(Side::of);
    let records = compare(history, &sides[0], &sides[1], &[]);
    let [reference, candidate] = records.unwrap_or_else(|text| panic!("{text}"));
    if !Asked::CompareCandidate.is_set() {
        same_calls(&reference, &candidate);
    }
    draws_from_the_library(&reference, history.seed as u32);
    reference.world.shows_commands(test);
    candidate.world.shows_commands(test);
    candidate.world.delete();
    reference
}

/// `game::random` has the numbers that a whole server drew with `random` and `rand`, one by one.
/// After a restart the seed is the next one.
fn draws_from_the_library(record: &Record, seed: u32) {
    let draws = record
        .observed
        .iter()
        .filter_map(|(at, value)| match value {
            Ok(Observed::Draws(draws)) => Some(draws.iter().map(move |drawn| (at, drawn))),
            _ => None,
        });
    let (mut library, mut next) = (Library::seeded(seed), seed.wrapping_add(1));
    let mut count = 0;
    for (at, drawn) in draws.flatten() {
        let Given::Bits(bits) = drawn.given else {
            continue;
        };
        count += 1;
        if library.draw() != bits {
            library = Library::seeded(next);
            next = next.wrapping_add(1);
            assert_eq!(library.draw(), bits, "{at}: number {count}, {drawn}");
        }
    }
    assert!(count > 1_000, "only {count} numbers");
}

fn total(calls: &Calls) -> (u64, u64) {
    let rust = calls.rust.map_or(0, |answers| answers.iter().sum());
    (calls.cpp.unwrap_or(0), rust)
}

/// The rule was asked as often on both sides, in every pulse: in C++ on the first, in Rust alone
/// on the second. A server that says it is the Rust one, and has the C++ rule, plays the same.
fn same_calls(cpp: &Record, rust: &Record) {
    assert_eq!(cpp.calls.len(), rust.calls.len());
    for (a, b) in cpp.calls.iter().zip(&rust.calls) {
        assert!(
            a.cpp.is_some() && a.rust.is_none(),
            "not the C++ rule: {a:?}"
        );
        assert!(
            b.rust.is_some() && b.cpp.is_none(),
            "not the Rust rule: {b:?}"
        );
        assert_eq!(total(a).0, total(b).1, "{a:?}, {b:?}");
    }
    assert!(
        rust.calls.iter().any(|calls| total(calls).1 > 0),
        "never asked"
    );
}

/// What `who` read in the step with this name, without colours.
fn read(record: &Record, history: &History, who: &str, step: &str) -> String {
    let n = history.steps.iter().rposition(|s| s.name == step).unwrap();
    plain(&record.text_of(who, n))
}

fn plain(text: &str) -> String {
    let mut parts = text.split("\x1b[");
    let first = parts.next().unwrap().to_owned();
    parts.fold(first, |all, part| {
        all + part.split_once('m').unwrap_or_default().1
    })
}

/// The C++ test build used on the Mac must itself agree with the
/// ordinary Linux server. Check the calls and actual dispatches too.
fn observed_game(history: &History, reference: &Record) {
    let game = record(history, &Side::of(Build::Observed));
    if let Some(first) = findings(reference, &game).first() {
        panic!("{first}");
    }
    assert_eq!(reference.calls, game.calls);
    assert!(game.calls.iter().any(|one| one.cpp.is_some()));
    let ran = reference.world.handled();
    assert!(!ran.is_empty());
    assert_eq!(ran, game.world.handled());
    draws_from_the_library(&game, history.seed as u32);
    game.world.delete();
}

#[test]
fn two_players_walk_talk_and_save_the_same() {
    for seed in seeds(1..=1) {
        let history = walk(seed);
        let record = same(&history, "compare::two_players_walk_talk_and_save_the_same");
        observed_game(&history, &record);
        // It did what it is there for.
        for (who, step, text) in [
            (BOB, "ann speaks", "Propann says 'hello there'"),
            (BOB, "ann walks", "Propann leaves east."),
            (ANN, "ann cannot walk", "Alas, you cannot go that way..."),
            (ANN, "ann saves", "Saving."),
            (ANN, "they read", "You are Propann"),
            (BOB, "they read", "You are Propbob"),
        ] {
            let seen = read(&record, &history, who, step);
            assert!(
                seen.contains(text),
                "seed {seed}, {step}: {text:?} not in {seen:?}"
            );
        }
        record.world.delete();
    }
}

#[test]
fn a_fight_goes_the_same() {
    for seed in seeds(1..=1) {
        let history = fight(seed);
        let record = same(&history, "compare::a_fight_goes_the_same");
        observed_game(&history, &record);
        let steps = history.steps.iter().map(|step| &step.name);
        let seen: String = steps
            .clone()
            .map(|step| read(&record, &history, ANN, step))
            .collect();
        for end in [
            "Propbob is stunned.",
            "Propbob is incapacitated.",
            "Propbob is mortally wounded.",
            "Propbob is dead! R.I.P.",
            "Chryseis, slave of Agamemnon is dead! R.I.P.",
        ] {
            assert!(seen.contains(end), "seed {seed}: {end:?} not in {seen}");
        }
        // What Ann reads of Bob's state, he reads as well, and every blow before it.
        for (step, name) in steps.enumerate() {
            let [ann, bob] = [ANN, BOB].map(|who| plain(&record.text_of(who, step)));
            for (others, own) in [
                ("Propbob is stunned.", "You're stunned."),
                ("Propbob is incapacitated.", "You are incapacitated."),
                ("Propbob is mortally wounded.", "You are mortally wounded."),
                ("Propbob is dead!", "You are dead!"),
            ] {
                let [seen, told] = [(&ann, others), (&bob, own)].map(|(t, s)| t.matches(s).count());
                assert_eq!(seen, told, "seed {seed}, {name}: {own}\n{bob}");
            }
        }
        let up = read(&record, &history, CID, "they look");
        assert!(up.contains("you are standing"), "seed {seed}: {up:?}");
        record.world.delete();
    }
}

/// The reference; the candidate; the server that asks both rules, and has the sanitizers too;
/// and the two that change over from one rule to the other at a restart, so that each finds the
/// saves of the other. All five play the same.
#[test]
fn every_wound_is_the_same_whoever_decides() {
    use Build::{Both, Candidate, Normal, Rust};
    let mut sides = vec![Side::of(Normal), Side::of(Candidate)];
    if !Asked::CompareCandidate.is_set() {
        sides.extend([
            Side::changing(Normal, Rust),
            Side::changing(Rust, Normal),
            Side::of(Both),
        ]);
    }
    for seed in seeds(1..=1) {
        let history = wounds(seed);
        let runs = sides.iter().map(|side| {
            let run: Box<dyn FnOnce() -> Record + Send> = Box::new(|| record(&history, side));
            run
        });
        let records = side_by_side(runs.collect());
        let (reference, others) = records.split_first().unwrap();
        for (side, other) in sides[1..].iter().zip(others) {
            judge(&history, reference, other, &[])
                .unwrap_or_else(|text| panic!("{:?}, then {:?}: {text}", side.build, side.then));
        }
        each_answer_was_given(&history, reference);
        if let [rust, to_rust, from_rust, both] = others {
            same_calls(reference, rust);
            // Both of the halves, up to the pulse in which the server stops and from there on.
            let again = |calls: &[Calls]| calls[1].cpp < calls[0].cpp;
            let half = 1 + reference.calls.windows(2).position(again).unwrap();
            assert_eq!(to_rust.calls[..half], reference.calls[..half]);
            assert_eq!(to_rust.calls[half..], rust.calls[half..]);
            assert_eq!(from_rust.calls[..half], rust.calls[..half]);
            assert_eq!(from_rust.calls[half..], reference.calls[half..]);
            for ((cpp, rust), both) in reference.calls.iter().zip(&rust.calls).zip(&both.calls) {
                assert_eq!((both.cpp, both.rust), (cpp.cpp, rust.rust));
            }
            // What the sanitizers saw since the restart, but for what is known of the C++.
            let mut reports = records.last().unwrap().world.sanitizer_reports();
            reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
            assert_eq!(reports, Vec::<String>::new());
            // Dead, mortally wounded, incapacitated, stunned, standing, mounted, as they were.
            for calls in [&rust.calls[half - 1], rust.calls.last().unwrap()] {
                let answers = calls.rust.unwrap();
                let given = answers.iter().enumerate().filter(|(_, times)| **times > 0);
                let given: Vec<usize> = given.map(|(answer, _)| answer).collect();
                assert_eq!(given, [0, 1, 2, 3, 8, 9, KEPT], "{answers:?}");
            }
        }
        for record in records {
            record.world.delete();
        }
    }
}

/// What the god saw is what the hit points make of each of them, before the restart and after.
fn each_answer_was_given(history: &History, record: &Record) {
    let sees = |step: &str, who: &str, how: &str| {
        let seen = read(record, history, GOD, step);
        let line = seen.lines().find(|line| line.contains(who));
        assert!(
            line.is_some_and(|line| line.contains(how)),
            "seed {}, {step}: {who} {how:?} not in {seen:?}",
            history.seed
        );
    };
    for round in ["before", "after"] {
        for (hit, how) in WOUNDS {
            for who in ["Propann", "Propbob", "Propcid"] {
                sees(
                    &format!("{round}: at {hit}"),
                    who,
                    &format!("is lying here, {how}."),
                );
            }
        }
        // Healed by a god, and by the game itself as time passes.
        for step in ["at 5", "healed"] {
            let step = format!("{round}: {step}");
            sees(&step, "Propann", "is here, riding A small horse.");
            sees(&step, "Propbob", "is lying here, stunned.");
            sees(&step, "Propcid", "is standing here.");
        }
        let (_, name) = NOWHERE;
        sees(&format!("{round}: a {name}"), NOWHERE_LOOKS, "");
        let at = |hit| format!("{round}: the {name} at {hit}");
        sees(&at("1"), NOWHERE_LOOKS, "");
        sees(&at("-4"), name, "is lying here, incapacitated.");
        sees(&at("5"), name, "is standing here.");
    }
}

/// Where a finding is: the step, who, and the field, or that something is missing there.
fn place(finding: &Finding) -> (&str, &str, &str, bool) {
    let (at, missing) = match finding {
        Finding::Differs { at, .. } => (at, false),
        Finding::Incomplete { at, .. } => (at, true),
    };
    (&at.step_name, &at.who, at.field, missing)
}

/// Five servers, each with one defect, beside one without.
#[test]
fn each_kind_of_difference_is_found_where_it_is() {
    let history = walk(1);
    let reference = record(&history, &Side::of(Build::Normal));
    // The defect is made at the first chance from the start of this step on.
    let with = |step: &str, kind: Kind| {
        let fault = Fault {
            pulse: history.pulse_of(step),
            kind,
        };
        let candidate = record(&history, &Side::with(Build::Normal, fault));
        let found = findings(&reference, &candidate);
        println!("{step}: {} findings\n{}", found.len(), found[0]);
        candidate.world.delete();
        found
    };
    let ann = || ANN.to_owned();

    // What Bob should hear goes to Ann. Nothing else in the game changes.
    let found = with(
        "ann speaks",
        Kind::WrongRecipient {
            from: 2,
            to: 1,
            text: "Propann says 'hello there'".to_owned(),
        },
    );
    assert_eq!(place(&found[0]), ("ann speaks", ANN, TEXT, false));
    let places: Vec<_> = found.iter().map(place).collect();
    assert!(places.contains(&("ann speaks", BOB, TEXT, false)));
    assert!(places.iter().all(|p| (p.0, p.2) == ("ann speaks", TEXT)));

    // It is found where it is drawn, before anybody sees what comes of it.
    let found = with("time passes", Kind::ExtraDraw);
    assert_eq!(place(&found[0]), ("time passes", SERVER, DRAWS, false));

    // One bit of the gold in the bank, which no command here shows: all that is on a screen,
    // before and after the restart, stays the same.
    let (_, fields) = history.players[0]
        .save
        .as_ref()
        .unwrap()
        .encode_with_fields();
    let offset = fields.iter().find(|f| f.name == "bank").unwrap().start;
    let saved = with("the server stops", Kind::SavedBit { who: ann(), offset });
    assert_eq!(place(&saved[0]), ("the server stops", ANN, SAVE, false));
    assert!(matches!(&saved[0], Finding::Differs { part, .. } if part == "bank#0"));
    assert!(saved.iter().all(|f| [SAVE, FILES].contains(&place(f).2)));

    // What is not there cannot be read, and that is not the same as a difference.
    let found = with("the server stops", Kind::LostSave { who: ann() });
    assert_eq!(place(&found[0]), ("the server stops", ANN, SAVE, true));

    // What the server would have done after a crash is missing too.
    let found = with("ann saves", Kind::Crash);
    assert_eq!(place(&found[0]), ("ann saves", SERVER, RUNNING, false));
    let rest = &found[found.len() - 2..];
    assert_eq!(place(&rest[0]), ("ann saves", SERVER, RUNNING, true));
    assert_eq!(place(&rest[1]), ("ann saves", SERVER, DRAWS, true));

    reviewed_findings_are_exact(&history, &saved);
    a_missing_read_is_found(reference, &history);
}

/// Anybody can connect to a port, and the server takes everybody in. It must not count as a
/// player, nor move one to a later pulse.
#[test]
fn a_stranger_changes_nothing() {
    let history = History::new("stranger", 1, World::new)
        .player(ANN, someone(1, SQUARE, 20, 20), true)
        .player(BOB, someone(2, SQUARE, 20, 20), false)
        .log_in(ANN)
        .log_in(BOB)
        .step("they read", &[(ANN, "score"), (BOB, "score")], 3)
        .stop();
    let stranger = Fault {
        pulse: 1,
        kind: Kind::Stranger,
    };
    let disturbed = Side::with(Build::Normal, stranger);
    let records = compare(&history, &Side::of(Build::Normal), &disturbed, &[]);
    for record in records.unwrap_or_else(|text| panic!("{text}")) {
        record.world.delete();
    }
}

/// One run of the harness and a server, in which two players and strangers connect and type at
/// random, as spec/lockstep.spock tells it.
fn recorded(seed: u64) -> Vec<(&'static str, Value, Value)> {
    const NAMES: [&str; 2] = ["ann", "bob"];
    let mut g = Source::new(seed, 30);
    let world = World::new("lockstep");
    let outside = Outside {
        time: 1_750_000_000,
        seed: 1,
    };
    let (mut held, _) = Held::start(&world, Build::Normal, outside, None);
    let mut steps = vec![("init", json!([]), json!({}))];
    let mut strangers = 0;
    // For each player, how many bytes there were after each time that they sent something.
    let mut sent: Vec<Vec<u64>> = Vec::new();
    let mut heard = [0; 2];
    let mut gone = [false; 2];
    for pulse in 0..5 {
        let old = sent.len();
        for _ in 0..g.int(0..=2) {
            if strangers < 2 && g.bool() {
                strangers += 1;
                held.stranger();
                steps.push(("stranger", json!([]), json!({"strangers": strangers})));
            } else if sent.len() == old && old < 2 {
                held.connect(g.bool());
                sent.push(vec![0]);
                steps.push(("connect", json!([NAMES[old]]), json!({"connecting": true})));
            }
        }
        for (i, before) in sent.iter_mut().enumerate().take(old) {
            // On the last turn hang up any quiet line, after all earlier
            // input, including replies to telnet commands, has been read.
            if pulse == 4 && held.sent(i) == *before.last().unwrap() {
                held.hang_up(i);
                gone[i] = true;
                let state = json!({ format!("closing[{}]", NAMES[i]): true });
                steps.push(("hang_up", json!([NAMES[i]]), state));
                continue;
            }
            if g.bool() {
                // A name, and then no answer to "Did I get that right?": it asks for ever.
                held.send(i, ["propann", "propbob"][i]);
            }
            // The client also answers the server's telnet commands, unasked.
            if held.sent(i) > *before.last().unwrap() {
                before.push(held.sent(i));
                let state = json!({ format!("sent[{}]", NAMES[i]): before.len() });
                steps.push(("type_line", json!([NAMES[i]]), state));
            }
        }
        steps.push(("go", json!([]), json!({"phase": "Going"})));
        let report = held.pulse();
        let (mut found, mut read) = (json!({"ann": 0, "bob": 0}), json!({"ann": 0, "bob": 0}));
        for (i, received) in report.read.iter().enumerate() {
            let all = sent.get(i).map_or(&[][..], |s| s);
            assert_eq!(received.closed, gone[i], "did the server see the close?");
            let inputs = all.iter().filter(|&&n| n <= received.bytes).count();
            // The close counts only if the server saw it in this pulse.
            found[NAMES[i]] = json!(inputs + usize::from(received.closed));
        }
        for (i, name) in NAMES.iter().enumerate().take(sent.len()) {
            // What the server wrote in a pulse is one thing here, and heard when all of it is.
            let h = report.heard[i]
                .as_ref()
                .expect("the client heard the server");
            assert_eq!(h.closed, gone[i]);
            heard[i] += usize::from(!h.closed);
            read[name] = json!(heard[i]);
        }
        let let_in: Vec<_> = NAMES[..report.read.len()]
            .iter()
            .map(|n| json!({"One": n}))
            .collect();
        steps.push((
            "pulse_passes",
            json!([]),
            json!({"found": found, "let_in": let_in}),
        ));
        steps.push(("players_read", json!([]), json!({"heard": read})));
    }
    drop(held);
    world.delete();
    steps
}

/// The real harness and server do what the model does, in which a player's lines never get to
/// another pulse. The check can fail: a pulse that missed what was sent before it is refused.
#[test]
fn the_lockstep_is_the_one_in_the_model() {
    let spec = Spec::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/lockstep.spock"),
        Some("trace_design"),
    );
    let trace = |steps: &[(&str, Value, Value)]| {
        let trace = Trace::new();
        trace.init(steps[0].2.clone());
        for (action, args, state) in &steps[1..] {
            trace.step(action, args.as_array().unwrap().clone(), state.clone());
        }
        trace
    };
    let mut suite = CoverageSuite::new();
    let mut refused = 0;
    // Together these take every step of the model, so the seeds are not for choosing.
    for seed in 1..=4 {
        let mut steps = recorded(seed);
        let matched = spec.check(&trace(&steps));
        suite.record(&matched.unwrap_or_else(|e| panic!("seed {seed}: {e}\n{steps:#?}")));

        let late = steps
            .iter()
            .rposition(|(_, _, state)| state["found"]["ann"].as_u64() > Some(1));
        if let Some(late) = late {
            let found = &mut steps[late].2["found"]["ann"];
            *found = json!(found.as_u64().unwrap() - 1);
            let rejected = spec.assert_diverges(&trace(&steps));
            assert_eq!(rejected.line, Some(late as u32 + 1));
            refused += 1;
        }
    }
    // What a recording does not tell, the model fills in as it likes.
    let told = [
        "phase",
        "connecting",
        "strangers",
        "sent",
        "closing",
        "found",
        "let_in",
        "heard",
    ];
    suite.assert_coverage(&Coverage::new().require_all_actions().require_fields(told));
    assert!(refused > 0, "no recording to change");
}

/// A finding that was reviewed is explained, and only that one. When it is gone, somebody has
/// to look at the review again.
fn reviewed_findings_are_exact(history: &History, found: &[Finding]) {
    let texts: Vec<String> = found.iter().map(Finding::to_string).collect();
    let mut reviewed: Vec<Reviewed> = texts
        .iter()
        .map(|finding| Reviewed {
            history: history.name,
            seed: history.seed,
            finding,
            why: "the test makes it",
        })
        .collect();
    let left = |found: &[Finding], reviewed: &[Reviewed]| unexplained(history, found, reviewed);
    assert_eq!(left(found, &reviewed), Vec::<String>::new());
    // One more difference than was reviewed.
    assert_eq!(left(found, &reviewed[1..]), texts[..1]);
    // One that no longer happens.
    let gone = left(&found[1..], &reviewed);
    assert!(
        gone.len() == 1 && gone[0].contains("no longer found"),
        "{gone:?}"
    );
    // The same place with another value, or in another history.
    let other = texts[0].replace("candidate: [", "candidate: [9");
    reviewed[0].finding = &other;
    assert_eq!(left(found, &reviewed).len(), 2);
    reviewed[0].finding = &texts[0];
    reviewed[0].seed += 1;
    assert_eq!(left(found, &reviewed), texts[..1]);
}

/// A comparison that forgets to read something does not pass, whichever side forgets.
fn a_missing_read_is_found(whole: Record, history: &History) {
    let last = history.steps.len() - 1;
    let without = |record: &Record| {
        let mut observed = record.observed.clone();
        observed.retain(|(at, _)| (at.step, at.who.as_str(), at.field) != (last, ANN, SAVE));
        observed
    };
    let forgetful = Record {
        observed: without(&whole),
        calls: Vec::new(),
        seen: Seen::default(),
        bound: Vec::new(),
        log: String::new(),
        world: World::new("forgetful"),
    };
    for (found, side) in [
        (findings(&whole, &forgetful), "the candidate"),
        (findings(&forgetful, &whole), "the reference"),
    ] {
        assert_eq!(found.len(), 1);
        assert_eq!(place(&found[0]), ("the server stops", ANN, SAVE, true));
        assert!(found[0].to_string().contains(side), "{}", found[0]);
    }
    forgetful.world.delete();
    whole.world.delete();
}
