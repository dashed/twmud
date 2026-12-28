//! The older language, for monsters only: `mobprog.c`. A program is a list of commands with
//! `if`, `or`, `else`, `endif` and `break` between them, and `$n` and the like in them.
//!
//! The C++ server reads the text line by line while it runs. Here a program is read once, into a
//! tree. What is wrong with a line is reported with its file and number, and where the server
//! stops for it, the tree has a [`Step::Stuck`].

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use super::MOST_LEVELS;
use super::text::small_number;
use super::value::LONGEST_TEXT;
use super::world::{CharacterNumber, ItemNumber, Pronoun};
use crate::commands::{first_that_counts, without_blanks};
use crate::spells::casting;
use crate::world::number::MonsterNumber;
use crate::world::template::{self, Trigger, without_space};

mod run;
mod trigger;

pub use run::Target;
pub use trigger::{Act, OldPrograms};

/// The programs of all monsters in the older language, in the order in which the server looks at
/// them: the last in the file is the first.
pub(super) type OldTrees = BTreeMap<MonsterNumber, Arc<[OldProgram]>>;

/// Commands that a monster gives when something happens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OldProgram {
    pub trigger: Trigger,
    /// What must be said, done or given, or how probable it is.
    pub argument: Vec<u8>,
    pub file: String,
    /// The line with the trigger.
    pub line: u32,
    steps: Vec<Line>,
}

/// Something that is wrong in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub file: String,
    pub line: u32,
    pub wrong: Wrong,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.wrong)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    number: u32,
    does: Step,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Command(Vec<Piece>),
    If {
        /// The `if` and each `or` behind it. All are asked, also when one is true already.
        checks: Vec<Check>,
        then: Vec<Line>,
        otherwise: Vec<Line>,
    },
    /// The whole program ends: `break`, or an `if` with nothing behind its `endif`.
    End,
    /// The same, and it is logged.
    Stuck(Wrong),
}

/// A part of a command.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Text(Vec<u8>),
    /// `$n`: the name of a player, and the first word of a monster's names.
    Name(Subject),
    /// `$N`: a player with their title, and a monster as others read it.
    Full(Subject),
    Pronoun(Subject, Pronoun),
    /// `$o`: all names of an item.
    ItemNames(Object),
    /// `$O`
    ItemShort(Object),
    /// `$a`: `a` or `an`.
    Article(Object),
    /// `$~`
    Nothing,
    /// It is logged, and nothing is written.
    Unknown(Option<u8>),
}

/// Who is meant by a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subject {
    /// `i`: whose program it is.
    Monster,
    /// `n`: who did what started the program.
    Actor,
    /// `t`: to whom they did it.
    Target,
    /// `r`: a player in the room, chosen when the program begins.
    Random,
}

/// What is meant by a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Object {
    /// `o`
    Item,
    /// `p`: to what they did it.
    Target,
}

/// One `if` or `or`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Check {
    /// `rand(30)`
    Chance(i32),
    /// `isinroom(guard)`: whether somebody with this name is where the actor is.
    InRoom(Vec<u8>),
    Peaceful,
    Is(Subject, Trait),
    /// `isfollowing($n,$i) == 1`
    Follows(Subject, Subject, Comparison),
    /// The same with a letter that means nobody. That is only seen if the first is there.
    FollowsWrong(Subject, Wrong),
    /// `hasobj($n,sword) == 1`
    Has(Subject, Vec<u8>, Comparison),
    /// `hasobj($m,sword) == 1`: whether it lies in the room.
    LiesHere(Vec<u8>, Comparison),
    Number(Subject, Quantity, Comparison),
    OfItem(Object, ItemNumber, Comparison),
    /// `mvar($n,name) == value`, or without anything behind it whether there is such a variable.
    Variable(Subject, Vec<u8>, Comparison),
    /// `number($n) == 3009`: which monster or item it is. A player has no number, and then the
    /// next one of these is asked: monster, actor, target, random and item.
    Kind(Option<Subject>, Object, Comparison),
    Name(Subject, Comparison),
    ItemName(Object, Comparison),
    /// There is no such check. The server takes it for true.
    Unknown,
    /// Not true, and nobody hears of it.
    No,
    /// Not true, and logged.
    LoggedNo(Wrong),
    /// Logged, and the program ends.
    Wrong(Wrong),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trait {
    Player,
    Monster,
    Evil,
    Good,
    Neutral,
    Fighting,
    Immortal,
    Charmed,
    /// Follows somebody who is in the same room.
    WithLeader,
    /// `isaffected($n,64)`. The server reads the number from the `$n`, which has none, so nobody
    /// ever is. Only a digit in the place of the `$` is one: `isaffected(4n)`.
    Affected(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quantity {
    /// Hit points, in percent of the most that they can have.
    Health,
    Room,
    Of(CharacterNumber),
}

/// What is behind the parenthesis of a check.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Comparison {
    operator: Vec<u8>,
    value: Vec<u8>,
}

/// What is wrong with a program in the older language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// An `if` without anything behind it.
    NoCheck,
    /// A check without its parentheses.
    NoParentheses,
    /// An operator at the end of the line.
    NoValue,
    /// A check that is longer than a [text](LONGEST_TEXT). The server does not take it apart.
    LongCheck,
    /// A command that is longer. It is cut, unless less comes of it: `$~` is nothing.
    LongCommand,
    /// No such letter can be asked this.
    Letter(Vec<u8>),
    /// The one check that reports this to every god who reads errors.
    FollowingLetter,
    NoOperator(Vec<u8>),
    /// The lines behind an `if` end without a command.
    NoCommand,
    /// An empty line, or the end of the program, where an `if` still goes on.
    NoEnd,
    NoElse,
    SecondElse,
    /// `$` with a letter that means nothing, or none.
    Variable(Option<u8>),
    /// There is no such check. The server takes it for true. It is only found when the program is
    /// read, as is the next one.
    UnknownCheck(Vec<u8>),
    /// `or`, `else` or `endif` where there is no `if` for it. The monster gives it as a command.
    Stray(Vec<u8>),
    /// [`MOST_LEVELS`] ifs are inside each other. A command in the last of them is one level more.
    TooManyLevels,
    /// `cast` with a word that is no spell. The server says that only to the monster.
    NoSpell(Vec<u8>),
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = String::from_utf8_lossy;
        match self {
            Wrong::NoCheck => write!(f, "an if without a check"),
            Wrong::NoParentheses => write!(f, "a check needs ( and )"),
            Wrong::NoValue => write!(f, "an operator without a value"),
            Wrong::LongCheck => write!(f, "a check of more than {LONGEST_TEXT} letters"),
            Wrong::LongCommand => write!(f, "a command of more than {LONGEST_TEXT} letters"),
            Wrong::Letter(argument) => {
                write!(f, "this cannot be asked about {}", text(argument))
            }
            Wrong::FollowingLetter => write!(f, "Illegal letter in isfollowing"),
            Wrong::NoOperator(name) => write!(f, "there is no operator \"{}\" here", text(name)),
            Wrong::NoCommand => write!(f, "no commands after an if"),
            Wrong::NoEnd => write!(f, "an endif is missing"),
            Wrong::NoElse => write!(f, "an else or endif is missing"),
            Wrong::SecondElse => write!(f, "a second else"),
            Wrong::Variable(Some(letter)) => {
                write!(f, "nothing is called ${}", char::from(*letter))
            }
            Wrong::Variable(None) => write!(f, "a $ without a letter"),
            Wrong::UnknownCheck(name) => write!(f, "there is no check {}", text(name)),
            Wrong::Stray(word) => write!(f, "{} without an if", text(word)),
            Wrong::TooManyLevels => write!(f, "too many ifs are inside each other"),
            Wrong::NoSpell(name) => write!(f, "there is no spell {}", text(name)),
        }
    }
}

pub(super) fn read_all(
    programs: &BTreeMap<MonsterNumber, Vec<template::OldProgram>>,
    problems: &mut Vec<Problem>,
) -> OldTrees {
    let mut read = |program| {
        let (program, wrong) = OldProgram::read(program);
        problems.extend(wrong);
        program
    };
    let programs = programs.iter();
    let programs = programs.map(|(monster, programs)| {
        let programs = programs.iter().map(&mut read).collect();
        (*monster, programs)
    });
    programs.collect()
}

impl OldProgram {
    pub(super) fn read(program: &template::OldProgram) -> (OldProgram, Vec<Problem>) {
        let mut reader = Reader {
            lines: lines(program.commands.as_bytes()),
            at: 0,
            first: program.at.line as u32 + 1,
            file: &program.at.file,
            level: 0,
            problems: Vec::new(),
        };
        let steps = reader.program();
        let mut problems = reader.problems;
        problems.sort_by_key(|problem| problem.line);
        // A line can belong to both ways through an if.
        problems.dedup();
        let program = OldProgram {
            trigger: program.trigger,
            argument: program.argument.as_bytes().to_vec(),
            file: program.at.file.clone(),
            line: program.at.line as u32,
            steps,
        };
        (program, problems)
    }
}

/// A line, and how many lines of the file come before it: `mprog_next_command`. It ends with
/// `\n`, `\r` or both.
fn lines(mut text: &[u8]) -> Vec<(&[u8], u32)> {
    let mut lines = Vec::new();
    let mut before = 0;
    while !text.is_empty() {
        let end = text.iter().position(|byte| matches!(byte, b'\n' | b'\r'));
        let (line, rest) = text.split_at(end.unwrap_or(text.len()));
        lines.push((line, before));
        let ends = match rest {
            [b'\n', b'\r', ..] | [b'\r', b'\n', ..] => 2,
            _ => 1.min(rest.len()),
        };
        before += rest[..ends].iter().filter(|byte| **byte == b'\n').count() as u32;
        text = &rest[ends..];
    }
    lines
}

/// What the first word of a line makes of it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Word {
    If,
    Or,
    Else,
    Endif,
    Break,
    Other,
}

/// The first word, and what is behind it.
fn word(line: &[u8]) -> (Word, &[u8]) {
    let (word, rest) = first_that_counts(line);
    let word = match &word[..] {
        b"if" => Word::If,
        b"or" => Word::Or,
        b"else" => Word::Else,
        b"endif" => Word::Endif,
        b"break" => Word::Break,
        _ => Word::Other,
    };
    (word, rest)
}

struct Reader<'a> {
    lines: Vec<(&'a [u8], u32)>,
    /// The next line.
    at: usize,
    /// The number of the first line in the file.
    first: u32,
    file: &'a str,
    /// How many ifs are open, one inside the other.
    level: u32,
    problems: Vec<Problem>,
}

impl<'a> Reader<'a> {
    /// The number of the line that was read last.
    fn number(&self) -> u32 {
        let last = self.at.min(self.lines.len());
        let last = self.lines.get(last.saturating_sub(1));
        self.first + last.map_or(0, |(_, before)| *before)
    }

    fn report(&mut self, wrong: Wrong) -> Wrong {
        self.problems.push(Problem {
            file: self.file.into(),
            line: self.number(),
            wrong: wrong.clone(),
        });
        wrong
    }

    /// The next line. Behind the last there are only empty ones.
    fn next(&mut self) -> &'a [u8] {
        let line = self.lines.get(self.at).map_or(&b""[..], |(line, _)| line);
        self.at += 1;
        line
    }

    /// The next line without the spaces before it, or nothing if it is empty.
    fn next_full(&mut self) -> Option<&'a [u8]> {
        let line = self.next();
        let start = line.iter().position(|byte| *byte != b' ')?;
        Some(&line[start..])
    }

    fn is_over(&self) -> bool {
        self.at >= self.lines.len()
    }

    fn push(&self, steps: &mut Vec<Line>, does: Step) {
        steps.push(Line {
            number: self.number(),
            does,
        });
    }

    fn stuck(&mut self, steps: &mut Vec<Line>, wrong: Wrong) {
        let wrong = self.report(wrong);
        self.push(steps, Step::Stuck(wrong));
    }

    /// `mprog_driver`: up to the first line that is quite empty.
    fn program(&mut self) -> Vec<Line> {
        let mut steps = Vec::new();
        loop {
            let line = self.next();
            if line.is_empty() {
                return steps;
            }
            match word(line) {
                (Word::If, check) => {
                    let line = self.number();
                    let does = self.conditional(without_space(check));
                    steps.push(Line { number: line, does });
                }
                (word, _) => self.command(&mut steps, line, word),
            }
        }
    }

    /// Goes behind the `endif` for an `if` that was read: `mprog_eat_if`.
    fn skip(&mut self) {
        let mut open = 1;
        while open > 0 && !self.is_over() {
            match word(self.next()).0 {
                Word::If => open += 1,
                Word::Endif => open -= 1,
                _ => {}
            }
        }
    }

    /// An `if` that is not too far inside others. The server never comes to one that is.
    fn conditional(&mut self, check: &[u8]) -> Step {
        if self.level == MOST_LEVELS {
            let wrong = self.report(Wrong::TooManyLevels);
            self.skip();
            return Step::Stuck(wrong);
        }
        self.level += 1;
        let step = self.conditional_inside(check);
        self.level -= 1;
        step
    }

    /// `mprog_process_if`, from behind the first check on to behind the `endif`.
    fn conditional_inside(&mut self, check: &[u8]) -> Step {
        let start = self.at;
        let mut checks = vec![self.check(check)];
        let first = loop {
            let Some(line) = self.next_full() else {
                let mut stuck = Vec::new();
                self.stuck(&mut stuck, Wrong::NoCommand);
                self.at = self.lines.len();
                return Step::If {
                    checks,
                    then: stuck.clone(),
                    otherwise: stuck,
                };
            };
            match word(line) {
                (Word::Or, check) => checks.push(self.check(check)),
                _ => break line,
            }
        };
        let body = self.at;
        let then = self.branch(first, false);
        self.at = body;
        let otherwise = self.otherwise(first);
        // Every way through it that comes to its end comes to the same one.
        self.at = start;
        self.skip();
        Step::If {
            checks,
            then,
            otherwise,
        }
    }

    /// The lines from `line` on that are carried out, up to the `endif`, or to an `else` if this
    /// is not behind one already.
    fn branch(&mut self, mut line: &'a [u8], behind_else: bool) -> Vec<Line> {
        let mut steps = Vec::new();
        loop {
            match word(line) {
                (Word::If, check) => {
                    let number = self.number();
                    let does = self.conditional(check);
                    steps.push(Line { number, does });
                    if self.is_over() {
                        self.push(&mut steps, Step::End);
                        return steps;
                    }
                    // This one may be empty, and is then an empty command.
                    line = self.next();
                    continue;
                }
                (Word::Break, _) => {
                    self.push(&mut steps, Step::End);
                    return steps;
                }
                (Word::Endif, _) => return steps,
                (Word::Else, _) if behind_else => {
                    self.stuck(&mut steps, Wrong::SecondElse);
                    return steps;
                }
                (Word::Else, _) => {
                    if !self.skip_else() {
                        self.stuck(&mut steps, Wrong::NoEnd);
                    }
                    return steps;
                }
                (word, _) => self.command(&mut steps, line, word),
            }
            let Some(next) = self.next_full() else {
                let wrong = if behind_else {
                    Wrong::NoEnd
                } else {
                    Wrong::NoElse
                };
                self.stuck(&mut steps, wrong);
                return steps;
            };
            line = next;
        }
    }

    /// Goes from an `else` to its `endif`. Whether there is one before an empty line.
    fn skip_else(&mut self) -> bool {
        while let Some(line) = self.next_full() {
            match word(line).0 {
                Word::Endif => return true,
                Word::If => self.skip(),
                _ => {}
            }
        }
        false
    }

    /// What is carried out if no check is true: the lines behind the `else`.
    fn otherwise(&mut self, mut line: &'a [u8]) -> Vec<Line> {
        let mut steps = Vec::new();
        loop {
            match word(line).0 {
                Word::Endif => return steps,
                Word::Else => break,
                Word::If => self.skip(),
                _ => {}
            }
            let Some(next) = self.next_full() else {
                self.stuck(&mut steps, Wrong::NoElse);
                return steps;
            };
            line = next;
        }
        let Some(line) = self.next_full() else {
            self.stuck(&mut steps, Wrong::NoEnd);
            return steps;
        };
        self.branch(line, true)
    }

    fn command(&mut self, steps: &mut Vec<Line>, line: &[u8], first: Word) {
        if self.level == MOST_LEVELS {
            self.report(Wrong::TooManyLevels);
        }
        if matches!(first, Word::Or | Word::Else | Word::Endif) {
            self.report(Wrong::Stray(first_that_counts(line).0));
        }
        if line.len() > LONGEST_TEXT {
            self.report(Wrong::LongCommand);
        }
        if let Some(name) = no_spell(line) {
            self.report(Wrong::NoSpell(name));
        }
        let pieces = pieces(line);
        for piece in &pieces {
            if let Piece::Unknown(letter) = piece {
                self.report(Wrong::Variable(*letter));
            }
        }
        self.push(steps, Step::Command(pieces));
    }

    /// `mprog_do_ifchck`
    fn check(&mut self, text: &[u8]) -> Check {
        let check = check(text);
        let wrong = match &check {
            Ok((_, wrong)) => wrong.clone(),
            Err(wrong) => Some(wrong.clone()),
        };
        if let Some(wrong) = wrong {
            self.report(wrong);
        }
        match check {
            Ok((check, _)) => check,
            Err(wrong) => Check::Wrong(wrong),
        }
    }
}

/// The word in a line that casts, if no spell is called that. One with a `$` in it is only known
/// when the program runs.
fn no_spell(line: &[u8]) -> Option<Vec<u8>> {
    let (command, rest) = first_that_counts(line);
    if command != b"cast" {
        return None;
    }
    let (name, _) = casting::quoted(without_blanks(rest))?;
    let is_known = name.contains(&b'$') || casting::spell_named(&name).is_some();
    (!is_known).then_some(name)
}

fn pieces(line: &[u8]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        let dollar = rest.iter().position(|byte| *byte == b'$');
        let (text, variable) = rest.split_at(dollar.unwrap_or(rest.len()));
        if !text.is_empty() {
            pieces.push(Piece::Text(text.to_vec()));
        }
        let [b'$', behind @ ..] = variable else {
            break;
        };
        pieces.push(piece(behind.first().copied()));
        rest = behind.get(1..).unwrap_or_default();
    }
    pieces
}

/// `mprog_translate`
fn piece(letter: Option<u8>) -> Piece {
    use {Object as O, Pronoun as P, Subject as S};
    match letter {
        Some(b'i') => Piece::Name(S::Monster),
        Some(b'n') => Piece::Name(S::Actor),
        Some(b't') => Piece::Name(S::Target),
        Some(b'r') => Piece::Name(S::Random),
        Some(b'I') => Piece::Full(S::Monster),
        Some(b'N') => Piece::Full(S::Actor),
        Some(b'T') => Piece::Full(S::Target),
        Some(b'R') => Piece::Full(S::Random),
        Some(b'j') => Piece::Pronoun(S::Monster, P::He),
        Some(b'k') => Piece::Pronoun(S::Monster, P::Him),
        Some(b'l') => Piece::Pronoun(S::Monster, P::His),
        Some(b'e') => Piece::Pronoun(S::Actor, P::He),
        Some(b'm') => Piece::Pronoun(S::Actor, P::Him),
        Some(b's') => Piece::Pronoun(S::Actor, P::His),
        Some(b'E') => Piece::Pronoun(S::Target, P::He),
        Some(b'M') => Piece::Pronoun(S::Target, P::Him),
        Some(b'S') => Piece::Pronoun(S::Target, P::His),
        Some(b'J') => Piece::Pronoun(S::Random, P::He),
        Some(b'K') => Piece::Pronoun(S::Random, P::Him),
        Some(b'L') => Piece::Pronoun(S::Random, P::His),
        Some(b'o') => Piece::ItemNames(O::Item),
        Some(b'p') => Piece::ItemNames(O::Target),
        Some(b'O') => Piece::ItemShort(O::Item),
        Some(b'P') => Piece::ItemShort(O::Target),
        Some(b'a') => Piece::Article(O::Item),
        Some(b'A') => Piece::Article(O::Target),
        Some(b'$') => Piece::Text(b"$".to_vec()),
        Some(b'~') => Piece::Nothing,
        letter => Piece::Unknown(letter),
    }
}

/// Reads `name(argument) operator value`, and says what is odd about it although it can be asked.
/// Spaces in the name and the argument do not count, but a tab does.
fn check(text: &[u8]) -> Result<(Check, Option<Wrong>), Wrong> {
    if text.is_empty() {
        return Err(Wrong::NoCheck);
    }
    if without_blanks(text).len() > LONGEST_TEXT {
        return Err(Wrong::LongCheck);
    }
    let up_to = |text: &'_ [u8], end: u8| -> Result<(Vec<u8>, usize), Wrong> {
        let end = text.iter().position(|byte| *byte == end);
        let end = end.ok_or(Wrong::NoParentheses)?;
        let kept = text[..end].iter().filter(|byte| **byte != b' ');
        Ok((kept.copied().collect(), end + 1))
    };
    let (name, behind) = up_to(text, b'(')?;
    let text = &text[behind..];
    let (argument, behind) = up_to(text, b')')?;
    let rest = without_blanks(&text[behind..]);
    let ends = |byte: &u8| *byte == b' ' || byte.is_ascii_alphanumeric();
    let comparison = if rest.is_empty() {
        Comparison {
            operator: Vec::new(),
            value: Vec::new(),
        }
    } else {
        let end = rest.iter().position(ends).ok_or(Wrong::NoValue)?;
        Comparison {
            operator: rest[..end].to_vec(),
            value: without_blanks(&rest[end..]).to_vec(),
        }
    };
    Ok(meaning(&name, argument, comparison))
}

/// The letter of `$n`. The server does not look whether there is a `$` before it.
fn subject(letter: Option<&u8>) -> Option<Subject> {
    match letter? {
        b'i' => Some(Subject::Monster),
        b'n' => Some(Subject::Actor),
        b't' => Some(Subject::Target),
        b'r' => Some(Subject::Random),
        _ => None,
    }
}

fn object(letter: Option<&u8>) -> Option<Object> {
    match letter? {
        b'o' => Some(Object::Item),
        b'p' => Some(Object::Target),
        _ => None,
    }
}

const TRAITS: [(&str, Trait); 10] = [
    ("ispc", Trait::Player),
    ("isnpc", Trait::Monster),
    ("isevil", Trait::Evil),
    ("isgood", Trait::Good),
    ("isneutral", Trait::Neutral),
    ("isfight", Trait::Fighting),
    ("isimmort", Trait::Immortal),
    ("ischarmed", Trait::Charmed),
    ("isfollow", Trait::WithLeader),
    ("isaffected", Trait::Affected(0)),
];
const QUANTITIES: [(&str, Quantity); 9] = [
    ("health", Quantity::Health),
    ("qnum", Quantity::Of(CharacterNumber::Quest)),
    ("mpstate", Quantity::Of(CharacterNumber::State)),
    ("inroom", Quantity::Room),
    ("sex", Quantity::Of(CharacterNumber::Sex)),
    ("position", Quantity::Of(CharacterNumber::SeenPosition)),
    ("level", Quantity::Of(CharacterNumber::Level)),
    ("class", Quantity::Of(CharacterNumber::Class)),
    ("goldamt", Quantity::Of(CharacterNumber::Gold)),
];
const OF_ITEMS: [(&str, ItemNumber); 5] = [
    ("objtype", ItemNumber::Type),
    ("objval0", ItemNumber::Value(0)),
    ("objval1", ItemNumber::Value(1)),
    ("objval2", ItemNumber::Value(2)),
    ("objval3", ItemNumber::Value(3)),
];
/// Those that are like none of the others.
const SPECIAL: [&str; 8] = [
    "rand",
    "isinroom",
    "ispeaceroom",
    "isfollowing",
    "hasobj",
    "mvar",
    "number",
    "name",
];

/// The names of all checks.
pub fn checks() -> impl Iterator<Item = &'static str> {
    let traits = TRAITS.iter().map(|(name, _)| *name);
    let quantities = QUANTITIES.iter().map(|(name, _)| *name);
    let of_items = OF_ITEMS.iter().map(|(name, _)| *name);
    traits.chain(quantities).chain(of_items).chain(SPECIAL)
}

fn in_table<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    let found = table.iter().find(|(other, _)| *other == name);
    found.map(|(_, what)| *what)
}

/// The operators for texts, and those for numbers.
const FOR_TEXTS: [&[u8]; 4] = [b"==", b"!=", b"/", b"!/"];
const FOR_NUMBERS: [&[u8]; 8] = [b"==", b"!=", b">", b"<", b"<=", b">=", b"&", b"|"];

/// `mprog_keyword_replace`
fn meaning(name: &[u8], argument: Vec<u8>, comparison: Comparison) -> (Check, Option<Wrong>) {
    let lower = name.to_ascii_lowercase();
    let lower = str::from_utf8(&lower).unwrap_or_default();
    let who = subject(argument.get(1));
    let what = object(argument.get(1));
    let behind_comma = argument.get(3..).unwrap_or_default().to_vec();
    let letter = Wrong::Letter(argument.clone());
    let bad = (Check::Wrong(letter.clone()), Some(letter.clone()));
    let operator = |operators: &[&[u8]]| {
        let known = operators.contains(&&comparison.operator[..]);
        (!known).then(|| Wrong::NoOperator(comparison.operator.clone()))
    };
    let for_numbers = operator(&FOR_NUMBERS);
    let for_texts = operator(&FOR_TEXTS);

    if let Some(what) = in_table(&TRAITS, lower) {
        let check = |who| match (who, what) {
            // Also when it is somebody's shape.
            (Subject::Monster, Trait::Player) => (Check::No, None),
            (who, Trait::Affected(_)) => {
                let digit = argument.first().filter(|byte| byte.is_ascii_digit());
                let digit = digit.map_or(0, |byte| byte - b'0');
                (Check::Is(who, Trait::Affected(digit)), None)
            }
            _ => (Check::Is(who, what), None),
        };
        return who.map_or(bad, check);
    }
    if let Some(quantity) = in_table(&QUANTITIES, lower) {
        let check = |who| (Check::Number(who, quantity, comparison), for_numbers);
        return who.map_or(bad, check);
    }
    if let Some(number) = in_table(&OF_ITEMS, lower) {
        let check = |what| (Check::OfItem(what, number, comparison), for_numbers);
        return what.map_or(bad, check);
    }
    match lower {
        "rand" => (Check::Chance(small_number(&argument)), None),
        "isinroom" => (Check::InRoom(argument), None),
        "ispeaceroom" => (Check::Peaceful, None),
        "isfollowing" => match (who, subject(argument.get(4))) {
            (Some(who), Some(whom)) => (Check::Follows(who, whom, comparison), for_numbers),
            (None, _) => (
                Check::LoggedNo(Wrong::FollowingLetter),
                Some(Wrong::FollowingLetter),
            ),
            // Without the first there is nobody to ask about.
            (Some(who), None) => (
                Check::FollowsWrong(who, Wrong::FollowingLetter),
                Some(Wrong::FollowingLetter),
            ),
        },
        "hasobj" => match (who, argument.get(1)) {
            (Some(who), _) => (Check::Has(who, behind_comma, comparison), for_numbers),
            (None, Some(b'm')) => (Check::LiesHere(behind_comma, comparison), for_numbers),
            _ => (Check::No, Some(letter)),
        },
        "mvar" => {
            let who = match argument.get(1) {
                Some(b'v') => Some(Subject::Target),
                Some(b't') => None,
                _ => who,
            };
            let wrong = match (&comparison.value[..], for_texts, for_numbers) {
                // Whether it is a number depends on what the variable holds.
                ([_, ..], Some(wrong), Some(_)) => Some(wrong),
                _ => None,
            };
            match who {
                Some(who) => (Check::Variable(who, behind_comma, comparison), wrong),
                None => (Check::No, Some(letter)),
            }
        }
        "number" => match (who, what) {
            (None, None) => bad,
            (who, what) => {
                let what = what.unwrap_or(Object::Item);
                (Check::Kind(who, what, comparison), for_numbers)
            }
        },
        "name" => match (who, what) {
            (Some(who), _) => (Check::Name(who, comparison), for_texts),
            (_, Some(what)) => (Check::ItemName(what, comparison), for_texts),
            (None, None) => bad,
        },
        _ => (Check::Unknown, Some(Wrong::UnknownCheck(name.to_vec()))),
    }
}
