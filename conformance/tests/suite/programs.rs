//! The two languages in which monsters, items, rooms and zones are programmed.
//!
//! `drive/programs.c` is linked with the server's own objects, runs programs, and says each thing
//! that they ask of the rest of the game and do to it.

use std::sync::{Mutex, MutexGuard, OnceLock};

use conformance::compile::Build;
use conformance::programs::both;
use conformance::programs::play::{Event, Fire, Original, Owner, Place, Request, from_hex};

mod entries;
mod generated;
mod model;
mod scene;
mod shipped;

/// A monster, a player and a room without programs of their own.
const GUARD: i64 = 3009;
const OTHER_GUARD: i64 = 3010;
const ROOM: i64 = 3001;

/// The server with the sanitizers. It takes long to load, so all share one.
fn sanitized() -> MutexGuard<'static, Original> {
    static SERVER: OnceLock<Mutex<Original>> = OnceLock::new();
    let server = SERVER.get_or_init(|| Mutex::new(Original::start(Build::Sanitize)));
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
    rust_does_the_same(histories.iter().map(|(_, history, _)| history));
}

/// With the server that has no sanitizers, which does what the other one did.
fn rust_does_the_same<'a>(histories: impl Iterator<Item = &'a Vec<Request>>) {
    let mut both = both::both();
    for history in histories {
        both.same(1, history);
    }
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
    let recursive = ">speech_prog(any, me=$t) {\n again()\n Log(\"after\")\n}\n\
                     >again() {\n again()\n}\n";
    let rounds = ">speech_prog(any, me=$t) {\n %n = 0\n While(1) {\n  While(1) {\n   %n += 1\n  }\n \
                  }\n Log(\"after\")\n}\n";
    let grows = ">speech_prog(any, me=$t) {\n %x = \"0123456789\"\n %n = 0\n While(n < 30) {\n  \
                 %x += x\n  %n += 1\n }\n Log(Str(StrLen(x)))\n [\n  say $x\n ]\n}\n";
    // Each round starts another function, and they do too much only all together.
    let calls = ">speech_prog(any, me=$t) {\n %i = 0\n While(i < 40) {\n  %i += 1\n  %j = 0\n  \
                 While(j < 1000) {\n   %j = more(j)\n  }\n }\n Log(\"after\")\n}\n\
                 >more(n) {\n return n + 1\n}\n";
    let histories = [recursive, rounds, grows, calls].map(guard);
    rust_does_the_same(histories.iter());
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
        both::both().same(1, &history);
        let said = said(&sanitized().play(1, &history));
        assert_eq!(said.len(), usize::from(is_seen), "{room}: {said:?}");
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
    // How many of each fit into the code of a function, and how many are not too deep.
    let ways = [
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
    for (way, most, fits) in ways {
        let is_line = nested(way, 1, "").ends_with("}\n");
        let inner = if is_line { "Log(\"in\")\n" } else { "1" };
        for count in [1, 2, 10, fits - 1, fits, fits + 1, fits + 2, most] {
            let said = play(&guard(&speech(&nested(way, count, inner))));
            let is_too_deep = said.iter().any(|line| line == TOO_MANY);
            assert_eq!(is_too_deep, count > fits, "{count} of {way}: {said:#?}");
            assert_eq!(said.last().unwrap(), "after", "{count} of {way}: {said:#?}");
        }
    }
    // Each of them has few, but there are many: a function that calls itself, and two who answer
    // each other.
    let answers = |place| {
        let who = 1 + place as i64 % 2;
        Request::When(place, Event::Fire(Fire::Said("speech2", who, "x".into())))
    };
    for (way, most, _) in ways {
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
        let code = format!("{ifs}say in\n{}say after\n", "endif\n".repeat(count));
        let expected = match count {
            ..=99 => vec!["> say in", "> say after"],
            100 => vec![TOO_MANY, "> say after"],
            _ => vec![TOO_MANY],
        };
        assert_eq!(play(&old_guard(&code)), expected);
    }
}

/// Patch 0146.
#[test]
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
            old_guard("if isfollowing($t,$i) == 1\nsay a\nendif\nsay b\n"),
            &[],
        ),
        (
            "a letter too few",
            old_guard("if isfollowing($n)\nsay a\nendif\nsay b\n"),
            &["Illegal letter in isfollowing", "> say b"],
        ),
        (
            "an if without its end",
            old_guard("if ispc($i)\nif ispc($n)\nsay a\nendif\n"),
            &["MPERR: Mob: 3009 missing an else or endif"],
        ),
        (
            "two ifs without an end",
            old_guard("if ispc($i)\nif ispc($n)\nsay a\n"),
            &["MPERR: Mob: 3009 missing an else or endif"],
        ),
        (
            "a name later in the alphabet",
            old_guard("if name($n) != bert\nsay not bert\nendif\nsay end\n"),
            &["> say not bert", "> say end"],
        ),
        ("coins", coins, &["> say coins", "> say thanks"]),
    ]);
}
