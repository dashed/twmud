//! The two languages in which monsters, items, rooms and zones are programmed.
//!
//! `drive/programs.c` is linked with the server's own objects, runs programs, and says each thing
//! that they ask of the rest of the game and do to it.

mod old_reader;
mod reader;

use std::ops::RangeInclusive;
use std::sync::{Mutex, MutexGuard, OnceLock};

use ephyra::Source;
use game::gods::Field;
use game::world::template;

use conformance::arrivals::login;
use conformance::compile::{Build, driver};
use conformance::effects::rust::{somebody, world};
use conformance::programs::both;
use conformance::programs::play::{Event, Fire, Original, Owner, Place, Request, from_hex};
use game::calendar::UnixTime;
use game::effects::Effects;
use game::effects::numbers::Numbers;
use game::world::live::player::Player;
use game::world::live::{Causes, Newcomer, OwnFlags, World};
use game::world::number::RoomNumber;
use rules::position::Position;

mod entries;
mod generated;
mod model;
mod older;
mod scene;

/// A monster, a player and a room without programs of their own.
const GUARD: i64 = 3009;
const OTHER_GUARD: i64 = 3010;
const ROOM: i64 = 3001;
/// Whoever was born in 1970 is older than any age that counts.
const NOW: UnixTime = UnixTime(1_750_000_000);

/// The shipped programs as text.
fn shipped() -> &'static template::Programs {
    &conformance::world::shipped().programs
}

/// A text with a few parts taken out, written twice, or one of `pieces` put into it, now and then as
/// often as `times` says.
fn damaged(g: &mut Source, text: &[u8], pieces: &[&str], times: RangeInclusive<usize>) -> Vec<u8> {
    let mut text = text.to_vec();
    for _ in 0..g.int(1..=4) {
        let from = g.int(0..=text.len());
        let to = g.int(from..=text.len().min(from + 200));
        match g.int(0..=2) {
            0 => drop(text.drain(from..to)),
            1 => {
                let twice = text[from..to].to_vec();
                text.splice(from..from, twice);
            }
            _ => {
                let many = g.bool_with(0.1);
                let times = if many { g.int(times.clone()) } else { 1 };
                let piece = g.pick(pieces).repeat(times);
                text.splice(from..from, piece.into_bytes());
            }
        }
    }
    text
}

/// The server with the sanitizers. It takes long to load, so all share one.
fn sanitized() -> MutexGuard<'static, Original> {
    static SERVER: OnceLock<Mutex<Original>> = OnceLock::new();
    let server =
        SERVER.get_or_init(|| Mutex::new(Original::start(&driver("programs", Build::Sanitize))));
    // Each history has a process of its own, so a failed test leaves it as it was.
    server
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn anna() -> Request {
    Request::Player {
        name: "anna",
        room: ROOM,
        sex: 2,
        level: 10,
    }
}

fn bert() -> Request {
    Request::Player {
        name: "bert",
        room: ROOM,
        sex: 1,
        level: 20,
    }
}

fn says(who: i64, said: &str) -> Request {
    Request::Fire(Fire::Said("speech2", who, said.into()))
}

/// The guard, who is the first character, and Anna, who is the second and says "hi". The guard
/// has these programs.
fn guard(text: &str) -> Vec<Request> {
    vec![
        Request::Program(Owner::Mob, GUARD, text.into()),
        Request::Mob(GUARD, ROOM),
        anna(),
        says(2, "hi"),
    ]
}

/// The same with one in the older language.
fn old_guard(code: &str) -> Vec<Request> {
    vec![
        Request::Old(GUARD, "speech_prog", "hi".into(), code.into()),
        Request::Mob(GUARD, ROOM),
        anna(),
        Request::Fire(Fire::Said("speech", 2, "hi".into())),
    ]
}

/// What a program has in the log, without who it was, and the commands that it gave.
fn said(lines: &[String]) -> Vec<String> {
    let mut said = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split(' ').collect();
        let text = |hex: &str| String::from_utf8(from_hex(hex)).unwrap();
        match words[..] {
            ["log" | "load", hex] => {
                let line = text(hex);
                said.push(line.split(" [").next().unwrap().to_owned());
            }
            ["?", "command", _, _, hex] => said.push(format!("> {}", text(hex))),
            _ => {}
        }
    }
    said
}

/// Plays histories on the server with the sanitizers, and compares what is said in each. No
/// memory may be used wrongly meanwhile.
fn check(histories: &[(&str, Vec<Request>, &[&str])]) {
    let mut original = sanitized();
    let mut wrong = Vec::new();
    for (name, history, expected) in histories {
        let before = original.said().len();
        let lines = original.play(1, history);
        let log = original.said()[before..].to_owned();
        let report = ["AddressSanitizer", "runtime error"]
            .iter()
            .find_map(|kind| log.lines().find(|line| line.contains(kind)));
        if let Some(report) = report {
            wrong.push(format!("{name}: {report}"));
        } else if lines.last().unwrap() != "over" || said(&lines) != *expected {
            wrong.push(format!(
                "{name}: {:#?}\n{}",
                said(&lines),
                lines.last().unwrap()
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    for (name, history, _) in histories {
        rust_does_the_same(name, history);
    }
}

/// Those in which the server finds no program that it can run.
const NOTHING_RUNS: [&str; 2] = ["words that are not there", "an end in a comment"];

/// With the server that has no sanitizers, which does what the other one did.
fn rust_does_the_same(name: &str, history: &[Request]) {
    let reached = both::both().in_rust(1, history, |host| host.with_live_handles().play());
    let runs = !NOTHING_RUNS.contains(&name);
    assert_eq!(reached.did_something(), runs, "{name}");
}

/// Patch 0108.
#[test]
fn a_value_is_taken_for_what_it_is() {
    let values = r#">speech_prog(any, me=$t, who=$n) {
 if("") {
  Log("an empty text is true")
 }
 %empty = ""
 if(!empty) {
  Log("an empty text is false")
 }
 if(who) {
  Log("somebody is true")
 }
 if(GetChar("nosuch") == GetChar("nosuch")) {
  Log("nobody is nobody")
 }
 if(who != me) {
  Log("two characters are not the same")
 }
 Log(Str(7 / 0))
 %y = (7 % 0)
 Log(Str(y))
 %y = (0 - 9223372036854775807) - 1
 %y /= 0 - 1
 Log(Str(y))
 Log(Str(1 << 65))
 %y -= "abc"
 Log(Str(y))
}
"#;
    check(&[(
        "values",
        guard(values),
        &[
            "an empty text is false",
            "somebody is true",
            "nobody is nobody",
            "two characters are not the same",
            "Division by 0",
            "0",
            "Division by 0",
            "0",
            "-9223372036854775808",
            "2",
            "MathAssign called with -=, and y was not numeric!",
            "-9223372036854775808",
        ],
    )]);
}

/// Patch 0144.
#[test]
fn a_program_goes_on_when_somebody_has_left() {
    let greets = r#">speech_prog(any, me=$t, who=$n) {
 [
  say hello
  smile
 ]
 Log(GetName(who))
 Log(GetName(me))
}
"#;
    let with = |command, event| {
        let mut history = guard(greets);
        history.insert(3, Request::When(command, event));
        history
    };
    let list = r#">speech_prog(any, me=$t, who=$n) {
 ForEachMobInRoom("other", GetInRoom(who)) {
  [
   say hello $other
  ]
 }
}
"#;
    let mut three = guard(list);
    three.splice(
        3..3,
        [
            Request::Mob(OTHER_GUARD, ROOM),
            Request::When(1, Event::Move(2, 3005)),
        ],
    );
    let to_all_who_follow = r#">speech_prog(any, me=$t, who=$n) {
 ForEachMobInGroup("other", who) {
  [
   say hello $other
  ]
 }
}
"#;
    // Both follow anna, and the next one stops as the first is greeted.
    let mut group = guard(to_all_who_follow);
    group.splice(
        3..3,
        [
            Request::Mob(OTHER_GUARD, ROOM),
            Request::Mob(OTHER_GUARD, ROOM),
            Request::Set(3, "master", "2".into()),
            Request::Set(4, "master", "2".into()),
            Request::When(1, Event::Follow(3, 0)),
        ],
    );
    let nested = r#">speech_prog(hi, me=$t) {
 [
  say hi
 ]
 Log(twice(2))
}
>twice(n) {
 return Str(n + n)
}
"#;
    let mut answers = guard(nested);
    answers.splice(
        1..1,
        [Request::Program(
            Owner::Mob,
            OTHER_GUARD,
            ">speech_prog(hello, me=$t) {\n Log(\"heard\")\n}\n".into(),
        )],
    );
    answers.splice(
        4..4,
        [
            Request::Mob(OTHER_GUARD, ROOM),
            Request::When(1, Event::Fire(Fire::Said("speech2", 1, "hello".into()))),
        ],
    );
    let eats = r#">wear_prog(100, me=$o, who=$n) {
 SendToChar("It crumbles.", who)
 LoadObjOnChar(who, 3010)
 Log(GetName(me))
}
"#;
    let loaf = vec![
        Request::Program(Owner::Object, 3010, eats.into()),
        anna(),
        Request::Item(3010, Place::Held(1)),
        Request::Fire(Fire::Two("wear", 1, 1)),
    ];
    let both_greet = ">greet_prog(100, me=$t, who=$n) {\n [\n  say Die, $who!\n ]\n}\n";
    let greeted = vec![
        Request::Program(Owner::Mob, GUARD, both_greet.into()),
        Request::Mob(GUARD, ROOM),
        Request::Mob(GUARD, ROOM),
        anna(),
        Request::When(1, Event::Gone(3)),
        Request::Fire(Fire::Who("greet2", 3)),
    ];
    // While a guard greets anna, bert comes, and the same program greets him.
    let twice = r#">greet_prog(100, me=$t, who=$n) {
 %name = GetName(who)
 [
  say Welcome, $name!
 ]
 Log(name)
 Log(both(who, me))
 [
  say $who again
 ]
}
>both(one, other) {
 return GetName(one) + " and " + GetName(other)
}
"#;
    let itself = vec![
        Request::Program(Owner::Mob, GUARD, twice.into()),
        Request::Mob(GUARD, ROOM),
        anna(),
        Request::Player {
            name: "bert",
            room: ROOM,
            sex: 1,
            level: 10,
        },
        Request::When(1, Event::Fire(Fire::Who("greet2", 3))),
        Request::Fire(Fire::Who("greet2", 2)),
    ];
    let crumbles = r#">wear_prog(100, me=$o, who=$n) {
 DoWith(who) {
  [
   say It crumbles!
  ]
 }
 SetName(me, "dust")
 Log(GetName(me))
}
"#;
    let crumbling = vec![
        Request::Program(Owner::Object, 3010, crumbles.into()),
        anna(),
        Request::Item(3010, Place::Held(1)),
        Request::When(1, Event::Lost(1)),
        Request::Fire(Fire::Two("wear", 1, 1)),
    ];
    let seen = vec![
        Request::Old(
            GUARD,
            "act_prog",
            "waves".into(),
            // A check about nobody ends the program.
            "say $n\nsay $o\nif ispc($n)\nsay $N\nendif\nsay $n\n".into(),
        ),
        Request::Mob(GUARD, ROOM),
        anna(),
        Request::Item(3010, Place::Held(2)),
        Request::Fire(Fire::Act {
            mob: 1,
            actor: 2,
            item: 1,
            target: "c2".into(),
            text: "anna waves".into(),
        }),
        // The guard smiles, and both leave before it thinks of what it has seen.
        Request::Program(
            Owner::Mob,
            GUARD,
            ">speech_prog(any, me=$t) {\n [\n  smile\n ]\n}\n".into(),
        ),
        Request::When(1, Event::Lost(1)),
        Request::When(1, Event::Gone(2)),
        says(2, "bye"),
        Request::Fire(Fire::Who("acts", 1)),
    ];
    let purges = vec![
        Request::Old(
            GUARD,
            "speech_prog",
            "hi".into(),
            "say $n\nif ispc($n)\nsay $N\nendif\nsay $n\n".into(),
        ),
        Request::Mob(GUARD, ROOM),
        anna(),
        Request::When(1, Event::Gone(2)),
        Request::Fire(Fire::Said("speech", 2, "hi".into())),
    ];
    check(&[
        (
            "the other one is gone",
            with(1, Event::Gone(2)),
            &["> say hello", "> smile", "", "morgue keeper"],
        ),
        (
            "the monster itself is gone",
            with(1, Event::Gone(1)),
            &[
                "> say hello",
                "No mob_parent found in literal (speech_prog)",
                "anna",
                "",
            ],
        ),
        (
            "another one has come in its place",
            with(1, Event::Again(1)),
            &[
                "> say hello",
                "No mob_parent found in literal (speech_prog)",
                "anna",
                "",
            ],
        ),
        (
            "the next one of a list is elsewhere",
            three,
            &["> say hello trandor", "> say hello morgue"],
        ),
        (
            "the next one follows nobody any more",
            group,
            &["> say hello trandor"],
        ),
        (
            "a program within a program",
            answers,
            &["> say hi", "heard", "4"],
        ),
        (
            "a program within itself",
            itself,
            &[
                "> say Welcome, anna!",
                "> say Welcome, bert!",
                "bert",
                "bert and morgue keeper",
                "> say bert again",
                "anna",
                "anna and morgue keeper",
                "> say anna again",
            ],
        ),
        ("an item", loaf, &["bread loaf"]),
        ("whom the first one kills", greeted, &["> say Die, anna!"]),
        (
            "an item that crumbles",
            crumbling,
            &["> say It crumbles!", ""],
        ),
        (
            "what a monster has seen",
            seen,
            &["> smile", "> say ", "> say "],
        ),
        ("the older language", purges, &["> say anna"]),
    ]);
}

/// Patch 0145.
#[test]
fn a_program_ends() {
    // It says how deep it is, so whoever ends one sooner or later is seen.
    let recursive = ">speech_prog(any, me=$t) {\n again(me, 1)\n Log(\"after\")\n}\n\
                     >again(me, n) {\n SetVar(me, \"depth\", n)\n again(me, n + 1)\n}\n";
    let rounds = ">speech_prog(any, me=$t) {\n %n = 0\n While(1) {\n  While(1) {\n   %n += 1\n  }\n \
                  }\n Log(\"after\")\n}\n";
    let grows = ">speech_prog(any, me=$t) {\n %x = \"0123456789\"\n %n = 0\n While(n < 30) {\n  \
                 %x += x\n  %n += 1\n }\n Log(Str(StrLen(x)))\n [\n  say $x\n ]\n}\n";
    // Each round starts another function, and they do too much only all together.
    let calls = ">speech_prog(any, me=$t) {\n %i = 0\n While(i < 40) {\n  %i += 1\n  %j = 0\n  \
                 While(j < 1000) {\n   %j = more(j)\n  }\n }\n Log(\"after\")\n}\n\
                 >more(n) {\n return n + 1\n}\n";
    // It keeps the number of its round, so whoever counts one step more or less is seen.
    let counts = ">speech_prog(any, me=$t) {\n %n = 0\n While(1) {\n  While(1) {\n   %n += 1\n   \
                  SetVar(me, \"round\", n)\n  }\n }\n}\n";
    for text in [recursive, rounds, grows, calls, counts] {
        let reached = both::both().same_or_nothing(1, &guard(text));
        // The endless ones do nothing else than count.
        assert_eq!(reached.did_something(), ![rounds, calls].contains(&text));
    }
    let mut original = sanitized();
    let mut play = |text: &str| {
        let lines = original.play(1, &guard(text));
        assert_eq!(lines.last().unwrap(), "over", "{text}");
        said(&lines)
    };
    assert_eq!(
        play(recursive),
        ["40 programs run inside each other: no more", "after"]
    );
    assert_eq!(
        play(rounds),
        [
            "Over 10000 iterations on a while loop! Check code for logic errors! (speech_prog)",
            "Over 10000 iterations on a while loop! Check code for logic errors! (speech_prog)",
            "Over 10000 iterations on a while loop! Check code for logic errors! (speech_prog)",
            "Over 10000 iterations on a while loop! Check code for logic errors! (speech_prog)",
            "A program and what it started did 100000 steps: they end",
        ]
    );
    assert_eq!(
        play(calls),
        ["A program and what it started did 100000 steps: they end"]
    );
    let said = play(grows);
    assert_eq!(said[0], "1023");
    assert_eq!(said[1].len(), "> ".len() + 1023);
}

/// The server says only whose program is wrong, and Rust the line, too: also in blocks, in functions
/// that are called, and behind them. Here it is that in the function, as the server's reader has
/// taken the file apart and says no more. `reader` has those in files.
#[test]
fn a_complaint_has_its_line() {
    let text = ">speech_prog(any, me=$t) {\n Dice(2)\n if(1) {\n  Dice(4)\n }\n DoWith(me) {\n  Dice(7)\n }\n \
                other()\n Dice(10)\n}\n\n>other() {\n\n Dice(3)\n}\n";
    let reached = both::both().same_or_nothing(1, &guard(text));
    assert_eq!(reached.complaints, [2, 4, 7, 3, 10]);
}

/// Up to the 15th room in a line, with the one where it begins, and no further.
#[test]
fn a_program_looks_fifteen_rooms_far() {
    const FROM: i64 = 3005;
    const SOUTH: i64 = 2;
    let text = format!(
        ">speech_prog(any, me=$t) {{\n ForEachMobInDir(\"other\", {FROM}, {SOUTH}) {{\n  \
         Log(GetName(other))\n }}\n}}\n"
    );
    // The 15th to the 17th room to the south.
    for (room, is_seen) in [(35006, true), (35007, false), (3165, false)] {
        let mut history = guard(&text);
        history.insert(3, Request::Mob(OTHER_GUARD, room));
        let reached = both::both().same_or_nothing(1, &history);
        assert_eq!(reached.did_something(), is_seen, "{room}");
        let said = said(&sanitized().play(1, &history));
        assert_eq!(said.len(), usize::from(is_seen), "{room}: {said:?}");
    }

    // Room 10 is absent. The guard sees itself at the start of the next search, in the Void.
    let nowhere = r#">speech_prog(any, me=$t) {
 SendCharToRoom(me, 10)
 ForEachMobInDir("other", GetInRoom(me), 3) {
  if(other == me) {
   Log("here")
  }
 }
}
"#;
    check(&[("in the Void", guard(nowhere), &["here"])]);
}

/// What can be in the middle, as a line or as a value.
fn middles(way: &str) -> &'static [&'static str] {
    if nested(way, 1, "").ends_with("}\n") {
        &["Log(\"in\")\n", "[\n say in\n]\n"]
    } else {
        &["1"]
    }
}

/// `inner` in so many parts of a function, one inside the other: all ways in which one can be.
fn nested(way: &str, count: usize, inner: &str) -> String {
    let (open, close) = match way {
        "(" => ("(", ")"),
        "-" => ("-", ""),
        "+" => ("1 + ", ""),
        "!" => ("!(", ")"),
        "a function" => ("same(", ")"),
        "a function of the game" => ("Str(", ")"),
        "if" => ("if(1){\n", "}\n"),
        "else" => ("if(0){\n}\nelse{\n", "}\n"),
        "While" => ("While(1){\n", "break\n}\n"),
        "DoWith" => ("DoWith(me){\n", "}\n"),
        _ => panic!("{way}"),
    };
    let nested = open.repeat(count) + inner + &close.repeat(count);
    if open.ends_with('\n') {
        nested
    } else {
        format!("%a = {nested}\n Log(Str(a))\n")
    }
}

/// What can be inside itself: how many of each fit into the code of a function, and how many are not
/// too deep.
const WAYS: [(&str, usize, usize); 10] = [
    ("(", 2_020, 98),
    ("-", 4_000, 98),
    ("+", 1_000, 98),
    ("!", 1_340, 49),
    ("a function", 670, 97),
    ("a function of the game", 800, 98),
    ("if", 400, 98),
    ("else", 200, 98),
    ("While", 200, 98),
    ("DoWith", 260, 98),
];

/// Patch 0209. Without it both servers end at the last ones of each, also the one without the
/// sanitizers.
#[test]
fn parts_of_programs_are_only_so_deep_in_each_other() {
    const TOO_MANY: &str = "Parts of programs are 100 deep inside each other: no more";
    let mut both = both::both();
    let mut original = sanitized();
    let mut play = |history: &[Request]| {
        both.same(1, history);
        let lines = original.play(1, history);
        assert_eq!(lines.last().unwrap(), "over", "{history:?}");
        said(&lines)
    };
    let speech = |lines: &str| {
        format!(
            ">speech_prog(any, me=$t) {{\n{lines} Log(\"after\")\n}}\n>same(x) {{\n return x\n}}\n"
        )
    };
    for (way, most, fits) in WAYS {
        for inner in middles(way) {
            for count in [1, 2, 10, fits - 1, fits, fits + 1, fits + 2, most] {
                let said = play(&guard(&speech(&nested(way, count, inner))));
                let is_too_deep = said.iter().any(|line| line == TOO_MANY);
                assert_eq!(is_too_deep, count > fits, "{count} of {way}: {said:#?}");
                assert_eq!(said.last().unwrap(), "after", "{count} of {way}: {said:#?}");
            }
        }
    }
    // Each of them has few, but there are many: a function that calls itself, and two who answer
    // each other.
    let answers = |place| {
        let who = 1 + place as i64 % 2;
        Request::When(place, Event::Fire(Fire::Said("speech2", who, "x".into())))
    };
    for (way, most, _) in WAYS {
        let is_line = nested(way, 1, "").ends_with("}\n");
        for count in [1, 3, 8, 50, most.min(110)] {
            let again = nested(way, count, if is_line { "again()\n" } else { "again()" });
            let code = format!(" again()\n Log(\"after\")\n}}\n>again() {{\n{again}}}\n");
            let code = format!(">speech_prog(any, me=$t) {{\n{code}>same(x) {{\n return x\n}}\n");
            let said = play(&guard(&code));
            assert!(
                said.contains(&"after".to_owned()),
                "{count} of {way}: {said:#?}"
            );
            if is_line {
                let text = speech(&nested(way, count, "[\n say x\n]\n"));
                let mut history = vec![
                    Request::Program(Owner::Mob, GUARD, text.clone()),
                    Request::Program(Owner::Mob, OTHER_GUARD, text),
                    Request::Mob(GUARD, ROOM),
                    Request::Mob(OTHER_GUARD, ROOM),
                    anna(),
                ];
                history.extend((1..=60).map(answers));
                history.push(says(3, "hi"));
                let said = play(&history);
                assert!(
                    said.contains(&"after".to_owned()),
                    "{count} of {way}: {said:#?}"
                );
            }
        }
    }
    // The older language, in which only an if has anything inside it. A command is one level more.
    for count in [1, 98, 99, 100, 101, 102, 200] {
        let ifs = "if isnpc($i)\n".repeat(count);
        let code = format!(
            "say begin\n{ifs}say in\n{}say after\n",
            "endif\n".repeat(count)
        );
        let expected = match count {
            ..=99 => vec!["> say begin", "> say in", "> say after"],
            100 => vec!["> say begin", TOO_MANY, "> say after"],
            _ => vec!["> say begin", TOO_MANY],
        };
        assert_eq!(play(&old_guard(&code)), expected);
    }
}

/// Patch 0286. Without it a monster answers a spell only while it rests, sleeps or is worse off, and
/// `!=` says of the name of a monster or an item what `==` says.
#[test]
fn a_spell_is_answered_and_other_names_differ() {
    use Position::*;
    const LOAF: i64 = 3010;
    let mut original = sanitized();
    let mut play = |trigger, code: &str, position: Position, fire| {
        let history = [
            Request::Old(GUARD, trigger, "all".into(), code.into()),
            Request::Mob(GUARD, ROOM),
            anna(),
            Request::Item(LOAF, Place::Held(2)),
            Request::Set(1, "pos", (position as i64).to_string()),
            Request::Fire(fire),
        ];
        said(&original.play(1, &history))
    };
    for position in [Stunned, Sleeping, Resting, Sitting, Fighting, Standing] {
        let spell = Fire::Three("spell", 1, 2, 1);
        let answer: &[&str] = match position {
            Stunned | Sleeping => &[],
            _ => &["> say ouch"],
        };
        assert_eq!(play("spell_prog", "say ouch\n", position, spell), answer);
    }
    for (who, name) in [
        ("$i", "morgue keeper"),
        ("$o", "bread loaf"),
        ("$n", "anna"),
    ] {
        let mut code = String::new();
        for other in [name, "bert"] {
            for operator in ["==", "!="] {
                code +=
                    &format!("if name({who}) {operator} {other}\nsay {operator} {other}\nendif\n");
            }
        }
        let gift = Fire::Three("give", 1, 2, 1);
        let right = [format!("> say == {name}"), "> say != bert".into()];
        assert_eq!(play("give_prog", &code, Standing, gift), right, "{who}");
    }
}

/// Patch 0146.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "linux only")]
fn programs_stay_inside_their_buffers() {
    let speech = |lines: &str| {
        guard(&format!(
            ">speech_prog(any, me=$t, who=$n) {{\n{lines}\n}}\n"
        ))
    };
    let long = "0123456789".repeat(32);
    let mut many = speech("Log(\"many\")");
    many[0] = Request::Program(
        Owner::Mob,
        GUARD,
        ">speech_prog(40, me=$t) {\n Log(\"many\")\n}\n".into(),
    );
    let never = vec![
        Request::Program(
            Owner::Object,
            3010,
            ">rand_prog(100, 0, me=$o) {\n Log(\"tick\")\n}\n".into(),
        ),
        anna(),
        Request::Item(3010, Place::Held(1)),
        Request::Fire(Fire::All("orandom")),
    ];
    let counts = vec![
        Request::Program(
            Owner::Object,
            3010,
            ">command_prog(all, 0, me=$o) {\n SetVar(me, \"count\", 1)\n \
             SetVar(me, \"count\", 2)\n Log(Str(GetVar(me, \"count\")))\n return 1\n}\n"
                .into(),
        ),
        anna(),
        Request::Item(3010, Place::Held(1)),
        Request::Fire(Fire::Typed("ocommand", 1, "look".into(), "x".into())),
    ];
    let mut hated = speech("StopFighting(who)\nLog(\"peace\")");
    hated.insert(3, Request::Set(1, "hates", "1".into()));
    let coins = vec![
        Request::Old(
            GUARD,
            "bribe_prog",
            "1".into(),
            "if number($o) == -1\nsay coins\nendif\nsay thanks\n".into(),
        ),
        Request::Mob(GUARD, ROOM),
        anna(),
        Request::Fire(Fire::Three("bribe", 1, 2, 50)),
    ];
    // The head has two arguments, and is looked at up to its 32nd.
    let operator = "=".repeat(83);
    let unknown = format!("MathAssign called with {operator}, and x had NULL data");
    let word =
        |place| format!("Mob {GUARD} - Wrong argument type in speech_prog: -1 (arg {place})");
    let words: Vec<String> = (3..=32).map(word).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    check(&[
        (
            "the parts of a text",
            speech(
                "Log(Left(\"abc\", 20000))\nLog(Right(\"abc\", 2))\nLog(Right(\"abc\", -1))\n\
                 Log(Right(\"abc\", 9000000000000000000))",
            ),
            &[
                "abc",
                "bc",
                "'Right' length argument was negative! (speech_prog)",
                "<illegal arg>",
                "abc",
            ],
        ),
        (
            "too many arguments",
            guard(
                ">speech_prog(any, me=$t) {\n f(1,2,3,4,5,6,7,8,9,10,11,12)\n}\n>f(a) {\n \
                 Log(Str(a))\n}\n",
            ),
            &[
                "Too many arguments for f (speech_prog)",
                "Too many arguments for f (speech_prog)",
                "1",
            ],
        ),
        ("a long text", speech(&format!("Log(\"{long}\")")), &[&long]),
        (
            "a room",
            speech(
                "%r = GetInRoom(who)\nSetName(r, \"A very long name for a room that was never \
                 meant to have one so long as this one is\")\nLog(GetName(r))\n\
                 SetFlags(r, \"Door\", 3005, 5)",
            ),
            &[
                "A very long name for a room that was never meant to have one so long as this one is",
            ],
        ),
        (
            "nobody",
            speech(
                "SendCharToRoom(GetChar(\"nosuch\"), 3005)\n%z = GetCharInRoom(\"anna\", 29999)\n\
                 Log(\"done\")",
            ),
            &["done"],
        ),
        ("a variable of an item", counts, &["2"]),
        ("an item without a turn", never, &["tick"]),
        ("words that are not there", many, &words),
        (
            "a comment on the last line",
            guard(">speech_prog(any, me=$t) {\n Log(\"x\") }\n // the end"),
            &["x"],
        ),
        (
            "an end in a comment",
            guard(">speech_prog(any, me=$t) {\n Log(\"x\")\n // } the end"),
            &["Mis-matched {}'s", "speech_prog <-- has an error"],
        ),
        ("somebody whose race is hated", hated, &["peace"]),
        (
            "what somebody looks like",
            speech(
                "Log(GetDesc(who))\nLog(GetLong(who))\nLog(Left(GetDesc(me), 17))\nLog(GetLong(me))",
            ),
            &[
                "",
                "is here",
                "The morgue keeper",
                "The morgue keeper stands here, pickling new corpses.\n\r",
            ],
        ),
        (
            "a long operator",
            speech(&format!("%x {operator} 5\nLog(\"end\")")),
            &[&unknown, "end"],
        ),
        (
            "a $ at the end",
            old_guard("say $\nsay you\nsay $$\n"),
            &[
                "MPERR: Mob: 3009 bad $var",
                "> say ",
                "> say you",
                "> say $",
            ],
        ),
        (
            "following nobody",
            old_guard("say begin\nif isfollowing($t,$i) == 1\nsay a\nendif\nsay b\n"),
            &["> say begin"],
        ),
        (
            "a letter too few",
            old_guard("if isfollowing($n)\nsay a\nendif\nsay b\n"),
            &["Illegal letter in isfollowing", "> say b"],
        ),
        (
            "an if without its end",
            old_guard("say begin\nif ispc($i)\nif ispc($n)\nsay a\nendif\n"),
            &["> say begin", "MPERR: Mob: 3009 missing an else or endif"],
        ),
        (
            "two ifs without an end",
            old_guard("say begin\nif ispc($i)\nif ispc($n)\nsay a\n"),
            &["> say begin", "MPERR: Mob: 3009 missing an else or endif"],
        ),
        (
            "a name later in the alphabet",
            old_guard("if name($n) != bert\nsay not bert\nendif\nsay end\n"),
            &["> say not bert", "> say end"],
        ),
        ("coins", coins, &["> say coins", "> say thanks"]),
    ]);
}

/// Patch 0273. Whoever dies has the programs of the zone that the room is in. In the last room of a
/// zone, those of the next one ran.
#[test]
fn the_last_room_of_a_zone_has_its_programs() {
    let world = conformance::world::shipped();
    let program = |zone| {
        let text = format!(
            ">death_prog(ch=$n) {{\n Log(\"death in {zone}\")\n}}\n\
             >arena_prog(ch=$n) {{\n Log(\"arena in {zone}\")\n}}\n"
        );
        Request::Program(Owner::Zone, zone as i64, text)
    };
    let programs: Vec<_> = (0..world.zones.len()).map(program).collect();
    let mut rooms = 0;
    // The driver has room for 200, with the rooms that they are in.
    for zones in world.zones.chunks(40) {
        let mut history = programs.clone();
        let mut expected = Vec::new();
        // The last room, and the one behind it, which is in the next zone.
        let numbers = zones.iter().flat_map(|zone| {
            let last = zone.last_room.0;
            [last, last + 1]
        });
        let there = numbers.filter_map(|number| {
            let room = world.rooms.get(&RoomNumber(number))?;
            Some((number, room.zone))
        });
        for (who, (number, zone)) in (1..).zip(there) {
            history.push(Request::Player {
                name: "anna",
                room: number,
                sex: 2,
                level: 10,
            });
            for (fire, name) in [("zdeath", "death"), ("zarena", "arena")] {
                history.push(Request::Fire(Fire::Who(fire, who)));
                expected.push(format!("{name} in {}", zone.0));
            }
            rooms += 1;
        }
        let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
        check(&[("last rooms", history, &expected)]);
    }
    assert!(rooms > 160, "{rooms}");
}

/// Patches 0237 and 0247. A flag that says something of somebody else, or of what somebody is, stays
/// as it is, and nobody gets a number that they cannot have. Without them the program does as it is
/// told.
#[test]
fn a_program_leaves_what_belongs_to_others() {
    const NPC: i64 = 1 << 3;
    const SHAPE: i64 = 1 << 14;
    const HATEFUL: i64 = 1 << 9;
    const AFRAID: i64 = 1 << 10;
    const ATTACKED: i64 = 1 << 18;
    const CHARM: i64 = 0x40_0000;
    const GROUP: i64 = 0x100;
    const FLYING: i64 = 0x800;
    let all_acts = NPC | SHAPE | HATEFUL | AFRAID | ATTACKED;
    let both = CHARM | GROUP;

    // Of the guard and of Anna: what they have, what the program asks for, what they get, and what
    // the log has.
    let flags = |flags: &[&str], whose: &str| -> Vec<String> {
        let line = |flag| format!("'SetFlags' leaves the flag '{flag}' of {whose} as it is");
        flags.iter().map(line).collect()
    };
    let guards = |names: &[&str]| flags(names, "the morgue keeper");
    let annas = |names: &[&str]| flags(names, "anna");
    let number = |gets: i64, what: &str, asked: i64| {
        vec![format!(
            "'SetFlags' gives anna {gets} {what} and not {asked}"
        )]
    };
    let home = |asked: i64| {
        vec![format!(
            "'SetFlags' leaves the home of anna, as room {asked} is none"
        )]
    };
    let last_room = i64::from(*Field::Home.bounds().end());
    let more = NPC | HATEFUL | AFRAID;
    let cases = [
        ("me", "NPC", NPC, 0, NPC, guards(&["isnpc"])),
        ("me", "NPC", NPC, NPC | 2, NPC | 2, vec![]),
        (
            "me",
            "NPC",
            more,
            2,
            more | 2,
            guards(&["isnpc", "hateful", "afraid"]),
        ),
        (
            "me",
            "NPC",
            NPC,
            all_acts,
            NPC,
            guards(&["polyself", "hateful", "afraid", "pattack"]),
        ),
        (
            "who",
            "NPC",
            0,
            all_acts,
            0,
            annas(&["isnpc", "polyself", "hateful", "afraid", "pattack"]),
        ),
        (
            "who",
            "NPC",
            NPC | SHAPE,
            0,
            NPC | SHAPE,
            annas(&["isnpc", "polyself"]),
        ),
        (
            "me",
            "Aff",
            0,
            both | FLYING,
            FLYING,
            guards(&["charm", "group"]),
        ),
        (
            "me",
            "Aff",
            CHARM,
            FLYING,
            CHARM | FLYING,
            guards(&["charm"]),
        ),
        ("who", "Aff", GROUP | FLYING, 0, GROUP, annas(&["group"])),
        ("who", "Aff", both, both | FLYING, both | FLYING, vec![]),
        ("who", "MANA", 5, -1, 0, number(0, "mana", -1)),
        ("who", "MANA", 5, 0, 0, vec![]),
        ("who", "MANA", 5, 1 << 20, 100, number(100, "mana", 1 << 20)),
        ("who", "Exp", 500, -1, 0, number(0, "experience", -1)),
        ("who", "Exp", 500, 499, 499, vec![]),
        ("who", "Exp", -7, -9, -7, number(-7, "experience", -9)),
        ("who", "Home", 3001, last_room, last_room, vec![]),
        (
            "who",
            "Home",
            3001,
            last_room + 1,
            3001,
            home(last_room + 1),
        ),
        ("who", "Home", 3001, -1, 3001, home(-1)),
        ("who", "Home", 3001, 1 << 32, 3001, home(1 << 32)),
    ];
    for (whose, which, had, asked, gets, wrong) in cases {
        let program = format!(
            ">speech_prog(any, me=$t, who=$n) {{\n SetFlags({whose}, \"{which}\", {asked})\n \
             Log(Str(GetFlags({whose}, \"{which}\")))\n}}\n"
        );
        let field = match which {
            "NPC" => "act",
            "Aff" => "aff",
            "MANA" => "mana",
            "Home" => "home",
            _ => "exp",
        };
        let mut history = guard(&program);
        let who = if whose == "me" { 1 } else { 2 };
        history.insert(3, Request::Set(who, field, had.to_string()));
        let mut log: Vec<String> = wrong
            .iter()
            .map(|line| format!("{line} (speech_prog)"))
            .collect();
        log.push(gets.to_string());
        let log: Vec<&str> = log.iter().map(String::as_str).collect();
        check(&[(&program, history, &log)]);
    }
}

/// A program says how many hit points somebody has. Nobody dies of that or stands there without a
/// hit point, nobody gets more than they can have, and whoever lay there wounded gets up. The log
/// says what became of any other number.
#[test]
fn a_program_gives_from_one_hit_point_to_the_most() {
    let mut original = sanitized();
    for had in [-10, -5, -2, 0, 1, 40] {
        for asked in [-20, 0, 1, 2, 75, 76, 77, 1000, 1 << 32, (1 << 32) - 5] {
            let mut world = world();
            // As the driver makes her.
            let own = Numbers {
                most_hit_points: 50,
                ..Numbers::default()
            };
            let anna = Newcomer {
                causes: Causes::new(own, OwnFlags::OfRace, Effects::default()),
                ..somebody(&mut world)
            };
            let anna = world.enter_player(login("anna"), anna, Player::default());
            let life = |world: &World| *world.character(anna).unwrap().life();
            let wound = life(&world).hit_points() - had;
            assert!(world.hurt(anna, wound).is_none(), "nobody dies of {wound}");

            let program = format!(
                ">speech_prog(any, me=$t, who=$n) {{\nSetFlags(who, \"HP\", {asked})\n}}\n"
            );
            let mut history = guard(&program);
            let last = history.pop().expect("Anna speaks");
            let lies = life(&world).position().number();
            history.push(Request::Set(2, "hit", had.to_string()));
            history.push(Request::Set(2, "pos", lies.to_string()));
            history.push(last);
            let lines = original.play(1, &history);
            let number = |name: &str| -> i64 {
                let is = lines.iter().rfind(|line| line.contains(" c 2 "));
                let is = is.expect("Anna is there");
                let said = |word: &str| word.strip_prefix(name)?.strip_prefix('=')?.parse().ok();
                let number = is.split(' ').find_map(said);
                number.unwrap_or_else(|| panic!("no {name} in {is}"))
            };

            let most = i32::try_from(number("maxhit")).unwrap();
            assert_eq!(world.most_hit_points(anna, NOW), most);
            let gets = world.give_hit_points(anna, asked, NOW).expect("she lives");
            let after = life(&world);
            let case = format!("{asked} for somebody with {had}");
            assert_eq!(number("hit"), i64::from(after.hit_points()), "{case}");
            assert_eq!(
                number("pos"),
                i64::from(after.position().number()),
                "{case}"
            );
            let points = gets.points();
            let log = format!("'SetFlags' gives anna {points} HP and not {asked} (speech_prog)");
            let log = (i64::from(points) != asked).then_some(log);
            assert_eq!(said(&lines), Vec::from_iter(log), "{case}");
        }
    }
}
