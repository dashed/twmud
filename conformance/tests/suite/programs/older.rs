//! The older language: every check and every letter, and programs that nobody wrote.

use std::collections::BTreeSet;

use ephyra::Source;

use super::generated::{OUTCOMES, cases, note};
use super::scene::{Hints, scene};
use super::{GUARD, OTHER_GUARD, ROOM, anna, bert};
use crate::{cover, reaches};
use conformance::programs::both::both;
use conformance::programs::host::Reached;
use conformance::programs::play::{Event, Fire, Known, Owner, Place, Request};
use conformance::programs::tables::Room;
use game::world::flags::{AffectFlags, MonsterFlags, RoomFlags};

const LOAF: i64 = 3010;
/// A monster that is shipped without programs.
const DUMMY: i64 = crate::sweep::DUMMY as i64;

/// The guard has these programs in the older language, each of which begins with [`BEGIN`] and
/// waits for a word of its own. She sees what Anna does to `target`, `c3` or `i2`, and acts on it,
/// once for each program.
fn acts(commands: &[String], target: &str) -> Vec<Request> {
    let program = |(place, commands): (usize, &String)| {
        let commands = format!("{BEGIN}\n{commands}");
        Request::Old(GUARD, "act_prog", word(place), commands)
    };
    let mut scene: Vec<Request> = commands.iter().enumerate().map(program).collect();
    scene.extend([
        Request::Mob(GUARD, ROOM),
        anna(),
        Request::Mob(OTHER_GUARD, ROOM),
        Request::Item(LOAF, Place::Held(1)),
        Request::Item(LOAF, Place::Room(ROOM)),
        Request::Set(1, "gold", "100".into()),
        Request::Set(3, "master", "2".into()),
        Request::Set(3, "fighting", "2".into()),
    ]);
    for place in 0..commands.len() {
        let act = Fire::Act {
            mob: 1,
            actor: 2,
            item: 1,
            target: target.into(),
            text: format!("anna {}", word(place)),
        };
        scene.extend([act, Fire::Who("acts", 1)].map(Request::Fire));
    }
    scene
}

/// What a player looks like who is in the shape of a monster that nobody can kill.
const IMMORTAL_SHAPE: u64 =
    MonsterFlags::ISNPC.0 | MonsterFlags::POLYSELF.0 | MonsterFlags::IMMORTAL.0;

/// The same with the guard and whoever acts as the shapes of two players.
fn in_shapes(mut scene: Vec<Request>) -> Vec<Request> {
    for request in &mut scene {
        if matches!(request, Request::Player { .. }) {
            *request = Request::Mob(OTHER_GUARD, ROOM);
        }
    }
    let is_set = |request: &Request| matches!(request, Request::Set(..));
    let place = scene.iter().position(is_set).unwrap();
    let players = [
        bert(),
        anna(),
        Request::Set(4, "shape", "1".into()),
        Request::Set(5, "shape", "2".into()),
        // Who is immortal is said by their own trust, and not by the flag of a monster.
        Request::Set(1, "trust", "58".into()),
        Request::Set(2, "act", IMMORTAL_SHAPE.to_string()),
    ];
    scene.splice(place..place, players);
    scene
}

fn word(place: usize) -> String {
    format!("waves{place}")
}

/// The first thing that each program here does, to see that it began.
const BEGIN: &str = "say begin";

/// How often programs had somebody do this line.
fn count(reached: &Reached, line: &str) -> usize {
    let lines = reached.lines.iter();
    lines.filter(|other| *other == line.as_bytes()).count()
}

/// Every check about everybody it can be asked about, with every operator and a few values. Each is
/// in a program of its own, as some end the program.
#[test]
fn every_check_answers_as_the_server_does() {
    let arguments = [
        "$i", "$n", "$t", "$r", "$o", "$p", "$x", "", "i", "3010", "bread", "anna", "$n,seen",
        "$i,$n", "$t,$n", "$n,$i", "4n", "3i",
    ];
    let tests = [
        "", " == 0", " == 1", " != 1", " > 0", " < 50", " >= 2", " <= 2", " & 1", " | 1",
        " == anna", " != anna", " != zoe", " ! 1", " / Anna", " !/ nn", " / ", " !/ ", " ==", " =",
    ];
    // Nobody is safe in this room.
    let wild = {
        let rooms = &both().tables.rooms;
        let is_wild = |room: &Room| !RoomFlags(room.flags).has(RoomFlags::PEACEFUL);
        *rooms.iter().find(|(_, room)| is_wild(room)).unwrap().0
    };
    // What some checks ask for, and nobody is by themselves.
    let others = [
        Request::Set(2, "trust", "58".into()),
        Request::Set(2, "aff", "4".into()),
        Request::Set(3, "align", "-1000".into()),
        Request::Set(3, "aff", AffectFlags::CHARM.0.to_string()),
        Request::Variable("c2".into(), "seen".into(), "0:2".into()),
    ];
    let mut one_sided = Vec::new();
    for name in game::program::old::checks().chain(["nosuch"]) {
        let (mut yes, mut no) = (0, 0);
        for argument in arguments {
            let program = |test| {
                format!("if {name}({argument}){test}\nsay yes\nelse\nsay no\nendif\nsay end\n")
            };
            let programs = tests.map(program);
            let target = if argument == "$p" { "i2" } else { "c3" };
            let scene = acts(&programs, target);
            let mut other = scene.clone();
            let ends = other.iter().position(|is| matches!(is, Request::Fire(_)));
            other.splice(ends.unwrap()..ends.unwrap(), others.clone());
            for request in &mut other {
                if let Request::Mob(_, room) | Request::Player { room, .. } = request {
                    *room = wild;
                }
            }
            for scene in [in_shapes(scene.clone()), scene, other] {
                let reached = both().same(1, &scene);
                let is = format!("{name}({argument})");
                assert_eq!(count(&reached, BEGIN), tests.len(), "{is}");
                let answers = [count(&reached, "say yes"), count(&reached, "say no")];
                assert_eq!(answers[0] + answers[1], count(&reached, "say end"), "{is}");
                yes += answers[0];
                no += answers[1];
            }
        }
        if yes == 0 || no == 0 {
            one_sided.push((name, yes > 0));
        }
    }
    // The server takes for true what it does not know.
    assert_eq!(one_sided, [("nosuch", true)]);
}

/// Every letter behind a `$`, with and without somebody or something that it can mean.
#[test]
fn every_letter_means_what_it_means_in_the_server() {
    let letters = (33..127_u8).map(char::from);
    let commands: Vec<String> = letters.map(|letter| format!("say ${letter}.\n")).collect();
    let commands = [commands.concat()];
    let targets = ["c3", "c2", "c1", "c9", "i2", "i1", "i9"];
    let targets = targets.map(|target| [(target, false), (target, true)]);
    for (target, are_shapes) in targets.concat() {
        for gone in [None, Some(Event::Gone(2)), Some(Event::Lost(1))] {
            let mut scene = acts(&commands, target);
            if are_shapes {
                scene = in_shapes(scene);
            }
            let is = format!("{target} {are_shapes} {gone:?}");
            // They leave with the first line.
            if let Some(gone) = gone {
                scene.insert(scene.len() - 1, Request::When(1, gone));
            }
            let reached = both().same(1, &scene);
            assert_eq!(reached.lines.len(), 1 + (33..127).count(), "{is}");
        }
    }
}

/// A monster waits for an item by all of its names. One without any is what each of them waits for.
#[test]
fn an_item_without_a_name_is_what_a_monster_waits_for() {
    for (names, is_awaited) in [("bread", true), ("sword bread", false), ("", true)] {
        let program = Request::Old(GUARD, "give_prog", "some bread".into(), BEGIN.into());
        let history = [
            program,
            Request::Mob(GUARD, ROOM),
            anna(),
            Request::Item(LOAF, Place::Held(1)),
            Request::Names(1, names),
            Request::Fire(Fire::Three("give", 1, 2, 1)),
        ];
        let reached = both().same_or_nothing(1, &history);
        assert_eq!(count(&reached, BEGIN), usize::from(is_awaited), "{names}");
    }
}

/// A program in the older language.
fn old_program(g: &mut Source, depth: usize, code: &mut String) {
    let checks: Vec<&str> = game::program::old::checks().collect();
    for _ in 0..g.int(1..4) {
        if depth == 0 || g.bool_with(0.55) {
            let command = g.pick(&[
                "say hello $n",
                "smile $n",
                "say $N $t $T $r $R",
                "say $e $m $s $j $k $l",
                "mppurge $n",
                "say $o $O $p $P",
                "say $i $I",
                "",
                "say $E $M $S $J $K $L",
                "drop $a$A",
            ]);
            code.push_str(command);
            code.push('\n');
            continue;
        }
        let check = |g: &mut Source| {
            let argument = g.pick(&["$n", "$n", "$i", "$t", "$r", "$o", "$p", "3010", "50"]);
            let test = g.pick(&[
                "", " == 1", " != 0", " > 10", " < 50", " == anna", " == 3010",
            ]);
            format!("{}({argument}){test}", g.pick(&checks))
        };
        code.push_str(&format!("if {}\n", check(g)));
        if g.bool_with(0.3) {
            code.push_str(&format!("or {}\n", check(g)));
        }
        old_program(g, depth - 1, code);
        if g.bool_with(0.4) {
            code.push_str("else\n");
            old_program(g, depth - 1, code);
        }
        if !g.bool_with(0.03) {
            code.push_str("endif\n");
        }
    }
}

/// Triggers with an argument for which they always start, or nearly.
const TRIGGERS: [(&str, &str); 13] = [
    ("speech_prog", "hi anna"),
    ("act_prog", "hi"),
    ("entry_prog", "101"),
    ("rand_prog", "101"),
    ("greet_prog", "101"),
    ("all_greet_prog", "101"),
    ("fight_prog", "101"),
    ("death_prog", "101"),
    ("health_prog", "150"),
    ("give_prog", "all"),
    ("bribe_prog", "50"),
    ("spell_prog", "all"),
    ("weather_prog", "all"),
];

/// Three programs of a monster without others that all wait for the same. Some triggers run each of them, and others
/// the first. Whoever leaves with the first command ends it for the others.
#[test]
fn a_trigger_starts_each_or_the_first() {
    let says = |trigger, argument: &str, word: &str| {
        Request::Old(DUMMY, trigger, argument.into(), format!("say {word}\n"))
    };
    let people = [
        Request::Mob(DUMMY, ROOM),
        anna(),
        Request::Item(LOAF, Place::Held(2)),
    ];
    let run = |programs: &[Request], begins: &str, leaves: Option<Known>| {
        let gone = leaves.map(|who| Request::When(1, Event::Gone(who)));
        let act = Fire::Act {
            mob: 1,
            actor: 2,
            item: 1,
            target: "c1".into(),
            text: "anna hi".into(),
        };
        let fires = match begins {
            "speech_prog" => vec![Fire::Said("speech", 2, "hi anna".into())],
            "act_prog" => vec![act, Fire::Who("acts", 1)],
            "entry_prog" => vec![Fire::Who("entry", 1)],
            "rand_prog" => vec![Fire::Who("random", 1)],
            "fight_prog" => vec![Fire::Two("fight", 1, 2)],
            "death_prog" => vec![Fire::Two("death", 1, 2)],
            "health_prog" => vec![Fire::Two("health", 1, 2)],
            "give_prog" => vec![Fire::Three("give", 1, 2, 1)],
            "bribe_prog" => vec![Fire::Three("bribe", 1, 2, 100)],
            "spell_prog" => vec![Fire::Three("spell", 1, 2, 1)],
            "weather_prog" => vec![Fire::Two("weather", 1, 8)],
            _ => vec![Fire::Who("greet", 2)],
        };
        let fires = fires.into_iter().map(Request::Fire);
        // The last that is made is the first of the server's list.
        let programs = programs.iter().rev().cloned();
        let history: Vec<Request> = programs
            .chain(people.clone())
            .chain(gone)
            .chain(fires)
            .collect();
        let reached = both().same(1, &history);
        let lines = reached
            .lines
            .iter()
            .map(|line| String::from_utf8_lossy(line));
        lines.collect::<Vec<_>>().join(", ")
    };
    const ALL: &str = "say one, say two, say three";
    let mut observations = Vec::new();
    for (trigger, argument) in TRIGGERS {
        let programs = ["one", "two", "three"].map(|word| says(trigger, argument, word));
        let runs_all = [
            "greet_prog",
            "all_greet_prog",
            "rand_prog",
            "spell_prog",
            "weather_prog",
        ];
        // Nobody is needed for the last two but the guard.
        let without_anna = ["rand_prog", "weather_prog"].contains(&trigger);
        let of = |all| if all { ALL } else { "say one" };
        let runs_all = runs_all.contains(&trigger);
        let full_out = run(&programs, trigger, None);
        assert_eq!(full_out, of(runs_all), "{trigger}");
        assert_eq!(run(&programs, trigger, Some(1)), "say one", "{trigger}");
        let lines = run(&programs, trigger, Some(2));
        assert_eq!(lines, of(without_anna), "{trigger}");
        if let Some(short) = trigger.strip_suffix("_prog") {
            observations.push(conformance::inventory::behavior::Observation::paired(
                "old mob program",
                short,
                "programs::older::a_trigger_starts_each_or_the_first",
                format!("mob {DUMMY} {trigger}"),
                trigger,
                full_out.clone(),
                full_out,
            ));
        }
    }
    // Just this monster stands for its last words. Anna stays in her seat.
    let last = "if position($i) == 8\nsay I stand\nendif\n\
                if position($n) == 6\nsay You sit\nendif\n";
    let history = [
        Request::Old(DUMMY, "death_prog", "101".into(), last.into()),
        Request::Mob(DUMMY, ROOM),
        anna(),
        Request::Set(2, "pos", "6".into()),
        Request::Fire(Fire::Two("death", 1, 2)),
    ];
    let reached = both().same(1, &history);
    assert_eq!(count(&reached, "say I stand"), 1);
    assert_eq!(count(&reached, "say You sit"), 1);
    // Whoever sees them come greets them, and does not ask twice.
    let both_kinds = [
        says("all_greet_prog", "101", "any"),
        says("greet_prog", "101", "seen"),
    ];
    assert_eq!(run(&both_kinds, "greet_prog", None), "say seen");
    conformance::inventory::behavior::shows_behaviors(
        "programs::older::a_trigger_starts_each_or_the_first",
        &observations,
    );
}

/// A program runs if a number from 1 to 100 is less than its chance: with 1 it never does, and with 101
/// always.
#[test]
fn a_chance_of_one_is_none() {
    const TIMES: usize = 1000;
    let chances = ["1", "2", "100", "101"];
    let programs = chances.map(|chance| {
        let says = format!("say {chance}\n");
        Request::Old(DUMMY, "rand_prog", chance.into(), says)
    });
    let mut history = programs.to_vec();
    history.push(Request::Mob(DUMMY, ROOM));
    history.extend(vec![Request::Fire(Fire::Who("random", 1)); TIMES]);
    let reached = both().same(1, &history);
    let [one, two, hundred, always] =
        chances.map(|chance| count(&reached, &format!("say {chance}")));
    assert_eq!((one, always), (0, TIMES));
    assert!(two > 0 && hundred < TIMES, "{two}, {hundred}");
}

/// Which spells a `spell_prog` takes for harmful, for healing, and for one that is all around: each
/// number, also some behind the last.
#[test]
fn a_spell_is_what_the_server_takes_it_for() {
    let kinds = ["offensive", "defensive", "areafx", "heal"];
    let program = |kind: &str| {
        let line = format!("say {kind}\n");
        Request::Old(GUARD, "spell_prog", kind.into(), line)
    };
    let mut history: Vec<Request> = kinds.map(program).into();
    history.extend([Request::Mob(GUARD, ROOM), anna()]);
    let spells = -1..=400;
    let casts = spells.map(|spell| Request::Fire(Fire::Three("spell", 1, 2, spell)));
    history.extend(casts);
    let reached = both().same(1, &history);
    for kind in kinds {
        let line = format!("say {kind}").into_bytes();
        assert!(reached.lines.contains(&line), "no spell is {kind}");
    }
}

#[test]
fn generated_programs_do_the_same() {
    let inputs = |g: &mut Source| {
        let (trigger, mut argument) = *g.pick(&TRIGGERS);
        // All of the text, and not one of the words.
        if trigger == "speech_prog" && g.bool() {
            argument = "p hi there";
        }
        let mut code = String::new();
        old_program(g, 3, &mut code);
        let hints = Hints {
            words: vec!["anna".into(), "hi".into(), "hi there".into()],
            items: vec![LOAF],
            sights: vec!["hi".into()],
            old_triggers: BTreeSet::from([trigger]),
            ..Hints::default()
        };
        let mut history = scene(g, Owner::Mob, GUARD, &hints, &both().tables);
        history.insert(0, Request::Old(GUARD, trigger, argument.into(), code));
        (g.int(0..u64::MAX), history)
    };
    // Each of them has to do something, or nothing has been compared for it.
    let outcomes: Vec<&str> = OUTCOMES
        .into_iter()
        .chain(TRIGGERS.map(|(trigger, _)| trigger))
        .collect();
    reaches(&outcomes, cases(300), inputs, |(seed, history)| {
        let reached = both().same_or_nothing(seed, &history);
        note(&reached);
        if let Some(Request::Old(_, trigger, ..)) = history.first() {
            cover(reached.did_something(), *trigger);
        }
    });
}
