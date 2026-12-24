//! Programs that nobody wrote, in both languages, and the shipped ones with people that nobody
//! made.

use std::collections::{BTreeMap, BTreeSet};

use ephyra::{Config, Source};

use super::scene::{Hints, scene};
use super::{GUARD, ROOM};
use crate::{cover, reaches};
use conformance::programs::both::both;
use conformance::programs::host::Reached;
use conformance::programs::play::{Owner, Request};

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
                line("%round = 0".into());
                line(format!("While(round < {}) {{", g.int(1..4)));
                line(" %round += 1".into());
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

/// A file with a function for a trigger and one that it can call.
fn program(g: &mut Source, owner: Owner, trigger: &str, head: &str) -> String {
    let mut text = String::from("#define limit 5\n");
    let names = "me=$t, who=$n, it=$o, here=$rm, w=$m, s=$s, a=$a";
    text += &format!(
        ">{trigger}({head}, {names}) {{\n %count = {}\n %text = \"x\"\n %other = who\n",
        g.int(0..5)
    );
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
    text += "}\n>helps(n) {\n %count = n\n %who = GetChar(\"anna\")\n %text = \"y\"\n";
    lines(g, 1, 1, &mut text);
    text += " return count + 1\n}\n";
    text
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

fn note(reached: &Reached) {
    let counts = [
        reached.calls,
        reached.gone,
        reached.nested,
        reached.complaints,
    ];
    for (outcome, count) in OUTCOMES.iter().zip(counts) {
        cover(count > 0, *outcome);
    }
}
const OUTCOMES: [&str; 4] = [
    "does something",
    "somebody leaves",
    "a program within a program",
    "a complaint",
];

/// Cases of a test here: more when `PROGRAM_CASES` says how many times as many.
fn cases(usual: u64) -> u64 {
    let times = std::env::var("PROGRAM_CASES").map_or(1, |times| times.parse().unwrap());
    usual * times
}

#[test]
fn generated_programs_do_the_same() {
    let inputs = |g: &mut Source| {
        let (owner, number, trigger, head) = *g.pick(&[
            (Owner::Mob, GUARD, "speech_prog", "any"),
            (Owner::Mob, GUARD, "greet_prog", "100"),
            (Owner::Mob, GUARD, "command_prog", "all, 0"),
            (Owner::Mob, GUARD, "give_prog", "all"),
            (Owner::Mob, GUARD, "fight_prog", "90"),
            (Owner::Object, LOAF, "wear_prog", "100"),
            (Owner::Object, LOAF, "command_prog", "all, 0"),
            (Owner::Object, LOAF, "rand_prog", "100, 1"),
            (Owner::Room, ROOM, "speech_prog", "any"),
            (Owner::Room, ROOM, "rand_prog", "100, 1"),
            (Owner::Room, ROOM, "command_prog", "all, 0"),
        ]);
        let text = program(g, owner, trigger, head);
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
    reaches(&OUTCOMES, cases(300), inputs, |(seed, history)| {
        note(&both().same(seed, &history));
    });
}

#[test]
fn generated_programs_of_the_older_language_do_the_same() {
    let inputs = |g: &mut Source| {
        let (trigger, argument) = *g.pick(&[
            ("speech_prog", "hi anna"),
            ("speech_prog", "p hi there"),
            ("act_prog", "hi"),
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
        ]);
        let mut code = String::new();
        old_program(g, 3, &mut code);
        let hints = Hints {
            words: vec!["anna".into(), "hi".into(), "hi there".into()],
            items: vec![LOAF],
            old_triggers: BTreeSet::from([trigger]),
            ..Hints::default()
        };
        let mut history = scene(g, Owner::Mob, GUARD, &hints, &both().tables);
        history.insert(0, Request::Old(GUARD, trigger, argument.into(), code));
        (g.int(0..u64::MAX), history)
    };
    reaches(&OUTCOMES, cases(300), inputs, |(seed, history)| {
        note(&both().same(seed, &history));
    });
}

/// Every monster, item, room and zone that has shipped programs, each with people and events that
/// suit them: what each of the programs does is the same.
#[test]
fn shipped_programs_do_the_same() {
    let owners = {
        let both = both();
        let mut owners: BTreeMap<(u8, i64), (Owner, Hints)> = BTreeMap::new();
        let texts = &both.texts;
        let scripts = (texts
            .monsters
            .iter()
            .map(|(n, script)| (Owner::Mob, i64::from(n.0), script)))
        .chain(
            texts
                .items
                .iter()
                .map(|(n, script)| (Owner::Object, i64::from(n.0), script)),
        )
        .chain(
            texts
                .rooms
                .iter()
                .map(|(n, script)| (Owner::Room, n.0, script)),
        )
        .chain(
            texts
                .zones
                .iter()
                .map(|(n, script)| (Owner::Zone, n.0 as i64, script)),
        );
        for (owner, number, script) in scripts {
            let entry = owners
                .entry((owner as u8, number))
                .or_insert((owner, Hints::default()));
            entry.1.script(&both.tables, script);
        }
        for (number, programs) in &texts.old {
            let key = (Owner::Mob as u8, i64::from(number.0));
            let entry = owners.entry(key).or_insert((Owner::Mob, Hints::default()));
            for program in programs {
                entry.1.old(&both.tables, program);
            }
        }
        owners
    };
    let mut silent = Vec::new();
    let each = cases(2);
    for ((_, number), (owner, hints)) in &owners {
        let mut calls = 0;
        let inputs = |g: &mut Source| {
            let history = scene(g, *owner, *number, hints, &both().tables);
            (g.int(0..u64::MAX), history)
        };
        let report = ephyra::check(&Config::default().tests(each), inputs, |(seed, history)| {
            calls += both().same(seed, &history).calls;
        });
        report.assert_passed();
        if calls == 0 {
            silent.push(format!("{owner:?} {number}"));
        }
    }
    println!(
        "{} owners of programs, and these did nothing: {silent:?}",
        owners.len()
    );
    assert!(silent.len() * 5 < owners.len(), "{silent:?}");
}
