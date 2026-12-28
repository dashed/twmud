//! Programs that nobody wrote, and the shipped ones of both languages with people that nobody made.

use std::collections::BTreeSet;

use ephyra::Source;

use super::scene::{Hints, plain, scene};
use super::{GUARD, ROOM, anna};
use crate::{cover, reaches};
use conformance::asked::Asked;
use conformance::programs::both::both;
use conformance::programs::host::Reached;
use conformance::programs::play::{Fire, Hex, Owner, Place, Request};
use conformance::programs::tables;
use game::world::template;

const LOAF: i64 = 3010;

/// What each function takes: n a number, t a text, c a character, i an item, r a room, p a room or
/// its number, a anything.
const FUNCTIONS: [(&str, &str); 65] = [
    ("Dice", "nn"),
    ("GetCarriedBy", "i"),
    ("GetChar", "t"),
    ("GetCharInRoom", "tp"),
    ("GetClan", "c"),
    ("GetDesc", "c"),
    ("GetEquippedBy", "i"),
    ("GetFlags", "at"),
    ("GetInRoom", "c"),
    ("GetInsideOf", "i"),
    ("GetLong", "c"),
    ("GetName", "a"),
    ("GetNum", "a"),
    ("GetOnChar", "i"),
    ("GetObj", "t"),
    ("GetObjEquip", "cn"),
    ("GetShort", "c"),
    ("GetTime", "t"),
    ("GetUName", "c"),
    ("GetVar", "at"),
    ("GetZone", "r"),
    ("HasObj", "cn"),
    ("HmHr", "c"),
    ("HsHr", "c"),
    ("HsSh", "c"),
    ("InStr", "ttn"),
    ("IsNpc", "c"),
    ("IsFighting", "c"),
    ("IsFollowing", "c"),
    ("IsImmortal", "c"),
    ("IsNumber", "t"),
    ("IsPeaceful", "p"),
    ("IsTracking", "c"),
    ("Left", "tn"),
    ("LoadObjOnChar", "cn"),
    ("Log", "t"),
    ("Mid", "tnn"),
    ("Num", "t"),
    ("Number", "nn"),
    ("Rand", "n"),
    ("Right", "tn"),
    ("SendCharToRoom", "cp"),
    ("SendToChar", "tc"),
    ("SendToRoom", "tp"),
    ("SendToRoomExcept", "tpc"),
    ("SendToRoomExceptTwo", "tpcc"),
    ("SetFlags", "atn"),
    ("SetHuntChar", "cc"),
    ("SetHuntObj", "ci"),
    ("SetHuntRoom", "cp"),
    ("SetDesc", "ct"),
    ("SetLong", "ct"),
    ("SetName", "at"),
    ("SetShort", "ct"),
    ("SetVar", "ata"),
    ("SetWaitState", "cn"),
    ("Str", "n"),
    ("StrLen", "t"),
    ("StringName", "t"),
    ("StopFighting", "c"),
    ("StopTracking", "c"),
    ("ToUpper", "t"),
    ("ToLower", "t"),
    ("Val", "t"),
    ("VarType", "a"),
];

/// A value of this kind, and now and then of another one.
fn value(g: &mut Source, kind: char, depth: usize) -> String {
    let kind = if g.bool_with(0.05) {
        *g.pick(&['n', 't', 'c', 'i', 'r'])
    } else {
        kind
    };
    let kind = match kind {
        'a' => *g.pick(&['n', 't', 'c', 'i', 'r']),
        'p' => *g.pick(&['n', 'r', 'r']),
        kind => kind,
    };
    if depth > 0 && g.bool_with(0.25) {
        let operators: &[&str] = match kind {
            'n' => &[
                "+", "-", "*", "/", "%", "==", "!=", "<", ">=", "&&", "||", "&", "|", "~", "<<",
            ],
            't' => &["+"],
            _ => &[],
        };
        if !operators.is_empty() {
            let (a, b) = (value(g, kind, depth - 1), value(g, kind, depth - 1));
            let all = format!("{a} {} {b}", g.pick(operators));
            return if g.bool() { format!("({all})") } else { all };
        }
    }
    let known: &[&str] = match kind {
        'n' => &[
            "0",
            "1",
            "2",
            "7",
            "100",
            "3001",
            "3010",
            "count",
            "limit",
            "Rand(9)",
            "GetNum(who)",
            "StrLen(text)",
            "helps(count)",
        ],
        't' => &[
            "\"\"",
            "\"anna\"",
            "\"Hp\"",
            "\"a b\"",
            "\"seen\"",
            "text",
            "GetName(who)",
            "Str(count)",
            "\"$n\"",
            "\"bread\"",
            "word",
            "said",
        ],
        'c' => &[
            "me",
            "who",
            "who",
            "other",
            "IsFighting(me)",
            "GetChar(\"anna\")",
            "GetChar(\"nosuch\")",
            "GetCarriedBy(it)",
        ],
        'i' => &[
            "it",
            "it",
            "GetObj(\"bread\")",
            "GetObj(\"nosuch\")",
            "GetObjEquip(who, 1)",
        ],
        _ => &["GetInRoom(me)", "GetInRoom(who)", "here"],
    };
    (*g.pick(known)).to_owned()
}

fn call(g: &mut Source, depth: usize) -> String {
    let (name, takes) = *g.pick(&FUNCTIONS);
    let mut arguments: Vec<String> = takes.chars().map(|kind| value(g, kind, depth)).collect();
    if g.bool_with(0.03) {
        arguments.pop();
    }
    format!("{name}({})", arguments.join(", "))
}

fn condition(g: &mut Source, depth: usize) -> String {
    let kind = *g.pick(&['n', 'n', 'c', 'i', 't']);
    let (a, b) = (value(g, kind, depth), value(g, kind, depth));
    match g.int(0..5) {
        0 => a,
        1 => format!("!{a}"),
        2 => format!("({a} == {b}) && ({b} != {a})"),
        3 => format!("{a} == {b} || {b}"),
        _ => format!("{a} {} {b}", g.pick(&["==", "!=", ">", "<="])),
    }
}

fn lines(g: &mut Source, depth: usize, within: usize, code: &mut String) {
    let pad = " ".repeat(within);
    for _ in 0..g.int(1..5) {
        let mut line = |text: String| {
            code.push_str(&pad);
            code.push_str(&text);
            code.push('\n');
        };
        match g.int(0..if depth > 0 { 16 } else { 9 }) {
            0 | 1 => {
                line(format!(
                    "%count {} {}",
                    g.pick(&["=", "=", "+=", "-=", "*=", "|=", "~=", "/="]),
                    value(g, 'n', 1)
                ));
            }
            2 => line(format!(
                "%text {} {}",
                g.pick(&["=", "+="]),
                value(g, 't', 1)
            )),
            3 => line(format!("%other = {}", value(g, 'c', 1))),
            4 | 5 => line(call(g, 1)),
            6 => {
                line("[".into());
                for _ in 0..g.int(1..3) {
                    let text = g.pick(&[
                        "say hello $who",
                        "say $count and $text",
                        "$text",
                        "give $it $other",
                        "say $nosuch $$",
                        "smile",
                    ]);
                    line(format!(" {text}"));
                }
                line("]".into());
            }
            7 => line(format!("Log({})", value(g, 't', 1))),
            8 => match g.int(0..6) {
                0 => line(format!("return {}", value(g, 'n', 1))),
                1 => line("break".into()),
                2 => line("continue".into()),
                3 => line(format!("helps({})", value(g, 'n', 0))),
                4 => line("// a remark".into()),
                _ => line(
                    (*g.pick(&[
                        "nosuch(1)",
                        "%",
                        "%x = ",
                        "count = 1",
                        "%count = 1 +",
                        "helps()",
                        "Log(\"a\"",
                    ]))
                    .into(),
                ),
            },
            9..=11 => {
                line(format!("if({}) {{", condition(g, 1)));
                lines(g, depth - 1, within + 1, code);
                code.push_str(&pad);
                if g.bool() {
                    code.push_str("} else {\n");
                    lines(g, depth - 1, within + 1, code);
                    code.push_str(&pad);
                }
                code.push_str("}\n");
            }
            12 => {
                // Each has a number of its own, or one inside another would begin that again.
                line(format!("%round{depth} = 0"));
                line(format!("While(round{depth} < {}) {{", g.int(1..4)));
                line(format!(" %round{depth} += 1"));
                lines(g, depth - 1, within + 1, code);
                code.push_str(&pad);
                code.push_str("}\n");
            }
            _ => {
                let head = match g.int(0..7) {
                    0 => {
                        let kind = *g.pick(&['p', 'c']);
                        format!("DoAt({})", value(g, kind, 0))
                    }
                    1 => format!("DoWith({})", value(g, 'c', 0)),
                    2 => format!(
                        "ForEachMobInDir(\"other\", {}, {})",
                        value(g, 'p', 0),
                        g.int(0..6)
                    ),
                    3 => format!("ForEachMobInGroup(\"other\", {})", value(g, 'c', 0)),
                    4 => format!("ForEachMobInZone(\"other\", {})", value(g, 'p', 0)),
                    5 => {
                        line("MakeString(\"text\") {".into());
                        line(" [ $who has $count ]".into());
                        line("}".into());
                        continue;
                    }
                    _ => format!("ForEachMobInRoom(\"other\", {})", value(g, 'p', 0)),
                };
                line(format!("{head} {{"));
                lines(g, depth - 1, within + 1, code);
                code.push_str(&pad);
                code.push_str("}\n");
            }
        }
    }
}

/// Names that [`lines`] uses, and what a trigger gives them.
type Names = &'static [(&'static str, &'static str)];

/// Some triggers with a head for which they always start. A function that asks for something else
/// than its trigger gives does not run.
const TRIGGERS: [(Owner, i64, &str, &str, Names); 11] = [
    (
        Owner::Mob,
        GUARD,
        "speech_prog",
        "any",
        &[("me", "$t"), ("who", "$n"), ("word", "$m"), ("said", "$s")],
    ),
    (
        Owner::Mob,
        GUARD,
        "greet_prog",
        "100",
        &[("me", "$t"), ("who", "$n")],
    ),
    (
        Owner::Mob,
        GUARD,
        "command_prog",
        "all, 0",
        &[("me", "$t"), ("who", "$n"), ("word", "$m"), ("said", "$s")],
    ),
    (
        Owner::Mob,
        GUARD,
        "give_prog",
        "all",
        &[("me", "$t"), ("who", "$n"), ("it", "$o")],
    ),
    (
        Owner::Mob,
        GUARD,
        "fight_prog",
        "90",
        &[("me", "$t"), ("who", "$n")],
    ),
    (
        Owner::Object,
        LOAF,
        "wear_prog",
        "100",
        &[("it", "$o"), ("who", "$n")],
    ),
    (
        Owner::Object,
        LOAF,
        "command_prog",
        "all, 0",
        &[("it", "$o"), ("who", "$n"), ("word", "$m"), ("said", "$s")],
    ),
    (
        Owner::Object,
        LOAF,
        "rand_prog",
        "100, 1",
        &[("it", "$o"), ("who", "$r")],
    ),
    (
        Owner::Room,
        ROOM,
        "speech_prog",
        "any",
        &[
            ("here", "$rm"),
            ("who", "$n"),
            ("word", "$m"),
            ("said", "$s"),
        ],
    ),
    (
        Owner::Room,
        ROOM,
        "rand_prog",
        "100, 1",
        &[("here", "$rm"), ("who", "$r")],
    ),
    (
        Owner::Room,
        ROOM,
        "command_prog",
        "all, 0",
        &[
            ("here", "$rm"),
            ("who", "$n"),
            ("word", "$m"),
            ("said", "$s"),
        ],
    ),
];

/// The names that a function has not got from anybody.
fn others(has: &[&str], code: &mut String) {
    let all = [
        ("who", "GetChar(\"anna\")"),
        ("me", "who"),
        ("it", "GetObj(\"bread\")"),
        ("here", "GetInRoom(who)"),
        ("word", "\"hi\""),
        ("said", "\"hi there\""),
        ("other", "who"),
        ("count", "3"),
        ("text", "\"x\""),
    ];
    for (name, value) in all.iter().filter(|(name, _)| !has.contains(name)) {
        *code += &format!(" %{name} = {value}\n");
    }
}

/// A file with a function for a trigger and one that it can call.
fn program(g: &mut Source, owner: Owner, trigger: &str, head: &str, gives: Names) -> String {
    let mut gives = gives.to_vec();
    if g.bool_with(0.1) {
        gives.remove(g.index(gives.len()));
    }
    if g.bool_with(0.03) {
        gives.extend([("more", "$no"); 5]);
    }
    let names = gives
        .iter()
        .map(|(name, value)| format!(", {name}={value}"));
    let names = names.collect::<String>();
    let mut text = format!("#define limit 5\n>{trigger}({head}{names}) {{\n");
    let has: Vec<&str> = gives.iter().map(|(name, _)| *name).collect();
    others(&has, &mut text);
    // What happens in a history comes with a command, so most programs give one early.
    if g.bool_with(0.8) {
        // Only a monster does that itself.
        let (around, end) = match owner {
            Owner::Mob => ("", ""),
            Owner::Object if trigger == "rand_prog" => (" DoWith(GetCarriedBy(it)) {\n", " }\n"),
            Owner::Object => (" DoWith(who) {\n", " }\n"),
            _ => (
                " ForEachMobInRoom(\"other\", here) {\n DoWith(other) {\n",
                " }\n }\n",
            ),
        };
        text += &format!("{around} [\n  say hello $who\n  smile\n ]\n{end}");
    }
    lines(g, 3, 1, &mut text);
    text += "}\n>helps(n) {\n";
    others(&[], &mut text);
    // It calls itself no more than once and a few times, since each step of it is compared. The
    // bounds of a program have tests of their own.
    if g.bool_with(0.3) {
        text += " if((n > 0) && (n < 4)) {\n  %count = helps(n - 1)\n }\n";
    }
    let mut helps = String::new();
    lines(g, 1, 1, &mut helps);
    text += &helps.replace("helps(", "Rand(");
    text += " return count + 1\n}\n";
    text
}

pub(super) fn note(reached: &Reached) {
    let counts = [
        usize::from(reached.did_something()),
        reached.gone,
        reached.nested,
        reached.complaints.len(),
    ];
    for (outcome, count) in OUTCOMES.iter().zip(counts) {
        cover(count > 0, *outcome);
    }
}
pub(super) const OUTCOMES: [&str; 4] = [
    "does something",
    "somebody leaves",
    "a program within a program",
    "a complaint",
];

/// Cases of a test here: more when `PROGRAM_CASES` says how many times as many.
pub(super) fn cases(usual: u64) -> u64 {
    usual * Asked::ProgramCases.number().unwrap_or(1)
}

#[test]
fn generated_programs_do_the_same() {
    let inputs = |g: &mut Source| {
        let (owner, number, trigger, head, gives) = *g.pick(&TRIGGERS);
        let text = program(g, owner, trigger, head, gives);
        let hints = Hints {
            words: vec!["anna".into(), "loaf".into(), "hi".into()],
            items: vec![LOAF],
            triggers: BTreeSet::from([trigger.to_owned()]),
            ..Hints::default()
        };
        let mut history = scene(g, owner, number, &hints, &both().tables);
        history.insert(0, Request::Program(owner, number, text));
        (g.int(0..u64::MAX), history)
    };
    // Each of them has to do something, or nothing has been compared for it.
    let started = |owner, trigger: &str| format!("{trigger} of {owner:?}");
    let all = TRIGGERS.map(|(owner, _, trigger, ..)| started(owner, trigger));
    let outcomes: Vec<&str> = OUTCOMES
        .into_iter()
        .chain(all.iter().map(String::as_str))
        .collect();
    reaches(&outcomes, cases(300), inputs, |(seed, history)| {
        let reached = both().same_or_nothing(seed, &history);
        note(&reached);
        let Some(Request::Program(owner, _, text)) = history.first() else {
            return;
        };
        let mut triggers = TRIGGERS.into_iter().map(|(_, _, trigger, ..)| trigger);
        let trigger = triggers.find(|trigger| text.contains(&format!(">{trigger}(")));
        cover(reached.did_something(), started(*owner, trigger.unwrap()));
    });
}

/// An item that loads another one like itself with each round: they double until both sides end it.
#[test]
fn items_that_double_come_to_an_end() {
    let text = ">rand_prog(100) {\n LoadObjOnChar(GetChar(\"anna\"), 3010)\n return 0\n}\n";
    let mut history = vec![
        Request::Program(Owner::Object, LOAF, text.into()),
        anna(),
        Request::Item(LOAF, Place::Held(1)),
    ];
    history.extend(vec![Request::Fire(Fire::All("orandom")); 18]);
    let reached = both().same(1, &history);
    assert!(reached.full && reached.calls > 300, "{reached:?}");
}

/// The scripts of the shipped files, and whose they are.
fn scripts(texts: &template::Programs) -> Vec<(Owner, i64, &template::Script)> {
    let monsters = texts.monsters.iter();
    let monsters = monsters.map(|(n, script)| (Owner::Mob, i64::from(n.0), script));
    let items = texts.items.iter();
    let items = items.map(|(n, script)| (Owner::Object, i64::from(n.0), script));
    let rooms = texts.rooms.iter();
    let rooms = rooms.map(|(n, script)| (Owner::Room, n.0, script));
    let zones = texts.zones.iter();
    let zones = zones.map(|(n, script)| (Owner::Zone, n.0 as i64, script));
    monsters.chain(items).chain(rooms).chain(zones).collect()
}

/// Whether [`the_flag_game_is_the_same`] is for it.
fn is_played_by_hand(alone: &Alone) -> bool {
    match alone.owner {
        (Owner::Zone, number) => number == zone_of(RED.0),
        (Owner::Mob, number) => {
            // What the hunters hear is an order of a god, or a call for help from a fight.
            [RED.2, BLUE.2].contains(&number) && alone.name.starts_with("speech_prog")
        }
        (_, number) => [RED.0, BLUE.0].contains(&number),
    }
}

/// Plays scenes that suit these hints, each with `first` in front, until a program does something:
/// so many at most. The same has to happen in all of them.
fn does_something(
    (owner, number): (Owner, i64),
    first: &[Request],
    hints: &Hints,
    most: u64,
) -> bool {
    let mut has_done_something = false;
    let (first, hints) = (first.to_vec(), hints.clone());
    let inputs = move |g: &mut Source| {
        let scene = scene(g, owner, number, &hints, &both().tables);
        (g.int(0..u64::MAX), [&first[..], &scene].concat())
    };
    for _ in 0..most {
        reaches(&[], cases(2), inputs.clone(), |(seed, history)| {
            let reached = both().same_or_nothing(seed, &history);
            has_done_something |= reached.did_something();
            // Nothing is compared from there on.
            assert!(!reached.full);
        });
        if has_done_something {
            break;
        }
    }
    has_done_something
}

/// A shipped program by itself: the name of its trigger and what it waits for, what makes its owner
/// have no other one, and what suits it.
struct Alone {
    owner: (Owner, i64),
    name: String,
    first: Vec<Request>,
    hints: Hints,
}

fn each_alone() -> Vec<Alone> {
    let mut both = both();
    let mut all = Vec::new();
    for (owner, number, script) in scripts(&both.texts) {
        let is_started = |function: &template::Function| {
            function.is_trigger() || function.name.as_bytes().eq_ignore_ascii_case(b"track_prog")
        };
        let triggers = script.functions.iter().filter(|other| is_started(other));
        for trigger in triggers {
            // It can call the others that are no triggers.
            let functions = script.functions.iter();
            let functions = functions.filter(|other| *other == trigger || !is_started(other));
            let script = template::Script {
                functions: functions.cloned().collect(),
                constants: script.constants.clone(),
            };
            let mut hints = Hints::default();
            hints.script(&both.tables, &script);
            let mut first = vec![Request::Program(owner, number, written(&script))];
            if owner == Owner::Mob {
                first.insert(0, Request::Bare(number));
            }
            all.push(Alone {
                owner: (owner, number),
                name: format!("{}({})", trigger.name, trigger.parameters),
                first,
                hints,
            });
        }
    }
    for (number, programs) in &both.texts.old {
        let number = i64::from(number.0);
        for program in programs {
            let mut hints = Hints::default();
            hints.old(&both.tables, program);
            let [argument, commands] = [&program.argument, &program.commands].map(plain);
            let name = format!("{} {}", program.trigger.name(), argument.trim());
            let old = Request::Old(number, program.trigger.name(), argument, commands);
            all.push(Alone {
                owner: (Owner::Mob, number),
                name,
                first: vec![Request::Bare(number), old],
                hints,
            });
        }
    }
    // What is written is what is read again.
    for alone in &all {
        if let Some(Request::Program(owner, number, text)) = alone.first.last() {
            let lines = both.play(0, &alone.first);
            let read = tables::scripts(&lines);
            let [(_, _, script)] = &read[..] else {
                panic!("{owner:?} {number}: {read:?}");
            };
            let functions = functions(script);
            assert!(
                text.ends_with(&functions),
                "{owner:?} {number}: {functions}"
            );
            // The server keeps what comes of each, and the last one first.
            let names = script
                .constants
                .iter()
                .rev()
                .map(|constant| plain(&constant.name));
            let defined = text
                .lines()
                .filter_map(|line| line.strip_prefix("#define "));
            let defined = defined.filter_map(|line| line.split(' ').next());
            assert!(names.eq(defined), "{owner:?} {number}: {script:?}");
        }
    }
    all
}

/// A file with these functions and constants.
fn written(script: &template::Script) -> String {
    let constants = script.constants.iter().map(|constant| {
        let [name, value] = [&constant.name, &constant.expression].map(plain);
        format!("#define {name} {value}\n")
    });
    constants.collect::<String>() + &functions(script)
}

fn functions(script: &template::Script) -> String {
    // The last in the file is the first of the server's list.
    let functions = script.functions.iter().rev().map(|function| {
        let texts = [&function.name, &function.parameters, &function.code];
        let [name, parameters, code] = texts.map(plain);
        format!(">{name}({parameters}) {{{code}}}\n")
    });
    functions.collect()
}

/// A named command in its own shipped file. Only the guard who reports the resulting state
/// is written here. He cannot hear the room command as a speech.
fn school_and_flag_room() {
    let player = |room, level| Request::Player {
        name: "anna",
        room,
        sex: 1,
        level,
    };
    let typed = |word: &str, rest: &str| {
        Request::Fire(Fire::Typed("rcommand", 1, word.into(), rest.into()))
    };
    let report = ">speech_prog(any, who=$n) {\n\
                  Log(Str(GetFlags(who, \"Home\")))\n\
                  Log(\"team=\" + GetVar(who, \"ctf_team\"))\n}\n";
    for (room, level, home, word, rest, after, team) in [
        (1820, 10, 1800, "down", "", "1800", "red"),
        (1820, 11, 1800, "down", "", "3001", "red"),
        (1820, 11, 3005, "down", "", "3005", "red"),
        (33396, 20, 3001, "reset", "  state  ", "3001", ""),
        (33396, 20, 3001, "reset", "states", "3001", "red"),
    ] {
        let history = [
            Request::Program(Owner::Mob, GUARD, report.into()),
            player(room, level),
            Request::Mob(GUARD, room),
            Request::Set(1, "home", home.to_string()),
            Request::Variable("c1".into(), "ctf_team".into(), format!("1:{}", Hex(b"red"))),
            typed(word, rest),
            super::says(1, "report"),
        ];
        let reached = both().same(1, &history);
        let expected = [
            after.as_bytes().to_vec(),
            format!("team={team}").into_bytes(),
        ];
        assert_eq!(reached.said, expected, "{history:?}");
    }
    for (word, rest, answers) in [
        ("help", "  instructions  ", true),
        ("help", "hun", true),
        ("help", "bread", false),
        ("startq", "1", false), // Anna is no god.
    ] {
        let history = [player(33396, 20), typed(word, rest)];
        let reached = both().same_or_nothing(1, &history);
        assert_eq!(reached.did_something(), answers, "{history:?}");
    }
    for level in [10, 11] {
        let history = [
            player(ROOM, level),
            Request::Mob(1807, ROOM),
            Request::Set(2, "mana", "0".into()),
            Request::Fire(Fire::Typed("command", 1, "grovel".into(), String::new())),
        ];
        let reached = both().same_or_nothing(1, &history);
        if level == 11 {
            assert!(!reached.did_something(), "{reached:?}");
            continue;
        }
        let spells: Vec<_> = reached
            .lines
            .iter()
            .filter_map(|line| {
                let mut words = std::str::from_utf8(line).unwrap().split_ascii_whitespace();
                if words.next() == Some("cas") {
                    words.next()
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            spells,
            [
                "'heal'",
                "'sanc'",
                "'bless'",
                "'armor'",
                "'refresh'",
                "'str'"
            ]
        );
        assert!(reached.changes > 0, "the healer takes his mana back");
    }
}

/// Every program that monsters, items, rooms and zones are shipped with, by itself, with people and
/// events that suit it, until it does something: the same comes of it. By itself, so that none is
/// taken for compared because another one of the same monster did something.
#[test]
fn each_shipped_program_does_the_same() {
    school_and_flag_room();
    let mut never = Vec::new();
    for alone in each_alone() {
        let (owner, number) = alone.owner;
        if is_played_by_hand(&alone) {
            continue;
        }
        let name = format!("{owner:?} {number}: {}", alone.name);
        // Why these never do anything is known, and scenes add nothing to that.
        let most = if NEVER.contains(&&*name) { 10 } else { 300 };
        if !does_something(alone.owner, &alone.first, &alone.hints, most) {
            never.push(name);
        }
    }
    assert_eq!(never, NEVER);
}

/// What builders wrote that never does anything in the server either.
const NEVER: [&str; 7] = [
    // Only monster 1808 would answer, and it has no programs.
    "Mob 1807: speech_prog(heal, ch=$n, mob=$t)",
    // A chance of 1 is none: a number from 1 to 100 has to be smaller.
    "Mob 699: rand_prog 1",
    // An item would have to be called "100".
    "Mob 3160: give_prog 100",
    // These ask what `$n` is. It is the monster itself, and nobody for an entry_prog.
    "Mob 4007: rand_prog 20",
    "Mob 4131: entry_prog 80",
    "Mob 30007: rand_prog 20",
    "Mob 32201: rand_prog 50",
];

/// The room of each team in the game with the flags, its name, and its hunters.
const RED: (i64, &str, i64) = (33300, "red", 32402);
const BLUE: (i64, &str, i64) = (33338, "blue", 32403);

/// The place of a room's zone among all zones.
fn zone_of(room: i64) -> i64 {
    both().tables.rooms[&room].zone.into()
}

/// The programs of the game with the flags do nothing but for a player who is in a team, and with
/// words of their own, which no scene finds by chance.
#[test]
fn the_flag_game_is_the_same() {
    for (room, team, hunter) in [RED, BLUE] {
        let player = |name, room| Request::Player {
            name,
            room,
            sex: 1,
            level: 20,
        };
        let variable = |who: &str, name: &str, value: &str| {
            let value = format!("1:{}", Hex(value.as_bytes()));
            Request::Variable(who.into(), name.into(), value)
        };
        let typed =
            |who, word: &str, rest: &str| Fire::Typed("rcommand", who, word.into(), rest.into());
        let people = |job: i64| {
            vec![
                player("anna", room),
                Request::Mob(hunter, room),
                player("bert", room),
                player("Zoe", ROOM),
                variable("c1", "ctf_team", team),
                variable("c2", "hunt_target", "bert"),
                Request::Variable("c2".into(), "hunt".into(), format!("0:{job}")),
            ]
        };
        for job in 0..5 {
            let mut history = people(job);
            history.push(Request::Fire(typed(1, "tasks", "")));
            both().same(1, &history);
        }
        let orders = [
            "",
            "1",
            "one defend",
            "1 defend",
            " 1 Attack",
            "1 return",
            "1 kill bert",
            "1 kill anna",
            "1 kill zoe",
            "1 kill nobody",
            "2 defend",
            "1 dance",
        ];
        for order in orders {
            let mut history = people(1);
            history.push(Request::Fire(typed(1, "settask", order)));
            both().same(1, &history);
        }
        // Whoever dies there comes to the room of their team.
        let mut history = people(1);
        for name in ["zdeath", "zarena"] {
            history.push(Request::Fire(Fire::Who(name, 1)));
        }
        assert!(both().same(1, &history).calls > 0);
        // Bert is in no team.
        let mut history = people(1);
        history.push(Request::Fire(Fire::Who("zarena", 3)));
        history.extend(["tasks", "settask"].map(|word| Request::Fire(typed(3, word, ""))));
        let reached = both().same_or_nothing(1, &history);
        assert!(!reached.did_something(), "{reached:?}");
        for said in ["set levels 12", "generate 5", "generate 1", "help"] {
            let mut history = people(1);
            history.extend([
                Request::Mob(hunter, room),
                Request::Mob(hunter, room),
                Request::Set(1, "fighting", "4".into()),
            ]);
            if said != "help" {
                history.push(Request::Set(1, "trust", "58".into()));
            }
            history.push(Request::Fire(Fire::Said("speech2", 1, said.into())));
            let reached = both().same(1, &history);
            assert!(!reached.lines.is_empty(), "{said}: {reached:?}");
        }
    }
}
