//! Each function, block, operator, check, variable and trigger of the two languages, one by one,
//! with every kind of value, on both sides.

use game::program::{Assignment, Block, Builtin, OPERATORS};

use super::{GUARD, OTHER_GUARD, ROOM, anna, bert, says};
use conformance::programs::both::both;
use conformance::programs::play::{Event, Fire, Owner, Place, Request};

/// Another room, with nobody in it.
const EMPTY: i64 = 3005;
const LOAF: i64 = 3010;

/// What each kind of value can be: a number, a text, a character, an item, a room, or none, also
/// one of those that is not there. The largest number is that of the loaf where only 32 bits count.
const VALUES: [&str; 17] = [
    "0",
    "2",
    "3001",
    "4294970306",
    "(0 - 1)",
    "((0 - 9223372036854775807) - 1)",
    "\"\"",
    "\"anna\"",
    "\"Aff\"",
    "\"hour\"",
    "me",
    "who",
    "shape",
    "nobody",
    "loaf",
    "nothing",
    "here",
];
const FEW: [&str; 6] = ["1", "\"nn\"", "me", "loaf", "here", "nobody"];

/// Each function of a [`program`] says so when it has done all its lines.
const TO_THE_END: &str = "to the end";

/// A program for the guard with these lines, in as many functions as it needs: the server reads
/// none that is longer than 4096 letters. A block stays in one of them.
fn program(lines: &[String]) -> String {
    const LONGEST: usize = 3000;
    let mut text = String::new();
    let mut code = String::new();
    let mut end = |code: &mut String| {
        if !code.is_empty() {
            text += &format!(
                ">speech_prog(any, me=$t, who=$n) {{\n %nobody = GetChar(\"nosuch\")\n \
                 %loaf = GetObj(\"bread\")\n %nothing = GetObj(\"nosuch\")\n \
                 %here = GetInRoom(me)\n %shape = GetVar(me, \"shape\")\n{code} Log(\"{TO_THE_END}\")\n}}\n"
            );
            code.clear();
        }
    };
    for line in lines {
        code += &format!(" {line}\n");
        let is_whole = code.matches('{').count() == code.matches('}').count();
        if code.len() > LONGEST && is_whole {
            end(&mut code);
        }
    }
    end(&mut code);
    text
}

/// The guard, Anna and another guard in a room, with a loaf on the floor and one in her hands, and
/// Bert in the shape of a guard.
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
        Request::Mob(OTHER_GUARD, ROOM),
        bert(),
        Request::Set(5, "shape", "4".into()),
        Request::Set(4, "trust", "1".into()),
        Request::Variable("c1".into(), "shape".into(), "2:4".into()),
        Request::Watch(EMPTY),
        Request::Time(7, 3, 11, 460),
        says(2, "hi"),
    ]
}

/// Compares what comes of these lines, all of which are done, and gives what they say.
fn compare(lines: &[String]) -> Vec<String> {
    let scene = scene(lines);
    let Request::Program(_, _, text) = &scene[0] else {
        unreachable!()
    };
    let functions = text.matches(">speech_prog").count();
    let reached = both().same(1, &scene);
    let said = reached.said.iter();
    let said: Vec<_> = said
        .map(|said| String::from_utf8_lossy(said).into_owned())
        .collect();
    let ends = said.iter().filter(|said| *said == TO_THE_END).count();
    assert_eq!(ends, functions, "one does not come to its end:\n{text}");
    said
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
        compare(&lines);
    }
}

/// Texts with numbers, signs, dots, spaces and words, for each function that takes one, and for
/// those that take a piece of one or look for one in it, with places before, in and behind it.
#[test]
fn every_text_that_a_function_reads() {
    let numbers = [
        "12",
        " 12",
        "+5",
        "-7",
        "- 7",
        "--7",
        "12abc",
        "abc12",
        "1.5",
        "1..5",
        ".",
        "-",
        "007",
        "4294967297",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775808",
        "99999999999999999999",
        "-99999999999999999999",
    ];
    let texts = ["", "a", "Hello", "hello Hello, el"];
    let quoted = |text: &&str| format!("\"{text}\"");
    let mut lines = Vec::new();
    for text in numbers.iter().chain(&texts).map(quoted) {
        for builtin in Builtin::ALL {
            lines.extend(call(builtin.name(), &[&text]));
        }
    }
    compare(&lines);

    let places = ["(0 - 1)", "0", "1", "2", "4", "5", "6", "14", "15", "16"];
    let most = "9223372036854775807";
    let mut lines = Vec::new();
    for text in texts.iter().map(quoted) {
        for from in places.iter().chain([&most]) {
            for name in ["Left", "Right"] {
                lines.extend(call(name, &[&text, from]));
            }
            for much in places.iter().chain([&most]) {
                lines.extend(call("Mid", &[&text, from, much]));
            }
            for wanted in ["", "h", "EL", "el", "lo", "hello", "x", "hello Hello, el!"] {
                lines.extend(call("InStr", &[&text, &quoted(&wanted), from]));
            }
        }
    }
    // What these give is more than one of their complaints. They are all in the last function.
    lines.push("Log(Mid(\"Hello\", 1, 3))".into());
    lines.push("Log(Mid(\"Hello\", 1, 5))".into());
    lines.push("Log(Mid(\"Hello\", (0 - 1), 5))".into());
    lines.push("Log(Str(InStr(\"hello Hello\", \"HELLO\", 1)))".into());
    let said = compare(&lines);
    let expected = ["ell", "<overflow>", "<bad params>", "6", TO_THE_END];
    assert!(said.windows(5).any(|said| said == expected), "{said:?}");
}

/// What somebody has, by name and by number, in their hands and worn, and what lies in a room.
#[test]
fn every_way_to_have_something() {
    let mut lines = Vec::new();
    let what = [
        "\"bread\"",
        "\"loaf bread\"",
        "\"2.bread\"",
        "\"sword\"",
        "\"\"",
        "3010",
        "3011",
        "(0 - 1)",
        "4294970306",
    ];
    for function in ["HasObj", "GetOnChar"] {
        for owner in ["me", "who", "here", "nobody", "GetChar(\"nosuch\")"] {
            for what in what {
                lines.extend(call(function, &[owner, what]));
            }
        }
    }
    for owner in ["me", "who", "here"] {
        for what in ["\"bread\"", "3010"] {
            lines.push(format!("Log(GetName(HasObj({owner}, {what})))"));
        }
    }
    let said = compare(&lines);
    let found = said.iter().filter(|said| said.contains("bread")).count();
    assert_eq!(found, 6, "{said:?}");

    // The second loaf becomes the first and then the second again as the other is renamed.
    let said = compare(&[
        "SetName(loaf, \"cake\")".into(),
        "%other = GetObj(\"bread\")".into(),
        "Log(GetUName(other))".into(),
        "SetName(loaf, \"loaf\")".into(),
        "Log(GetUName(other))".into(),
        "SetName(loaf, \"cake\")".into(),
        "Log(GetUName(other))".into(),
    ]);
    assert_eq!(said, ["1.bread", "2.bread", "1.bread", TO_THE_END]);
}

/// Of the number of an item, the server takes the low 32 bits: 4294970306 is 3010. So it does with
/// that of a room for whoever is told something there, but not for whoever goes there.
#[test]
fn some_numbers_have_32_bits() {
    let said = compare(&[
        "Log(Str(GetNum(HasObj(me, 4294970306))))".into(),
        "Log(Str(GetNum(LoadObjOnChar(who, 4294970306))))".into(),
        "Log(Str(GetNum(LoadObjOnChar(who, 3010 - 4294967296))))".into(),
        "SendToRoom(\"a\", 4294970297)".into(),
        "SendToRoomExcept(\"b\", 4294970297, who)".into(),
        "SendToRoomExceptTwo(\"c\", 4294970297, who, me)".into(),
        "SendCharToRoom(who, 4294970297)".into(),
    ]);
    assert_eq!(said, ["3010", "3010", "3010", TO_THE_END]);
}

/// Each has a turn who is still there when it comes. In a room and a group only those have one
/// who were there at the beginning, but in a zone also who comes into it meanwhile.
#[test]
fn a_block_goes_on_with_who_is_there() {
    let bert = |room| Request::Player {
        name: "bert",
        room,
        sex: 1,
        level: 10,
    };
    // In Sanctuary, where the guard is, and in the Newbie Academy.
    let (near, far) = (3005, 1846);
    let mut turns = Vec::new();
    for (block, place) in [
        ("ForEachMobInZone", "GetInRoom(me)"),
        ("ForEachMobInZone", "GetZone(GetInRoom(me))"),
        ("ForEachMobInRoom", "GetInRoom(me)"),
        ("ForEachMobInGroup", "me"),
    ] {
        for (from, to) in [
            (far, ROOM),
            (far, near),
            (ROOM, far),
            (near, far),
            (near, ROOM),
        ] {
            let text = format!(
                ">speech_prog(any, me=$t) {{\n {block}(\"one\", {place}) {{\n  \
                 SendCharToRoom(GetChar(\"bert\"), {to})\n  Log(GetName(one))\n }}\n}}\n"
            );
            // Whoever came first has the last turn.
            let history = [
                Request::Program(Owner::Mob, GUARD, text),
                bert(from),
                Request::Mob(GUARD, ROOM),
                anna(),
                Request::Set(1, "master", "2".into()),
                Request::Set(3, "master", "2".into()),
                says(3, "hi"),
            ];
            let said = both().same(1, &history).said;
            let has_a_turn = said.iter().any(|said| said == b"bert");
            turns.push((block, from, to, has_a_turn));
        }
    }
    let of_zone = |(block, _, to, has_a_turn): &(&str, i64, i64, bool)| {
        *block != "ForEachMobInZone" || *has_a_turn == (*to != far)
    };
    assert!(turns.iter().all(of_zone), "{turns:?}");
    let of_room = |(block, from, to, has_a_turn): &(&str, i64, i64, bool)| {
        *block != "ForEachMobInRoom" || *has_a_turn == (*from == ROOM && *to == ROOM)
    };
    assert!(turns.iter().all(of_room), "{turns:?}");
}

/// `DoAt` brings back who is still where it took them, and nobody whom the program has moved on.
#[test]
fn do_at_brings_back_who_is_still_there() {
    const ELSEWHERE: i64 = 1846;
    let goes = |room: i64| format!("SendCharToRoom(me, {room})");
    let to_and_fro = format!("{}\n {}", goes(ELSEWHERE), goes(EMPTY));
    let inside = format!("DoAt({ELSEWHERE}) {{\n {}\n }}", goes(EMPTY));
    for (does, room) in [
        (String::new(), ROOM),
        (goes(ELSEWHERE), ELSEWHERE),
        (goes(ROOM), ROOM),
        (to_and_fro, ROOM),
        (inside, ROOM),
    ] {
        let lines = [
            format!("DoAt({EMPTY}) {{\n {does}\n Log(\"in\")\n }}"),
            "Log(Str(GetNum(GetInRoom(me))))".into(),
        ];
        let said = compare(&lines);
        assert_eq!(said, ["in", &room.to_string(), TO_THE_END], "{does}");
    }
}

/// Where the value of an argument cannot be read, the function gets the one before it once more.
#[test]
fn what_cannot_be_read_is_what_came_before() {
    const SHOW: &str =
        ">show(first, second) {\n Log(second)\n SetVar(me, \"second\", second)\n}\n\n";
    let mut twice = 0;
    for unreadable in [
        "5 +",
        "me + 1",
        "\"a\" * 2",
        "nosuch(1)",
        "GetLevel(me",
        "nosuch",
        "()",
        "",
    ] {
        let speech = format!(
            ">speech_prog(any, me=$t) {{\n show(\"before\", {unreadable})\n Log(\"{TO_THE_END}\")\n}}"
        );
        let history = [
            Request::Program(Owner::Mob, GUARD, format!("{SHOW}{speech}")),
            Request::Mob(GUARD, ROOM),
            anna(),
            says(2, "hi"),
        ];
        let said = both().same(1, &history).said;
        twice += usize::from(said.iter().any(|said| said == b"before"));
    }
    assert!(twice >= 2, "{twice}");
}

/// In a line of commands a name has at most 99 letters.
#[test]
fn a_name_in_a_line_has_an_end() {
    for letters in [98, 99, 100, 150] {
        let name = "x".repeat(letters);
        let lines = [
            format!("SetName(me, \"{name}-y\")"),
            format!("SetName(loaf, \"{name}-y\")"),
            "[\n say $me and $loaf\n]".into(),
        ];
        compare(&lines);
        for ranked in [
            "GetName(me)",
            "GetName(loaf)",
            "GetUName(me)",
            "GetUName(loaf)",
        ] {
            compare(&[format!("Log({ranked})")]);
        }
        compare(
            &[
                &lines[..2],
                &["Log(GetUName(me))".into(), "Log(GetUName(loaf))".into()],
            ]
            .concat(),
        );
    }
}

/// Everybody around hears a command until one of them returns a number, whoever leaves meanwhile.
#[test]
fn a_command_is_heard_by_who_is_still_there() {
    // What the first of them does before it returns something, or does not, and what comes of it
    // if it is a command. The others who hear it are 3 and then 2.
    const COMMAND: &str = "DoWith(me) {\n[\n say so\n]\n}";
    let mut deeds = vec![
        ("", None),
        ("SendCharToRoom(me, 3005)", None),
        ("SendCharToRoom(who, 3005)", None),
    ];
    deeds.extend([1, 2, 3, 4].map(|who| (COMMAND, Some(Event::Gone(who)))));
    deeds.extend([1, 2, 3, 4].map(|who| (COMMAND, Some(Event::Move(who, EMPTY)))));
    deeds.extend([1, 2, 3, 4, 5].map(|item| (COMMAND, Some(Event::Lost(item)))));
    let mut heard = 0;
    for (deed, event) in deeds {
        for returned in ["", "return 0", "return 1", "return 0 - 1", "return \"no\""] {
            let text = format!(
                ">command_prog(all, 0, me=$t, who=$n) {{\n Log(\"heard\")\n {deed}\n {returned}\n}}\n"
            );
            let last = ">command_prog(all, 0, me=$t) {\n Log(\"last\")\n}\n";
            let item = text
                .replace("me=$t", "me=$o")
                .replace("(me", "(GetCarriedBy(me)");
            let mut history = vec![
                Request::Program(Owner::Mob, GUARD, text),
                Request::Program(Owner::Mob, OTHER_GUARD, last.into()),
                Request::Program(Owner::Object, LOAF, item),
                anna(),
                // Whoever came last hears it first.
                Request::Mob(OTHER_GUARD, ROOM),
                Request::Mob(GUARD, ROOM),
                Request::Mob(GUARD, ROOM),
                Request::Item(LOAF, Place::Room(ROOM)),
                Request::Item(LOAF, Place::Held(1)),
                Request::Item(LOAF, Place::Held(1)),
                Request::Item(LOAF, Place::Worn(1, 5)),
                Request::Item(LOAF, Place::Worn(1, 12)),
            ];
            history.extend(event.clone().map(|event| Request::When(1, event)));
            for trigger in ["command", "ocommand"] {
                let typed = Fire::Typed(trigger, 1, "look".into(), " at me".into());
                let history = [&history[..], &[Request::Fire(typed)]].concat();
                let said = both().same(1, &history).said;
                heard += usize::from(said.iter().any(|said| said == b"last"));
            }
        }
    }
    assert!(heard >= 8, "{heard}");
}

/// The words and numbers that some functions know, and those just beside them.
#[test]
fn every_word_that_a_function_knows() {
    let mut lines = Vec::new();
    let flags = [
        "NPC", "PC", "Aff", "Aff2", "Level", "HP", "Mana", "MaxHP", "MaxMana", "Exp", "Home",
        "Clan", "Wear", "Extra", "Type", "Flags", "Room", "Exits", "Door", "npc", "",
    ];
    let things = ["me", "who", "shape", "loaf", "here", "nobody", "nothing"];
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
        compare(&lines);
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
        compare(&lines);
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
        compare(&lines);
    }
    // Here the server finds no end, and the program is over.
    let reached = both().same_or_nothing(1, &scene(&["[ say all in one line ]".into()]));
    assert!(!reached.did_something());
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

/// What a trigger gives its program.
fn gives(owner: Owner, trigger: &str) -> &'static [&'static str] {
    match (owner, trigger) {
        (Owner::Mob, "weather_prog" | "entry_prog") => &["$t"],
        (Owner::Mob, "rand_prog") => &["$t", "$r"],
        (Owner::Mob, "give_prog") => &["$t", "$n", "$o"],
        (Owner::Mob, "speech_prog") => &["$t", "$n", "$m", "$s"],
        (Owner::Mob, "command_prog") => &["$t", "$n", "$m", "$s", "$a"],
        (Owner::Mob, _) => &["$t", "$n"],
        (Owner::Object, "fight_prog") => &["$o", "$n", "$t"],
        (Owner::Object, "rand_prog") => &["$o", "$r"],
        (Owner::Object, "command_prog") => &["$o", "$n", "$m", "$s", "$a"],
        (Owner::Object, _) => &["$o", "$n"],
        (Owner::Room, "speech_prog") => &["$rm", "$n", "$m", "$s"],
        (Owner::Room, "rand_prog") => &["$rm", "$r"],
        (Owner::Room, _) => &["$rm", "$n", "$m", "$s", "$a"],
        (Owner::Zone, "track_prog") => &["$r", "$t"],
        (Owner::Zone, _) => &["$n", "$r"],
    }
}

/// Every trigger of the newer language with every kind of head. Anna keeps all that it gives, so
/// that is compared, too. A program that asks for more does not run.
#[cfg(target_os = "linux")]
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
    let mut observations = Vec::new();
    for (owner, number) in [
        (Owner::Mob, GUARD),
        (Owner::Object, LOAF),
        (Owner::Room, ROOM),
        (Owner::Zone, zone),
    ] {
        let owner_kind = match owner {
            Owner::Mob => "mob",
            Owner::Object => "object",
            Owner::Room => "room",
            Owner::Zone => "zone",
        };
        for (trigger, fires) in fires(owner) {
            let given = gives(owner, trigger);
            let mut ran = [0, 0];
            for head in heads() {
                let name = |given: &str| given.replace('$', "v");
                let parameters = given
                    .iter()
                    .map(|given| format!(", {}={given}", name(given)));
                let parameters = parameters.collect::<String>();
                let kept = given.iter().map(|given| {
                    let name = name(given);
                    format!(" SetVar(GetChar(\"anna\"), \"{name}\", {name})\n")
                });
                let kept = kept.collect::<String>();
                let functions = [
                    (String::new(), String::new(), "return 1"),
                    (parameters.clone(), kept, "return 0"),
                    (
                        parameters + ", more=$no, still=$no",
                        String::new(),
                        "return 2",
                    ),
                ];
                let functions = functions.map(|(more, kept, end)| {
                    format!(">{trigger}({head}{more}) {{\n Log(\"{end}\")\n{kept} {end}\n}}\n")
                });
                // Whoever is in another shape is a player with the name of a monster.
                for (is_shape, text) in [
                    (false, functions.concat()),
                    (true, functions.concat()),
                    (false, functions[0].clone()),
                    (false, functions[1].clone()),
                ] {
                    let first = if is_shape {
                        Request::Mob(OTHER_GUARD, ROOM)
                    } else {
                        anna()
                    };
                    let mut history = vec![
                        Request::Program(owner, number, text),
                        first,
                        Request::Mob(GUARD, ROOM),
                        Request::Item(LOAF, Place::Held(1)),
                        // Others with the same programs, who may not hear it any more.
                        Request::Mob(GUARD, ROOM),
                        Request::Item(LOAF, Place::Held(1)),
                        // Only what somebody wears takes part in a fight.
                        Request::Item(LOAF, Place::Worn(1, 5)),
                        Request::Pulse(30),
                    ];
                    if is_shape {
                        history.extend([anna(), Request::Set(4, "shape", "1".into())]);
                    }
                    history.extend(fires.iter().cloned().map(Request::Fire));
                    let said = both().same_or_nothing(1, &history).said;
                    // Only the script's own Log calls count as having run.
                    if trigger == "entry_prog" {
                        assert!(said.iter().all(|text| text.starts_with(b"return ")));
                    }
                    for (ran, end) in ran.iter_mut().zip(["return 1", "return 0"]) {
                        let is_this = |said: &&Vec<u8>| **said == end.as_bytes();
                        *ran += said.iter().filter(is_this).count();
                    }
                }
            }
            assert!(
                !ran.contains(&0),
                "{trigger} of {owner:?} started none: {ran:?}"
            );
            if let Some(short) = trigger.strip_suffix("_prog") {
                let summary = format!("return1={};return0={}", ran[0], ran[1]);
                observations.push(conformance::inventory::behavior::Observation::paired(
                    format!("{owner_kind} program"),
                    short,
                    "programs::entries::every_trigger_starts_what_the_server_starts",
                    format!("{owner_kind} {number} {trigger}"),
                    trigger,
                    summary.clone(),
                    summary,
                ));
            }
        }
    }
    conformance::inventory::behavior::shows_behaviors(
        "programs::entries::every_trigger_starts_what_the_server_starts",
        &observations,
    );
}
