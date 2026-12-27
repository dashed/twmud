//! How the newer language is read, by `game::program::Script`. The server only works out the constants
//! when it reads a file, so those are compared; what is in functions it reads while they run.

use std::collections::{BTreeMap, BTreeSet};
use std::{fs, thread};

use ephyra::Source;
use game::program::{
    Assignment, Block, Builtin, Literal, OPERATORS, Problem, Problems, Programs, Script, Trigger,
    Wrong,
};
use game::world::template::{self, Constant, Place};
use game::world::text::Text;

use super::{GUARD, WAYS, damaged, guard, middles, nested, said, sanitized, shipped};
use crate::{cover, reaches};
use conformance::program_list;
use conformance::programs::play::{Owner, Request, from_hex};

/// The shipped ones in the newer language, and what is wrong with them.
fn read_shipped() -> (Programs, Problems) {
    Programs::read(shipped())
}

/// The tables of the reader are the server's: `conformance/programs.tsv` has those, and another test
/// compares it with the server.
#[test]
fn the_words_are_those_of_the_server() {
    let list = fs::read_to_string(program_list::path()).unwrap();
    let of = |kind: &str| -> Vec<&str> {
        let rows = list.lines().map(|line| line.split('\t'));
        let rows = rows.filter_map(|mut row| Some((row.next()?, row.next()?, row.next()?)));
        let known = ["used", "never used"];
        let rows = rows.filter(|(of, _, state)| *of == kind && known.contains(state));
        rows.map(|(_, name, _)| name).collect()
    };
    let functions = Builtin::ALL.iter().map(|function| function.name());
    assert_eq!(functions.collect::<Vec<_>>(), of("new function"));
    let blocks = Block::ALL.iter().map(|block| block.name());
    assert_eq!(blocks.collect::<Vec<_>>(), of("new block"));
    // The server calls a `track_prog` as well, which is not in its table.
    let triggers = Trigger::ALL.iter().filter(|trigger| trigger.is_reserved());
    let triggers = triggers.map(|trigger| trigger.name());
    assert_eq!(triggers.collect::<Vec<_>>(), of("new trigger"));
    let operators: BTreeSet<_> = OPERATORS.iter().map(|(name, _)| *name).collect();
    assert_eq!(operators, of("new operator").into_iter().collect());
    let assignments: BTreeSet<String> = Assignment::all().collect();
    let theirs = of("new assignment").into_iter().map(String::from);
    assert_eq!(assignments, theirs.collect());
}

/// All that is wrong in the shipped files. Nobody has mended them: a line that means nothing was
/// passed over by the C++ server too.
///
/// The include file is for the two teams, and each defines those functions. The program of the zone
/// includes it alone, and calls neither of the two that need them.
const WRONG: [&str; 15] = [
    "progs/include/capture_flag/general.prg:39: a value is missing",
    "progs/include/capture_flag/general.prg:39: nothing is called EnemyState",
    "progs/include/capture_flag/general.prg:39: there is no operator \"\"",
    "progs/include/capture_flag/general.prg:42: a value is missing",
    "progs/include/capture_flag/general.prg:42: nothing is called TeamState",
    "progs/include/capture_flag/general.prg:42: there is no operator \"\"",
    "progs/include/capture_flag/general.prg:4: a value is missing",
    "progs/include/capture_flag/general.prg:4: nothing is called TeamColor",
    "progs/include/capture_flag/general.prg:4: there is no operator \"\"",
    "progs/mobprogs/capture_flag/flag_general.prg:35: there is no variable n",
    "progs/mobprogs/capture_flag/flag_general.prg:70: there is no variable n",
    "progs/mobprogs/celest/gabriel.prg:29: there is no variable n",
    "progs/mobprogs/quests/realmquest/inquisitor_one.prg:95: there is no operator \"\"",
    "progs/mobprogs/quests/realmquest/inquisitor_one.prg:95: a value is missing",
    "progs/mobprogs/quests/realmquest/inquisitor_one.prg:99: this means nothing: \
     tempChar = GetCharInRoom(GetVar(aggMob, \"currentMob\"),room)",
];

#[test]
fn what_is_wrong_in_the_shipped_programs_is_known() {
    let (_, problems) = read_shipped();
    let found: BTreeSet<String> = problems.new.iter().map(ToString::to_string).collect();
    assert_eq!(found, WRONG.map(String::from).into());
}

/// Each `#define` of each script, whether it is written as a number or calculated.
#[test]
fn every_constant_is_what_the_server_has() {
    let original = sanitized();
    let mut of_server: BTreeMap<(&str, i64), BTreeMap<&str, i64>> = BTreeMap::new();
    for line in &original.tables {
        let words: Vec<&str> = line.split('\t').collect();
        if let ["constant", owner, number, name, value] = words[..] {
            let script = of_server.entry((owner, number.parse().unwrap()));
            let value = value.parse().expect("a number");
            assert_eq!(script.or_default().insert(name, value), None, "{line}");
        }
    }
    let read = |(owner, number, script): (&'static str, i64, &Script)| {
        let constants = script.constants().iter().map(|(name, value)| {
            let Literal::Number(value) = value else {
                panic!("{value:?} is no number");
            };
            (String::from_utf8(name.clone()).unwrap(), *value)
        });
        ((owner, number), constants.collect::<BTreeMap<_, _>>())
    };
    let (programs, _) = read_shipped();
    let ours: BTreeMap<_, _> = programs.scripts().map(read).collect();
    let ours = ours.into_iter().filter(|(_, all)| !all.is_empty());
    let theirs = of_server.into_iter().map(|(script, all)| {
        let all = all.into_iter().map(|(name, value)| (name.into(), value));
        (script, all.collect())
    });
    let (ours, theirs): (BTreeMap<_, BTreeMap<String, i64>>, BTreeMap<_, _>) =
        (ours.collect(), theirs.collect());
    let count: usize = theirs.values().map(BTreeMap::len).sum();
    assert!(count > 300, "the server has only {count}");
    assert_eq!(ours, theirs);
}

/// A value that needs nothing but earlier constants, of which there are so many: `C0`, `C1` and so
/// on.
fn value(g: &mut Source, constants: usize, depth: usize) -> String {
    let numbers = [
        "0",
        "1",
        "2",
        "7",
        "63",
        "64",
        "007",
        "4294967296",
        "9223372036854775807",
        "9223372036854775808",
    ];
    let texts = ["\"\"", "\"a\"", "\"A\"", "\"7\"", "\"b (c\"", "\"+ 1\""];
    match g.int(0..=if depth == 0 { 6 } else { 9 }) {
        0..=2 => (*g.pick(&numbers)).into(),
        3 | 4 => (*g.pick(&texts)).into(),
        5 | 6 if constants > 0 => format!("C{}", g.int(0..constants)),
        5 | 6 => "3".into(),
        7 => format!("({})", expression(g, constants, depth - 1)),
        8 => format!("!{}", value(g, constants, depth - 1)),
        _ => format!("-{}", value(g, constants, depth - 1)),
    }
}

fn expression(g: &mut Source, constants: usize, depth: usize) -> String {
    let mut text = value(g, constants, depth);
    while g.bool_with(0.45) {
        let space = |g: &mut Source| if g.bool_with(0.7) { " " } else { "" };
        let (operator, _) = g.pick(&OPERATORS);
        let (before, behind) = (space(g), space(g));
        text += &format!("{before}{operator}{behind}{}", value(g, constants, depth));
    }
    text
}

/// One letter less, or one more that means something.
fn damage(g: &mut Source, text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    let at = g.int(0..=bytes.len());
    if at < bytes.len() && g.bool_with(0.5) {
        bytes.remove(at);
    } else {
        bytes.insert(at, *g.pick(b"()\"!-+=/,%x1 "));
    }
    String::from_utf8(bytes).unwrap()
}

fn place(line: usize) -> Place {
    Place {
        file: "a file".into(),
        line,
        record: None,
    }
}

/// As the driver says it.
fn told(value: &Literal) -> String {
    match value {
        Literal::Nothing => "type -1".into(),
        Literal::Number(number) => number.to_string(),
        Literal::Text(text) => format!("text:{}", String::from_utf8_lossy(text.bytes())),
    }
}

/// Patch 0222: without it the server ends at the first one that it cannot read.
///
/// How a value is read, what each operator gives and what goes before what: constants that nobody
/// wrote are what the C++ server makes of them, in eight files at a time. One that is refused here
/// is one about which the server complains.
#[test]
fn a_constant_is_what_the_server_calculates() {
    const OUTCOMES: [&str; 4] = ["a number", "a text", "a constant in another", "refused"];
    let one = |g: &mut Source| {
        let count = g.int(1..=8);
        let mut all: Vec<String> = Vec::new();
        for before in 0..count {
            let text = expression(g, before, 3);
            all.push(if g.bool_with(0.04) {
                damage(g, &text)
            } else {
                text
            });
        }
        all
    };
    let files = move |g: &mut Source| (0..8).map(|_| one(g)).collect::<Vec<_>>();
    reaches(&OUTCOMES, 250, files, |files| {
        for (expressions, values) in files.iter().zip(same_constants(&files)) {
            for (text, value) in expressions.iter().zip(values) {
                cover(value.is_none(), "refused");
                if let Some(value) = value {
                    cover(text.contains('C'), "a constant in another");
                    cover(value.starts_with("text:"), "a text");
                    cover(value.parse::<i64>().is_ok(), "a number");
                }
            }
        }
    });
}

/// Compare every name, even after a refusal. A name bound to nothing is distinct
/// from a missing name and can affect any of the later definitions.
fn same_constants(files: &[Vec<String>]) -> Vec<Vec<Option<String>>> {
    let texts = files.iter().map(|expressions| {
        let named = expressions.iter().enumerate();
        named.map(|(n, text)| format!("#define C{n} {text}\n"))
    });
    let theirs = on_the_server(&texts.map(Iterator::collect).collect::<Vec<String>>());
    let ours = files.iter().zip(theirs).map(|(expressions, theirs)| {
        let constants = expressions.iter().enumerate().map(|(n, text)| Constant {
            name: Text::from(format!("C{n}").into_bytes()),
            // The directive reader strips whitespace around the whole value.
            expression: Text::from(text.trim_ascii().as_bytes().to_vec()),
            at: place(n + 1),
        });
        let (script, problems) = Script::read(&template::Script {
            constants: constants.collect(),
            ..template::Script::default()
        });
        let (theirs, complains) = theirs;
        let mut values = Vec::new();
        for (n, text) in expressions.iter().enumerate() {
            let name = format!("C{n}");
            let mut constants = script.constants().iter();
            let found = constants.find(|(named, _)| *named == name.as_bytes());
            let value = found.map(|(_, value)| told(value));
            assert_eq!(
                value.as_ref(),
                theirs.get(&name),
                "{name} in {expressions:?}"
            );
            if value.is_none() {
                // The server passes over one with nothing behind its name.
                assert!(
                    complains || text.trim_ascii().is_empty(),
                    "{name}: {problems:?}"
                );
            }
            values.push(value);
        }
        // A complaint need not prevent a definition.
        assert!(
            !complains || !problems.is_empty(),
            "{expressions:?}, {theirs:?}"
        );
        values
    });
    ours.collect()
}

/// The constants that the server has after each of these files, and if it complained.
fn on_the_server(texts: &[String]) -> Vec<(BTreeMap<String, String>, bool)> {
    let requests = texts.iter().map(|text| {
        let text = format!("{text}>speech_prog(any) {{\n}}\n");
        Request::Program(Owner::Mob, GUARD, text)
    });
    let lines = sanitized().play(1, &requests.collect::<Vec<_>>());
    assert_eq!(lines.last().unwrap(), "over", "{lines:?}");
    let ends = |line: &String| line.starts_with("program\t");
    let mut files: Vec<_> = lines.split_inclusive(ends).collect();
    // What it says when all is over.
    files.pop();
    assert_eq!(files.len(), texts.len(), "{lines:?}");
    let files = files.into_iter().map(|lines| {
        let mut constants = BTreeMap::new();
        for line in lines {
            if let ["constant", _, _, name, value] = line.split('\t').collect::<Vec<_>>()[..] {
                let text = value.strip_prefix("text:").map(from_hex);
                let text = text.map(|text| format!("text:{}", String::from_utf8_lossy(&text)));
                constants.insert(name.to_owned(), text.unwrap_or_else(|| value.into()));
            }
        }
        let complains = lines.iter().any(|line| line.starts_with("load "));
        (constants, complains)
    });
    files.collect()
}

/// Where a value is missing the server complains in some places, and in others it goes on with
/// nothing, which is not true. The reader says each.
#[test]
fn a_constant_without_a_value_is_nothing() {
    let cases = [
        ("", None),
        ("()", Some("type -1")),
        ("( )", Some("type -1")),
        ("(1#<2)", Some("type -1")),
        ("(1><2)", Some("type -1")),
        ("1><2", Some("type -1")),
        ("(1<<x)", Some("type -1")),
        ("1<<x", None),
        ("!x", Some("1")),
        ("1 == x", Some("type -1")),
        ("1 != x", Some("1")),
        ("1 / 0", Some("0")),
        ("(\"a\"*1)", Some("type -1")),
        ("!", Some("1")),
        ("!()", Some("1")),
        ("!-1", Some("0")),
        ("() || 5", Some("1")),
        ("() && x", Some("type -1")),
        ("() + 1", Some("type -1")),
        ("-", None),
        ("1 +", None),
        ("1 + ", None),
        // The first value decides, and nobody looks at what is behind.
        ("1 ||", Some("1")),
        ("\"a\"||", Some("text:a")),
        ("0 &&", Some("0")),
        ("0 ||", None),
        ("1 &&", None),
        ("x", None),
    ];
    let files = cases.map(|(text, _)| vec![text.to_owned()]);
    for ((text, value), found) in cases.into_iter().zip(same_constants(&files)) {
        assert_eq!(found[0].as_deref(), value, "{text}");
        let constant = Constant {
            name: Text::from(b"ONE".to_vec()),
            expression: Text::from(text.as_bytes().to_vec()),
            at: place(7),
        };
        let problems = read(template::Script {
            constants: vec![constant],
            ..template::Script::default()
        });
        assert!(!problems.is_empty(), "{text}");
        assert!(problems.iter().all(|problem| problem.line == 7), "{text}");
    }
}

/// A function can have a number as its name, and then the number is a call of it.
#[test]
fn a_function_goes_before_a_number() {
    // The first function ends what `on_the_server` takes for a file.
    let text = ">1 (a, b) {\n}\n#define C0 (1<<3)\n>speech_prog(any) {\n}\n";
    let request = Request::Program(Owner::Mob, GUARD, text.into());
    let lines = sanitized().play(1, &[request]);
    assert!(
        lines.iter().any(|line| line.starts_with("load ")),
        "{lines:?}"
    );
    let function = template::Function {
        name: Text::from(b"1".to_vec()),
        parameters: Text::from(b"a, b".to_vec()),
        code: Text::from(b"\n".to_vec()),
        at: place(1),
        code_line: 1,
    };
    let constant = Constant {
        name: Text::from(b"C0".to_vec()),
        expression: Text::from(b"(1<<3)".to_vec()),
        at: place(3),
    };
    assert!(
        lines.iter().any(|line| line.ends_with("\tC0\ttype -1")),
        "{lines:?}"
    );
    let (script, problems) = Script::read(&template::Script {
        functions: vec![function],
        constants: vec![constant],
    });
    let wrong: Vec<_> = problems.iter().map(ToString::to_string).collect();
    assert_eq!(wrong, ["a file:3: a ( is missing"]);
    assert_eq!(script.constants(), &[(b"C0".to_vec(), Literal::Nothing)]);
}

/// Each thing that can be wrong, with the line on which it is said here, and what the server does
/// with the same text, which it only reads when Anna speaks. The line is the third of its file,
/// between one that logs "before" and one that logs "after": where the server stops, "after" is
/// missing.
#[test]
fn each_mistake_is_found_where_it_is() {
    let mistakes: [(&str, &str, &[&str], &[&str]); 36] = [
        (
            "any",
            "hello",
            &["3: this means nothing: hello"],
            &[
                "before",
                "Illegal syntax: hello (in speech_prog[any, me=$t, who=$n])",
                "after",
            ],
        ),
        (
            "any",
            "+ 1",
            &["3: this means nothing: + 1"],
            &[
                "before",
                "Illegal syntax: + 1 (in speech_prog[any, me=$t, who=$n])",
                "after",
            ],
        ),
        (
            "any",
            "else {\n }",
            &["3: this means nothing: else {", "4: this means nothing: }"],
            &[
                "before",
                "Illegal syntax: else { (in speech_prog[any, me=$t, who=$n])",
                "Illegal syntax: } (in speech_prog[any, me=$t, who=$n])",
                "after",
            ],
        ),
        (
            "any",
            "Give_prog(1)",
            &["3: this means nothing: Give_prog(1)"],
            &[
                "before",
                "Illegal syntax: Give_prog(1) (in speech_prog[any, me=$t, who=$n])",
                "after",
            ],
        ),
        (
            "any",
            "[ say in",
            &["3: a [ is missing"],
            &[
                "before",
                "'[' expected in GetBtwChars (function speech_prog), but instead got 'n'",
            ],
        ),
        (
            "any",
            "[\n  say in",
            &["3: an [ without its ]"],
            &["before", "Mis-matched"],
        ),
        (
            "any",
            "[\n  say $nosuch!\n ]",
            &["4: there is no variable nosuch"],
            &["before", "> say <var not found>!", "after"],
        ),
        (
            "any",
            "%x =",
            &["3: a value is missing"],
            &["before", "after"],
        ),
        (
            "any",
            "%= 3",
            &["3: a variable without a name"],
            &[
                "before",
                "No variable name was found in assignment (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "%Log = 3",
            &["3: Log is no variable"],
            &[
                "before",
                "Illegal attempt to assign a function (Log) a value (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "%x =+ 3",
            &["3: there is no operator \"=+\""],
            &[
                "before",
                "MathAssign called with =+, and x had NULL data",
                "after",
            ],
        ),
        (
            "any",
            "%x = 3 ? 4",
            &["3: this cannot be read: 3 ? 4"],
            &["before", "after"],
        ),
        (
            "any",
            "Log(nosuch)",
            &["3: nothing is called nosuch"],
            &[
                "before",
                "Invalid syntax in evaluate (speech_prog): \"nosuch (any, me=$t, who=$n)\"",
                "error caused by \"nosuch\"",
                "'Log' supplied w/ wrong type: -1 (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "Log(+)",
            &["3: a value is missing"],
            &[
                "before",
                "'Log' supplied w/ wrong type: -1 (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "Log((1 ? 2))",
            &["3: there is no operator \"?\""],
            &[
                "before",
                "Unknown operator in math (): ?",
                "'Log' supplied w/ wrong type: -1 (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "Log((1 +))",
            &["3: nothing comes after +"],
            &[
                "before",
                "Expecting rhs, but got none! (speech_prog)",
                "'Log' supplied w/ wrong type: -1 (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "Log(())",
            &["3: a value is missing"],
            &[
                "before",
                "'Log' supplied w/ wrong type: -1 (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "Log(\"in\"",
            &["3: an ( without its )"],
            &["before", "Mis-matched ()'s - function speech_prog", "after"],
        ),
        (
            "any",
            "Log \"in\"",
            &["3: a ( is missing"],
            &[
                "before",
                "No function args found! (speech_prog, Log)",
                "after",
            ],
        ),
        (
            "any",
            "Log()",
            &["3: Log takes another number of arguments"],
            &[
                "before",
                "'Log' function uses 1 argument (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "Log(\"in\", 2)",
            &["3: Log takes another number of arguments"],
            &[
                "before",
                "'Log' function uses 1 argument (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "own()",
            &["3: 0 arguments instead of 1"],
            &[
                "before",
                "Function own expected 1 args, and got only 0",
                "after",
            ],
        ),
        (
            "any",
            "own(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11)",
            &["3: more than 10 arguments"],
            &[
                "before",
                "Too many arguments for own (speech_prog)",
                "own",
                "after",
            ],
        ),
        (
            "any",
            "DoWith() {\n }",
            &["3: the arguments of DoWith are not 1"],
            &[
                "before",
                "'DoWith' function uses 1 argument (speech_prog)",
                "after",
            ],
        ),
        (
            "any",
            "DoWith(who)",
            &["3: a { is missing"],
            &[
                "before",
                "No bracketed code body found in DoWith! (speech_prog)",
            ],
        ),
        (
            "any",
            "While(1 {\n }",
            &["3: an ( without its )"],
            &["before", "Mis-matched ()'s - function speech_prog"],
        ),
        (
            "any",
            "MakeString(\"t\") {\n  in\n }",
            &["3: MakeString needs its text between [ and ]"],
            &[
                "before",
                "'MakeString' provided w/ illegal syntax:\n\rMakeString(\"varname\") {\n\r ",
                "bptr == ''",
                "after",
            ],
        ),
        (
            "any",
            "MakeString(\"t\") {\n [ in\n }",
            &["3: MakeString needs its text between [ and ]"],
            &[
                "before",
                "Mis-matched",
                "'MakeString' provided w/ illegal syntax:\n\rMakeString(\"varname\") {\n\r ",
                "bptr == '[ in\n '",
                "after",
            ],
        ),
        (
            "any",
            "if 1 {\n }",
            &["3: a ( is missing"],
            &[
                "before",
                "No ()'s found for if statement found! (speech_prog)",
            ],
        ),
        (
            "any",
            "if(1) Log(\"in\")",
            &["3: a { is missing"],
            &["before", "No if code body found! (speech_prog)"],
        ),
        (
            "any",
            "if(1) {\n } else Log(\"in\")",
            &["4: a { is missing"],
            &["before", "No else code body found! (speech_prog)"],
        ),
        // Brackets in a comment do not count. It begins in the middle of a text, too. Two such lines
        // have as many quotes as the braces around them need.
        (
            "any",
            "if(1) {\n  // a } here\n  Log(\"in\")\n }",
            &[],
            &["before", "in", "after"],
        ),
        (
            "any",
            "Log(\"a // b\")\n Log(\"c // d\")",
            &["3: an ( without its )", "4: an ( without its )"],
            &[
                "before",
                "Mis-matched ()'s - function speech_prog",
                "Mis-matched ()'s - function speech_prog",
                "after",
            ],
        ),
        ("2, hi", "break", &[], &["before"]),
        (
            "all, hi",
            "break",
            &["1: the trigger does not understand these arguments"],
            &["Mob 3009 - Wrong argument type in speech_prog: 1 (arg 2)"],
        ),
        (
            "any, m?e=$t",
            "break",
            &["1: this cannot be read: m?e=$t"],
            &["before"],
        ),
    ];
    let mut original = sanitized();
    for (head, line, here, there) in mistakes {
        let head = format!("{head}, me=$t, who=$n");
        let code = format!("\n Log(\"before\")\n {line}\n Log(\"after\")\n");
        let text = format!(">speech_prog({head}) {{{code}}}\n>own(x) {{\n Log(\"own\")\n}}\n");
        let did = said(&original.play(1, &guard(&text)));
        let function = |name: &str, parameters: &str, code: &str, line: usize| template::Function {
            name: Text::from(name.as_bytes().to_vec()),
            parameters: Text::from(parameters.as_bytes().to_vec()),
            code: Text::from(code.as_bytes().to_vec()),
            at: place(line),
            code_line: line,
        };
        let functions = vec![
            function("speech_prog", &head, &code, 1),
            function("own", "x", "\n Log(\"own\")\n", 9),
        ];
        let problems = read(template::Script {
            functions,
            ..template::Script::default()
        });
        let found: Vec<String> = problems.iter().map(ToString::to_string).collect();
        let here: Vec<String> = here.iter().map(|line| format!("a file:{line}")).collect();
        assert_eq!(found, here, "{head:?} {line:?}");
        assert_eq!(did, there, "{head:?} {line:?}");
    }
}

/// As deep as in the server, and the reader says it. Only for a function in the arguments of itself
/// it lets one more pass: for the server it is a level more when it runs.
#[test]
fn what_is_too_deep_is_said() {
    for (way, most, fits) in WAYS {
        let fits = fits + usize::from(way == "a function");
        for inner in middles(way) {
            for count in [1, 2, 10, fits - 1, fits, fits + 1, fits + 2, most] {
                let function = |name: &str, parameters: &str, code: String| template::Function {
                    name: Text::from(name.as_bytes().to_vec()),
                    parameters: Text::from(parameters.as_bytes().to_vec()),
                    code: Text::from(code.into_bytes()),
                    at: place(1),
                    code_line: 1,
                };
                let functions = vec![
                    function("speech_prog", "any, me=$t", nested(way, count, inner)),
                    function("same", "x", "\n return x\n".into()),
                ];
                let problems = read(template::Script {
                    functions,
                    ..template::Script::default()
                });
                let is_too_deep = problems.iter().any(|p| p.wrong == Wrong::TooManyLevels);
                assert_eq!(is_too_deep, count > fits, "{count} of {way}: {problems:?}");
            }
        }
    }
}

/// With little of a stack.
fn read(script: template::Script) -> Vec<Problem> {
    const STACK: usize = 1 << 20;
    let reads = thread::Builder::new().stack_size(STACK);
    let reads = reads.spawn(move || Script::read(&script).1).unwrap();
    reads.join().unwrap()
}

/// What the files are full of, and what is hard to read: also many times over.
const PIECES: [&str; 20] = [
    "(",
    ")",
    "{",
    "}",
    "[\n",
    "]\n",
    "\"",
    "//",
    "!",
    "-",
    "%",
    "$",
    ",",
    "\n",
    "\r",
    "1 + ",
    "if(1){\n",
    "else{\n",
    "While(1){\n",
    "%x = ",
];

/// Whatever is in a function, all of it is read, and what is wrong is said with a line that is
/// there.
#[test]
fn any_text_is_read() {
    /// The server reads no more of a function.
    const LONGEST: usize = 4_093;
    const OUTCOMES: [&str; 3] = ["nothing is wrong", "too deep", "unbalanced"];
    let texts = shipped();
    let monsters = texts.monsters.values().chain(texts.items.values());
    let all = monsters
        .chain(texts.rooms.values())
        .chain(texts.zones.values());
    let all: Vec<_> = all
        .flat_map(|script| (0..script.functions.len()).map(move |place| (script, place)))
        .collect();
    let inputs = move |g: &mut Source| {
        let (script, place) = *g.pick(&all);
        let mut script = script.clone();
        let function = &mut script.functions[place];
        let mut code = function.code.as_bytes().to_vec();
        if g.bool_with(0.3) {
            // Parts inside each other, about as deep as they can be.
            let (way, _, fits) = *g.pick(&WAYS);
            let deep = nested(way, g.int(fits - 10..=fits + 30), "");
            code.splice(0..0, format!("\n{deep}").into_bytes());
        }
        let mut code = damaged(g, &code, &PIECES, 90..=2_000);
        code.truncate(LONGEST);
        function.code = Text::from(code);
        script
    };
    reaches(&OUTCOMES, 1_000, inputs, |script| {
        // Of each file the lines from the first function on that is in it to the end of the last.
        let mut lines: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let mut are_in = |at: &Place, last: usize| {
            let of_file = lines.entry(at.file.clone()).or_insert((at.line, last));
            *of_file = (of_file.0.min(at.line), of_file.1.max(last));
        };
        for constant in &script.constants {
            are_in(&constant.at, constant.at.line);
        }
        for function in &script.functions {
            let ends = function.code.as_bytes().iter().filter(|b| **b == b'\n');
            are_in(&function.at, function.code_line + ends.count());
        }
        let problems = read(script);
        for problem in &problems {
            let (first, last) = lines[&problem.file];
            assert!(
                (first..=last).contains(&(problem.line as usize)),
                "{problem}"
            );
        }
        cover(problems.is_empty(), "nothing is wrong");
        let is = |is: fn(&Wrong) -> bool| problems.iter().any(|problem| is(&problem.wrong));
        cover(is(|wrong| *wrong == Wrong::TooManyLevels), "too deep");
        cover(
            is(|wrong| matches!(wrong, Wrong::Unbalanced(..))),
            "unbalanced",
        );
    });
}
