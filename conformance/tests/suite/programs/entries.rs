//! Each function, block, operator, check, variable and trigger of the two languages, one by one,
//! with every kind of value, on both sides.

use game::program::{Assignment, Block, Builtin, OPERATORS};

use super::{GUARD, OTHER_GUARD, ROOM, anna, says};
use conformance::programs::both::both;
use conformance::programs::host::Reached;
use conformance::programs::play::{Fire, Owner, Place, Request};

/// Another room, with nobody in it.
const EMPTY: i64 = 3005;
const LOAF: i64 = 3010;

/// What each kind of value can be: a number, a text, a character, an item, a room, or none, also
/// one of those that is not there.
const VALUES: [&str; 14] = [
    "0", "2", "3001", "(0 - 1)", "\"\"", "\"anna\"", "\"Aff\"", "\"hour\"", "me", "who", "nobody",
    "loaf", "nothing", "here",
];
const FEW: [&str; 6] = ["1", "\"nn\"", "me", "loaf", "here", "nobody"];

/// A program for the guard with these lines, in as many functions as it needs: the server reads
/// none that is longer than 4096 letters.
fn program(lines: &[String]) -> String {
    const LONGEST: usize = 3000;
    let mut text = String::new();
    let mut code = String::new();
    let mut end = |code: &mut String| {
        if !code.is_empty() {
            text += &format!(
                ">speech_prog(any, me=$t, who=$n) {{\n %nobody = GetChar(\"nosuch\")\n \
                 %loaf = GetObj(\"bread\")\n %nothing = GetObj(\"nosuch\")\n \
                 %here = GetInRoom(me)\n{code}}}\n"
            );
            code.clear();
        }
    };
    for line in lines {
        code += &format!(" {line}\n");
        if code.len() > LONGEST {
            end(&mut code);
        }
    }
    end(&mut code);
    text
}

/// The guard, Anna and another guard in a room, with a loaf on the floor and one in her hands.
fn scene(lines: &[String]) -> Vec<Request> {
    vec![
        Request::Program(Owner::Mob, GUARD, program(lines)),
        Request::Mob(GUARD, ROOM),
        anna(),
        Request::Mob(OTHER_GUARD, ROOM),
        Request::Item(LOAF, Place::Held(2)),
        Request::Item(LOAF, Place::Room(ROOM)),
        Request::Item(LOAF, Place::Worn(1, 1)),
        Request::Set(3, "master", "2".into()),
        Request::Set(3, "fighting", "2".into()),
        Request::Watch(EMPTY),
        Request::Time(7, 3, 11, 460),
        says(2, "hi"),
    ]
}

fn compare(lines: &[String]) -> Reached {
    both().same(1, &scene(lines))
}

/// A call, and then its result as a variable that the guard keeps: so what kind it is and whom it
/// is about is compared.
fn shown(line: String) -> [String; 2] {
    [line, "SetVar(me, \"result\", v)".into()]
}

fn call(name: &str, arguments: &[&str]) -> [String; 2] {
    shown(format!("%v = {name}({})", arguments.join(", ")))
}

/// Every function with none, one and two of the values, whatever it takes, and with three and
/// more of a few.
#[test]
fn every_function_gives_what_the_server_gives() {
    for builtin in Builtin::ALL {
        let name = builtin.name();
        let mut lines = Vec::new();
        lines.extend(call(name, &[]));
        for a in VALUES {
            lines.extend(call(name, &[a]));
            for b in VALUES {
                lines.extend(call(name, &[a, b]));
            }
        }
        for a in FEW {
            for b in FEW {
                for c in FEW {
                    lines.extend(call(name, &[a, b, c]));
                }
                lines.extend(call(name, &["\"nn\"", a, "who", b]));
                lines.extend(call(name, &[a, "\"nn\"", "1", b]));
            }
        }
        lines.extend(call(name, &["1", "2", "3", "4", "5"]));
        println!("{name}: {:?}", compare(&lines));
    }
}

/// The words and numbers that some functions know, and those just beside them.
#[test]
fn every_word_that_a_function_knows() {
    let mut lines = Vec::new();
    let flags = [
        "NPC", "PC", "Aff", "Aff2", "Level", "HP", "Mana", "MaxHP", "MaxMana", "Exp", "Home",
        "Clan", "Wear", "Extra", "Type", "Flags", "Room", "Exits", "Door", "npc", "",
    ];
    let things = ["me", "who", "loaf", "here", "nobody", "nothing"];
    let mut kinds: Vec<String> = flags.iter().map(|word| format!("\"{word}\"")).collect();
    kinds.extend((-1..14).map(|number| format!("({number})")));
    for thing in things {
        for kind in &kinds {
            lines.extend(call("GetFlags", &[thing, kind]));
            for direction in ["(0 - 1)", "0", "5", "6"] {
                lines.extend(call("GetFlags", &[thing, kind, direction]));
            }
        }
    }
    for word in ["Hour", "day", "MONTH", "Year", "minute"] {
        lines.extend(call("GetTime", &[&format!("\"{word}\"")]));
    }
    for place in -1..20 {
        lines.extend(call("GetObjEquip", &["me", &format!("({place})")]));
    }
    compare(&lines);

    // One at a time, and on people of their own: some of them change who can do anything.
    for thing in things {
        for kind in &kinds {
            for value in ["8", "0", "4294967297"] {
                let mut lines = vec![format!("SetFlags({thing}, {kind}, {value})")];
                lines.extend(call("GetFlags", &[thing, kind]));
                for direction in ["(0 - 1)", "0", "5", "6"] {
                    lines.push(format!("SetFlags({thing}, {kind}, {value}, {direction})"));
                }
                compare(&lines);
            }
        }
    }
}

/// Every operator, and some that do not exist, between every two values.
#[test]
fn every_operator_gives_what_the_server_gives() {
    let unknown = ["=", "=>", "**", "&&&", "<>"];
    let operators = OPERATORS.iter().map(|(name, _)| *name).chain(unknown);
    for operator in operators {
        let mut lines = Vec::new();
        for a in VALUES {
            for b in VALUES {
                lines.extend(shown(format!("%v = {a} {operator} {b}")));
                lines.push(format!("if({a} {operator} {b}) {{"));
                lines.push(" Log(\"yes\")".into());
                lines.push("}".into());
            }
            lines.extend(shown(format!("%v = {a} {operator}")));
        }
        println!("{operator}: {:?}", compare(&lines));
    }
}

/// Every way to give a variable a value, whatever it had and whatever comes.
#[test]
fn every_assignment_does_what_the_server_does() {
    let unknown = ["==", "=+", "&&=", "?=", "!="];
    let all: Vec<String> = Assignment::all().chain(unknown.map(String::from)).collect();
    for assignment in all {
        let mut lines = Vec::new();
        for a in VALUES {
            for b in VALUES {
                lines.push(format!("%v = {a}"));
                lines.extend(shown(format!("%v {assignment} {b}")));
            }
        }
        lines.push(format!("%new {assignment} 5"));
        lines.push("SetVar(me, \"new\", new)".into());
        println!("{assignment}: {:?}", compare(&lines));
    }
}

/// Every block with every kind of value, and with too few and too many.
#[test]
fn every_block_does_what_the_server_does() {
    for block in Block::ALL {
        let name = block.name();
        let mut lines = Vec::new();
        let mut add = |arguments: &[&str]| {
            lines.push(format!("{name}({}) {{", arguments.join(", ")));
            lines.push(" Log(\"in\")".into());
            lines.push(" SetVar(me, \"v\", v)".into());
            lines.push(" [\n  say $v\n ]".into());
            if *block == Block::While {
                lines.push(" break".into());
            }
            lines.push("}".into());
            lines.push("SetVar(me, \"after\", v)".into());
        };
        add(&[]);
        for a in VALUES {
            add(&[a]);
            add(&["\"v\"", a]);
            add(&[a, "here"]);
            add(&["\"v\"", a, "1"]);
            add(&["\"v\"", "here", a]);
        }
        for direction in -1..7 {
            add(&["\"v\"", "here", &format!("({direction})")]);
        }
        lines.push(" [ say all in one line ]".into());
        println!("{name}: {:?}", compare(&lines));
    }
}

/// The guard has this program in the older language, and something starts it.
fn old_scene(trigger: &'static str, argument: &str, commands: String, fire: Fire) -> Vec<Request> {
    vec![
        Request::Old(GUARD, trigger, argument.into(), commands),
        Request::Mob(GUARD, ROOM),
        anna(),
        Request::Item(LOAF, Place::Held(1)),
        Request::Item(LOAF, Place::Room(ROOM)),
        Request::Set(1, "gold", "100".into()),
        Request::Fire(fire),
    ]
}

/// Every check about everybody it can be asked about, with every operator and a few values.
#[test]
fn every_check_answers_as_the_server_does() {
    let arguments = [
        "$i", "$n", "$t", "$r", "$o", "$p", "$x", "", "i", "3010", "$i,$n", "$n,$i",
    ];
    let tests = [
        "", " == 0", " == 1", " != 1", " > 0", " < 50", " >= 2", " <= 2", " & 1", " | 1",
        " == anna", " != anna", " != zoe", " ! 1", " / Anna", " !/ nn", " ==", " =",
    ];
    let names = game::program::old::checks().chain(["nosuch"]);
    for name in names {
        for argument in arguments {
            let mut commands = String::new();
            for test in tests {
                commands +=
                    &format!("if {name}({argument}){test}\nsay yes{test}\nelse\nsay no\nendif\n");
            }
            commands += "say end\n";
            let speech = Fire::Said("speech", 2, "hi".into());
            both().same(1, &old_scene("speech_prog", "hi", commands.clone(), speech));
            let gift = Fire::Three("give", 1, 2, 1);
            both().same(1, &old_scene("give_prog", "all", commands, gift));
        }
    }
}

/// Every letter behind a `$`, with and without somebody or something that it can mean.
#[test]
fn every_letter_means_what_it_means_in_the_server() {
    let letters: Vec<char> = (33..127_u8).map(char::from).collect();
    let mut commands = String::new();
    for letter in &letters {
        commands += &format!("say ${letter}.\n");
    }
    let act = |target: &str, item| Fire::Act {
        mob: 1,
        actor: 2,
        item,
        target: target.into(),
        text: "anna 100".into(),
    };
    for (target, item) in [("c2", 1), ("c1", 0), ("i2", 1), ("c9", 9), ("i1", 0)] {
        let mut history = old_scene("act_prog", "100", commands.clone(), act(target, item));
        history.push(Request::Fire(Fire::Who("acts", 1)));
        both().same(1, &history);
    }
    both().same(
        1,
        &old_scene("rand_prog", "100", commands, Fire::Who("random", 1)),
    );
}

/// What stands between the parentheses of a program that a trigger starts.
fn heads() -> Vec<String> {
    let first = [
        "",
        "100",
        "0",
        "50",
        "any",
        "all",
        "hi",
        "hi, hi",
        "1, hi",
        "2, no, hi",
        "2, no",
        "all, 2, hi, you",
        "all, 2, hi, no",
        "all, hi",
        "all, 3, hi",
        "3, hi, 5, you",
        "morning",
        "noon",
        "night",
        "midnight",
        "8",
        "20",
        "100, 2",
        "100, 0",
        "100, hi",
        "look",
        "1, look",
        "all, 1, look",
        "loaf",
        "1, loaf",
        "x=$t",
        "x=$n",
        "-1",
        "1 + 1",
        "\"hi\"",
    ];
    first.map(String::from).to_vec()
}

/// Every trigger of the newer language with every kind of head.
#[test]
fn every_trigger_starts_what_the_server_starts() {
    let fires = |owner: Owner| -> Vec<(&'static str, Vec<Fire>)> {
        let typed = |name| {
            let typed = |word: &str| Fire::Typed(name, 1, word.into(), "x y".into());
            vec![typed("look"), typed("lo"), typed("hi")]
        };
        let said = |name| {
            vec![
                Fire::Said(name, 1, "hi you".into()),
                Fire::Said(name, 1, "no".into()),
            ]
        };
        match owner {
            Owner::Mob => vec![
                (
                    "weather_prog",
                    [8, 12, 20, 24, 5]
                        .map(|hour| Fire::Two("weather2", 2, hour))
                        .to_vec(),
                ),
                ("greet_prog", vec![Fire::Who("greet2", 1)]),
                ("all_greet_prog", vec![Fire::Who("greet2", 1)]),
                ("rand_prog", vec![Fire::Who("random2", 2); 3]),
                ("give_prog", vec![Fire::Three("give2", 2, 1, 1)]),
                ("speech_prog", said("speech2")),
                ("death_prog", vec![Fire::Two("death2", 2, 1)]),
                ("fight_prog", vec![Fire::Two("fight2", 2, 1)]),
                ("entry_prog", vec![Fire::Who("entry2", 2)]),
                ("kill_prog", vec![Fire::Two("kill2", 2, 1)]),
                ("command_prog", typed("command")),
            ],
            Owner::Object => vec![
                ("wear_prog", vec![Fire::Two("wear", 1, 1)]),
                ("remove_prog", vec![Fire::Two("remove", 1, 1)]),
                ("get_prog", vec![Fire::Two("get", 1, 1)]),
                ("drop_prog", vec![Fire::Two("drop", 1, 1)]),
                ("fight_prog", vec![Fire::Two("ofight", 1, 2)]),
                ("rand_prog", vec![Fire::All("orandom"); 2]),
                ("command_prog", typed("ocommand")),
            ],
            Owner::Room => vec![
                ("speech_prog", said("rspeech")),
                ("rand_prog", vec![Fire::All("rrandom"); 2]),
                ("command_prog", typed("rcommand")),
            ],
            Owner::Zone => vec![
                ("death_prog", vec![Fire::Who("zdeath", 1)]),
                ("arena_prog", vec![Fire::Who("zarena", 1)]),
                ("track_prog", vec![Fire::Who("ztrack", 1)]),
            ],
        }
    };
    let zone = {
        let both = both();
        let zone = both.tables.zones.iter().position(|(top, _)| *top > ROOM);
        zone.unwrap() as i64
    };
    for (owner, number) in [
        (Owner::Mob, GUARD),
        (Owner::Object, LOAF),
        (Owner::Room, ROOM),
        (Owner::Zone, zone),
    ] {
        for (trigger, fires) in fires(owner) {
            for head in heads() {
                let text = [
                    ("", "return 1"),
                    (
                        ", me=$t, who=$n, w=$m, s=$s, a=$a, it=$o, r=$r, rm=$rm",
                        "return 0",
                    ),
                ];
                let functions = text.map(|(more, end)| {
                    format!(">{trigger}({head}{more}) {{\n Log(\"{trigger}\")\n SetVar(who, \"w\", w)\n {end}\n}}\n")
                });
                for text in [
                    functions.concat(),
                    functions[0].clone(),
                    functions[1].clone(),
                ] {
                    let mut history = vec![
                        Request::Program(owner, number, text),
                        anna(),
                        Request::Mob(GUARD, ROOM),
                        Request::Item(LOAF, Place::Held(1)),
                        Request::Pulse(30),
                    ];
                    history.extend(fires.iter().cloned().map(Request::Fire));
                    both().same(1, &history);
                }
            }
        }
    }
}
