//! How the older language is read, by `game::program::old`. The server reads a program only while it
//! runs, so what it says of the same texts then is compared.

use std::collections::BTreeSet;
use std::thread;

use ephyra::Source;
use game::program::old::Wrong;
use game::program::{Problems, Programs};
use game::world::number::MonsterNumber;
use game::world::template::{self, OldProgram};
use game::world::text::Text;

use super::{GUARD, ROOM, anna, check, damaged, old_guard, said, sanitized, shipped};
use crate::{cover, reaches};
use conformance::programs::play::{Fire, Request};

/// Reads them as those of one monster, with little of a stack.
fn read(programs: Vec<OldProgram>) -> Problems {
    const STACK: usize = 1 << 20;
    let mut texts = template::Programs::default();
    texts.old.insert(MonsterNumber(1), programs);
    let reads = thread::Builder::new().stack_size(STACK);
    let reads = reads.spawn(move || Programs::read(&texts).1).unwrap();
    reads.join().unwrap()
}

/// What the server does with each of these programs of a guard, one after the other: what it says
/// in its log and which commands it gives.
fn run(programs: &[OldProgram]) -> Vec<Vec<String>> {
    let word = |place: usize| format!("word{place}x");
    let numbered = || programs.iter().enumerate();
    let mut history: Vec<Request> = numbered()
        .map(|(place, program)| {
            let code = String::from_utf8_lossy(program.commands.as_bytes()).into_owned();
            Request::Old(GUARD, "speech_prog", word(place), code)
        })
        .collect();
    history.extend([Request::Mob(GUARD, ROOM), anna()]);
    history
        .extend(numbered().map(|(place, _)| Request::Fire(Fire::Said("speech", 2, word(place)))));
    let lines = sanitized().play(1, &history);
    assert_eq!(lines.last().unwrap(), "over", "{programs:?}");
    let ends = |line: &String| line.starts_with('<');
    let of_each: Vec<_> = lines.split_inclusive(ends).map(said).collect();
    assert_eq!(of_each.len(), programs.len() + 1, "{lines:?}");
    of_each[..programs.len()].to_vec()
}

/// A word for each thing that can be wrong. Whoever adds one has to say here what the server says
/// of it, or that it says nothing.
fn kind(wrong: &Wrong) -> (&'static str, &'static [&'static str]) {
    match wrong {
        Wrong::NoCheck => ("no check", &["null ifchck"]),
        Wrong::NoParentheses => ("no parentheses", &["ifchck syntax error"]),
        Wrong::NoValue => ("no value", &["ifchck operator without value"]),
        Wrong::LongCheck => ("long check", &["ifchck too long"]),
        Wrong::LongCommand => ("long command", &[]),
        Wrong::Letter(_) => ("letter", &["bad argument to"]),
        Wrong::FollowingLetter => ("letter", &["Illegal letter in"]),
        Wrong::NoOperator(_) => ("no operator", &["Improper MOBprog operator"]),
        Wrong::NoCommand => ("no command", &["no commands after IF/OR"]),
        Wrong::NoEnd => ("no end", &["missing endif"]),
        Wrong::NoElse => (
            "no else",
            &["missing else or endif", "missing an else or endif"],
        ),
        Wrong::SecondElse => ("second else", &["found else in an else section"]),
        Wrong::Variable(_) => ("variable", &["bad $var"]),
        Wrong::TooManyLevels => ("too many levels", &["deep inside each other"]),
        Wrong::UnknownCheck(_) => ("unknown check", &[]),
        Wrong::Stray(_) => ("stray", &[]),
        Wrong::NoSpell(_) => ("no spell", &[]),
    }
}

/// All that is wrong in the shipped files. Nobody has mended it: the monster gives the `endif` as a
/// command, and nothing comes of the others.
const WRONG: [&str; 6] = [
    "mobprogs/prophecy/healer.prg:22: there is no spell water breath",
    "mobprogs/straton.prg:22: endif without an if",
    "mobprogs/alkian_master.prg:12: there is no spell dispel_magic",
    "mobprogs/scottish_duncan.prg:6: there is no spell vamp touch",
    "mobprogs/scottish_duncan.prg:7: there is no spell vamp touch",
    "mobprogs/scottish_duncan.prg:8: there is no spell vamp touch",
];

fn program(code: &str) -> OldProgram {
    let mut program = shipped().old.values().flatten().next().unwrap().clone();
    program.at.file = "a file".into();
    program.at.line = 10;
    program.commands = Text::from(code.as_bytes().to_vec());
    program
}

#[test]
fn what_is_wrong_in_the_shipped_ones_is_known() {
    let (programs, problems) = Programs::read(shipped());
    assert_eq!(programs.old().iter().count(), 630);
    let found: Vec<String> = problems.old.iter().map(ToString::to_string).collect();
    assert_eq!(found, WRONG);
}

/// Each thing that can be wrong, with the line on which it is said here, and what the server does
/// with the same text, which it only reads when Anna speaks: commands begin with `> `, and what is
/// in the log does not. The program is on line 10 of its file.
#[test]
fn each_mistake_is_found_where_it_is() {
    let mistakes: [(&str, &str, &[&str]); 16] = [
        (
            "say a\nif\nsay in\nendif\nsay b\n",
            "12: an if without a check",
            &["> say a", "MPERR: Mob: 3009 null ifchck"],
        ),
        (
            "if ispc $n\nsay in\nendif\nsay b\n",
            "11: a check needs ( and )",
            &["MPERR: Mob: 3009 ifchck syntax error"],
        ),
        (
            "if level($n) >\nsay in\nendif\nsay b\n",
            "11: an operator without a value",
            &["MPERR: Mob: 3009 ifchck operator without value"],
        ),
        (
            "if ispc($z)\nsay in\nendif\nsay b\n",
            "11: this cannot be asked about $z",
            &["MPERR: Mob: 3009 bad argument to 'ispc'"],
        ),
        (
            "if level($n) = 3\nsay in\nendif\nsay b\n",
            "11: there is no operator \"=\" here",
            &[
                "MPERR: Improper MOBprog operator (in mprog_veval)",
                "lhs= 10, opr = =, rhs= 3",
                "> say b",
            ],
        ),
        (
            "if ispc($n)\n\nsay in\nendif\nsay b\n",
            "12: no commands after an if",
            &["MPERR: Mob: 3009 no commands after IF/OR"],
        ),
        (
            "if ispc($n)\nsay in\n",
            "12: an else or endif is missing",
            &["> say in", "MPERR: Mob: 3009 missing else or endif"],
        ),
        (
            "if isnpc($n)\nsay in\n",
            "12: an else or endif is missing",
            &["MPERR: Mob: 3009 missing an else or endif"],
        ),
        (
            "if ispc($n)\nsay in\nelse\nsay b\n",
            "14: an endif is missing",
            &["> say in", "MPERR: Mob: 3009 missing endif after else"],
        ),
        (
            "if isnpc($n)\nsay in\nelse\nsay b\n",
            "14: an endif is missing",
            &["> say b", "MPERR: Mob:3009 missing endif in else section"],
        ),
        (
            "if isnpc($n)\nsay in\nelse\nsay b\nelse\nsay c\nendif\n",
            "15: a second else",
            &["> say b", "MPERR: Mob: 3009 found else in an else section"],
        ),
        (
            "say a $x\nsay b\n",
            "11: nothing is called $x",
            &["MPERR: Mob: 3009 bad $var", "> say a ", "> say b"],
        ),
        (
            "say a\nsay b $\n",
            "12: a $ without a letter",
            &["> say a", "MPERR: Mob: 3009 bad $var", "> say b "],
        ),
        (
            "if nosuch($n)\nsay in\nendif\n",
            "11: there is no check nosuch",
            &["> say in"],
        ),
        (
            "say a\nendif\nsay b\n",
            "12: endif without an if",
            &["> say a", "> endif", "> say b"],
        ),
        (
            "say a\ncast 'vamp touch' $n\n",
            "12: there is no spell vamp touch",
            &["> say a", "> cast 'vamp touch' anna"],
        ),
    ];
    let programs = mistakes.map(|(code, _, _)| program(code));
    let did = run(&programs);
    for (((code, here, there), program), did) in mistakes.iter().zip(programs).zip(did) {
        let found = read(vec![program]).old;
        let found: Vec<String> = found.iter().map(ToString::to_string).collect();
        assert_eq!(found, [format!("a file:{here}")], "{code:?}");
        assert_eq!(did, *there, "{code:?}");
    }
}

/// The server has the same limit, and it only counts ifs that are inside each other, and a command
/// in them.
#[test]
fn what_is_too_deep_is_said() {
    let ifs = |open: &str, count: usize, inner: &str| {
        open.repeat(count) + inner + &"endif\n".repeat(count)
    };
    let one_after_the_other = "if isnpc($i)\nendif\n".repeat(150);
    let mut cases: Vec<(String, bool)> = vec![(one_after_the_other, false)];
    for open in ["if isnpc($i)\n", "if ispc($i)\nelse\n"] {
        for (inner, fits) in [("break\n", 100), ("say in\n", 99)] {
            let nested = [1, 98, 99, 100, 101, 102, 150];
            cases.extend(nested.map(|count| (ifs(open, count, inner), count > fits)));
        }
    }
    for (code, is_too_deep) in cases {
        let program = program(&code);
        let says = &run(std::slice::from_ref(&program))[0];
        let is_said = says
            .iter()
            .any(|line| line.contains("100 deep inside each other"));
        assert_eq!(is_said, is_too_deep, "{code}: {says:?}");
        let problems = read(vec![program]).old;
        let is_said = problems
            .iter()
            .any(|problem| problem.wrong == Wrong::TooManyLevels);
        assert_eq!(is_said, is_too_deep, "{code}: {problems:?}");
    }
}

/// Patch 0342. A line can be longer than the server has room for a word of it, and what was too much
/// went over whatever lay behind. Here is such a word, or such a check, in each place where the server
/// takes a line apart.
#[test]
fn what_is_too_long_is_said() {
    // This one came up in a generated program. It is a command that nobody knows, and is cut.
    let word = "=".repeat(1_028) + "say";
    let cut = "=".repeat(1_023);
    // The program, the line that is too long, and what the monster does.
    let commands: [(&str, u32, &[&str]); 11] = [
        ("WORD\nsay b\n", 11, &["CUT", "say b"]),
        ("if isnpc($i)\nWORD\nendif\n", 12, &["CUT"]),
        ("if isnpc($i)\nsay a\nWORD\nendif\n", 13, &["say a", "CUT"]),
        (
            "if isnpc($i)\nif isnpc($i)\nendif\nWORD\nendif\n",
            14,
            &["CUT"],
        ),
        ("if isnpc($i)\nsay a\nelse\nWORD\nendif\n", 14, &["say a"]),
        ("if ispc($i)\nWORD\nendif\nsay b\n", 12, &["say b"]),
        (
            "if ispc($i)\nif isnpc($i)\nWORD\nendif\nendif\nsay b\n",
            13,
            &["say b"],
        ),
        (
            "if ispc($i)\nif isnpc($i)\nsay a\nWORD\nendif\nendif\nsay b\n",
            14,
            &["say b"],
        ),
        ("if ispc($i)\nsay a\nelse\nWORD\nendif\n", 14, &["CUT"]),
        (
            "if ispc($i)\nsay a\nelse\nsay b\nWORD\nendif\n",
            15,
            &["say b", "CUT"],
        ),
        (
            "if ispc($i)\nsay a\nelse\nif isnpc($i)\nendif\nWORD\nendif\n",
            16,
            &["CUT"],
        ),
    ];
    let commands = commands.map(|(code, line, does)| {
        let problem = format!("{line}: a command of more than 1023 letters");
        let does = does
            .iter()
            .map(|it| format!("> {}", it.replace("CUT", &cut)));
        (code.replace("WORD", &word), Some(problem), does.collect())
    });
    // Each part of a check, and a check behind another one. Such a check ends the program.
    let checks = [
        ("if X($i)\nsay a\nendif\nsay b\n", 12),
        ("if ispc(X)\nsay a\nendif\nsay b\n", 12),
        ("if level($i) X 1\nsay a\nendif\nsay b\n", 12),
        ("if name($i) == X\nsay a\nendif\nsay b\n", 12),
        ("if ispc($i)\nor name($i) == X\nsay a\nendif\nsay b\n", 13),
    ];
    let checks = checks.map(|(code, line)| {
        let part = if code.contains("X 1") { "=" } else { "x" };
        let problem = format!("{line}: a check of more than 1023 letters");
        let does = vec![
            "> say first".into(),
            "MPERR: Mob: 3009 ifchck too long".into(),
        ];
        let code = format!("say first\n{}", code.replace('X', &part.repeat(1_031)));
        (code, Some(problem), does)
    });
    // The longest that there may be, and one letter more. The spaces before a check do not count.
    let at_the_bound = [1_023, 1_024].map(|letters| {
        let is_too_long = letters > 1_023;
        let command = format!("say {}", "x".repeat(letters - 4));
        let does = vec![format!("> {}", &command[..1_023])];
        let problem = is_too_long.then(|| "11: a command of more than 1023 letters".into());
        let value = "x".repeat(letters - "name($i) == ".len());
        let inside =
            format!("say first\nif isnpc($i)\nif   name($i) == {value}\nendif\nsay b\nendif\n");
        let said = match is_too_long {
            true => "MPERR: Mob: 3009 ifchck too long",
            false => "> say b",
        };
        let wrong = is_too_long.then(|| "13: a check of more than 1023 letters".into());
        [
            (command + "\n", problem, does),
            (inside, wrong, vec!["> say first".into(), said.into()]),
        ]
    });
    let all: Vec<(String, Option<String>, Vec<String>)> = (commands
        .into_iter()
        .chain(checks)
        .chain(at_the_bound.into_iter().flatten()))
    .collect();
    for (code, problem, _) in &all {
        let found = read(vec![program(code)]).old;
        let found: Vec<String> = found.iter().map(ToString::to_string).collect();
        let expected = problem.iter().map(|it| format!("a file:{it}"));
        assert_eq!(found, expected.collect::<Vec<_>>(), "{code}");
    }
    let does: Vec<Vec<&str>> = (all.iter())
        .map(|(_, _, does)| does.iter().map(String::as_str).collect())
        .collect();
    let histories: Vec<_> = (all.iter().zip(&does))
        .map(|((code, _, _), does)| (code.as_str(), old_guard(code), &does[..]))
        .collect();
    check(&histories);
}

/// The server reads no program that is longer.
const LONGEST: usize = 4_095;

/// What can be in a program, and what is hard to read: also many times over.
const PIECES: [&str; 25] = [
    "if isnpc($i)\n",
    "if rand(50)\n",
    "if ispc($n)\n",
    "or rand(5)\n",
    "or\n",
    "if\n",
    "else\n",
    "endif\n",
    "break\n",
    "say hello $n\n",
    "$",
    "$x",
    "(",
    ")",
    "==",
    "\n",
    "\r",
    " ",
    "if sex($n) == 1\n",
    "if level($q) > 3\n",
    "if name($n) =\n",
    "if nosuch($n)\n",
    "if goldamt($n) = 5\n",
    "or mpstate($i) => 1\n",
    "cast 'fire bell' $n\n",
];

/// Whatever is in a file, all of it is read, and what is wrong is said with a line that is there.
/// The server complains of nothing when it runs the same text but of what was said here, and says
/// nothing of a text that is right.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "linux only")]
fn the_server_complains_of_nothing_else() {
    const AT_ONCE: usize = 10;
    let outcomes = [
        "right",
        "no check",
        "no parentheses",
        "no value",
        "letter",
        "no operator",
        "no command",
        "no end",
        "no else",
        "second else",
        "variable",
        "unknown check",
        "no spell",
        "stray",
        "too many levels",
        "the server complains",
    ];
    let all: Vec<&OldProgram> = shipped().old.values().flatten().collect();
    let check = |programs: &[OldProgram]| {
        for (program, says) in programs.iter().zip(run(programs)) {
            let problems = read(vec![program.clone()]).old;
            let lines = program
                .commands
                .as_bytes()
                .split(|byte| *byte == b'\n')
                .count();
            let lines = program.at.line..=program.at.line + lines;
            for problem in &problems {
                assert!(
                    lines.contains(&(problem.line as usize)),
                    "{problem}, not in {lines:?}"
                );
                // One that is too long hardly ever comes up: `what_is_too_long_is_said` has those.
                let outcome = kind(&problem.wrong).0;
                cover(outcomes.contains(&outcome), outcome);
            }
            cover(problems.is_empty(), "right");
            let expected: BTreeSet<&str> = problems
                .iter()
                .flat_map(|problem| kind(&problem.wrong).1)
                .copied()
                .collect();
            let complaints = says.iter().filter(|line| !line.starts_with("> "));
            for line in complaints.filter(|line| !line.starts_with("lhs= ")) {
                cover(true, "the server complains");
                let is_said = expected.iter().any(|words| line.contains(words));
                assert!(is_said, "{line}, and here {problems:?} in {program:?}");
            }
        }
    };
    for programs in all.chunks(AT_ONCE) {
        let programs: Vec<OldProgram> = programs.iter().copied().cloned().collect();
        check(&programs);
    }
    let inputs = move |g: &mut Source| {
        let one = |g: &mut Source| {
            let mut program = (*g.pick(&all)).clone();
            let mut code = damaged(g, program.commands.as_bytes(), &PIECES, 90..=400);
            code.truncate(LONGEST);
            program.commands = Text::from(code);
            program
        };
        (0..AT_ONCE).map(|_| one(g)).collect::<Vec<_>>()
    };
    reaches(&outcomes, 250, inputs, |programs| check(&programs));
}
