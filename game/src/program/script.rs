//! The newer language as a tree, and how it is read from the text: `EvalMultipleLines`,
//! `EvalExpression` and what they call in `mobprog2.c`.
//!
//! The C++ server reads the text each time that it runs, so that it finds what is wrong with a
//! line when it comes to it, if ever. Here a script is read once. What is wrong is reported with
//! file and line, and it also stays in the tree, where the server does what it always did: it
//! logs the line, and goes on with the next one or leaves the lines that belong together.

use super::MOST_LEVELS;
use super::builtin::{Block as BlockName, Builtin};
use super::head::{Trigger, wrong_head};
use super::text::{is_word, number};
use super::value::{Assignment, Operator, Text, Value};
use super::wrong::{Problem, Wrong};
use crate::commands::{is_line_end, is_space};
use crate::world::template::{self, without_space};
use crate::world::variables::variable_name;

/// The most arguments that a call has. Those after them are left out.
pub const MOST_ARGUMENTS: usize = 10;
/// The most for a [`Block`], such as `While`.
pub(super) const MOST_FOR_A_BLOCK: usize = 32;

/// A function that is being read, or a `#define`.
#[derive(Clone, Copy)]
struct Source<'a> {
    name: &'a [u8],
    /// What is between its parentheses.
    parameters: &'a [u8],
    /// What is between its braces.
    code: &'a [u8],
    file: &'a str,
    /// The line of the file with its name.
    line: u32,
    /// The one where its code begins.
    code_line: u32,
}

impl<'a> From<&'a template::Function> for Source<'a> {
    fn from(function: &'a template::Function) -> Source<'a> {
        Source {
            name: function.name.as_bytes(),
            parameters: function.parameters.as_bytes(),
            code: function.code.as_bytes(),
            file: &function.at.file,
            line: function.at.line as u32,
            code_line: function.code_line as u32,
        }
    }
}

impl<'a> From<&'a template::Constant> for Source<'a> {
    fn from(constant: &'a template::Constant) -> Source<'a> {
        Source {
            name: constant.name.as_bytes(),
            parameters: b"",
            code: constant.expression.as_bytes(),
            file: &constant.at.file,
            line: constant.at.line as u32,
            code_line: constant.at.line as u32,
        }
    }
}

/// All functions of one monster, item, room or zone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Script {
    functions: Vec<Function>,
    constants: Vec<(Vec<u8>, Literal)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    pub name: Vec<u8>,
    /// What calls it, if that is something that happens in the game.
    pub trigger: Option<Trigger>,
    pub parameters: Vec<Parameter>,
    pub file: String,
    pub line: u32,
    pub(super) body: Lines,
}

/// What a function gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    /// The name of the variable. Empty for a value that is there for the trigger, such as the
    /// 100 of `rand_prog(100, me=$t)`.
    pub name: Vec<u8>,
    pub value: Literal,
    /// Whether the value is the one that is written here. Otherwise the variable gets what the
    /// trigger calls `value`, or without that what comes in this place.
    pub fixed: bool,
}

/// A value that is in the text of a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Literal {
    Nothing,
    Number(i64),
    Text(Text),
}

impl Literal {
    pub(super) fn value<C, I, R>(&self) -> Value<C, I, R> {
        match self {
            Literal::Nothing => Value::None,
            Literal::Number(number) => Value::Number(*number),
            Literal::Text(text) => Value::Text(text.clone()),
        }
    }
}

/// Lines that belong together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Lines(pub Vec<Line>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Line {
    /// Its number in the file.
    pub number: u32,
    pub does: Statement,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Statement {
    /// What is between `[` and `]`: a line is a command.
    Commands(Vec<Vec<Piece>>),
    /// `%name = value`
    Assign {
        name: Vec<u8>,
        how: Assignment,
        /// The value may be cut off by something that cannot be read. Then nothing happens.
        value: Result<Expression, Cut>,
    },
    If {
        check: Expression,
        then: Lines,
        otherwise: Lines,
    },
    /// A line that begins with a function of the script. Its result is dropped.
    Own(Expression),
    /// One that begins with a function of the game. What it gives becomes the result of the
    /// function around it, and the rest of the line is ignored.
    Builtin(Call),
    Block(Block),
    Return(Option<Result<Expression, Cut>>),
    Break,
    Continue,
    /// It is only logged.
    Wrong(Wrong),
    /// It is logged, and the lines that belong together end here, as if there were no more.
    Stuck(Wrong),
}

/// A part of a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    Text(Vec<u8>),
    /// `$name`
    Variable {
        name: Vec<u8>,
        /// The constant with this name, for when there is no variable.
        constant: Option<Literal>,
    },
}

/// Something between two parentheses or commas that ends where nothing can be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Cut {
    /// Nobody hears of it.
    Silent,
    Logged(Wrong),
}

/// A call of a function of the script or of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Call {
    pub what: Callee,
    pub arguments: Arguments,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Callee {
    /// The place of a function in the script.
    Own(usize),
    Builtin(Builtin),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Arguments {
    List {
        values: Vec<Expression>,
        /// If this is there, nothing is called once the values are known.
        cut: Option<Cut>,
    },
    /// There are none, and nothing is called.
    Missing(Wrong),
}

/// A function of the game with lines of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Block {
    pub name: BlockName,
    pub values: Vec<Expression>,
    pub cut: Option<Cut>,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Body {
    Lines(Lines),
    /// The text of a `MakeString`.
    Text(Result<Text, Wrong>),
}

/// Values and operators. There is no precedence: `2 * 3 + 4` is `2 * (3 + 4)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Expression {
    /// There is nothing between two commas or parentheses.
    Empty,
    /// `-`, for all that follows.
    Minus(Box<Expression>),
    /// It is logged, and gives no value.
    Unreadable(Wrong),
    /// One value.
    Value(Operand),
    /// A value, an operator and what follows.
    Joined(Operand, Operator, Box<Expression>),
    /// An operator without anything behind it.
    Half(Operand, Operator),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Operand {
    /// A variable. If there is none now, it is a constant or a number, and otherwise a mistake.
    Name {
        name: Vec<u8>,
        otherwise: Result<Literal, Wrong>,
    },
    Text(Text),
    Group(Box<Expression>),
    /// `!`, up to the next operator.
    Not(Box<Expression>),
    Call(Call),
}

impl Script {
    /// Reads a script. Its functions are in the order of the server's list, the last in the file
    /// first: the first one with a name is the one that is meant by it. What is wrong comes in
    /// the order of these.
    pub fn read(text: &template::Script) -> (Script, Vec<Problem>) {
        let mut problems = Vec::new();
        let mut script = Script::default();
        let functions: Vec<Source> = text.functions.iter().map(Source::from).collect();
        let functions = &functions[..];
        for constant in &text.constants {
            let source = Source::from(constant);
            let mut reader = Reader::new(&source, functions, &script.constants);
            let value = reader.constant_of();
            if let Some(value) = value {
                problems.extend(reader.finish());
                script.define(source.name, value);
            } else {
                let wrong = Wrong::NoConstant(source.code.to_vec());
                problems.push(reader.problem(source.line, wrong));
            }
        }
        for source in functions {
            let trigger = Trigger::named(source.name);
            let mut reader = Reader::new(source, functions, &script.constants);
            let parameters = reader.parameters(trigger.is_some_and(Trigger::is_reserved));
            if let Some(wrong) = trigger.and_then(|trigger| wrong_head(trigger, &parameters)) {
                reader.problems.push(reader.problem(source.line, wrong));
            }
            let body = reader.lines(Part::all(source.code));
            problems.extend(reader.finish());
            script.functions.push(Function {
                name: source.name.to_vec(),
                trigger,
                parameters,
                file: source.file.into(),
                line: source.line,
                body,
            });
        }
        (script, problems)
    }

    fn define(&mut self, name: &[u8], value: Literal) {
        // GetVarList in mobprog2.c replaces a value only after evaluating
        // the new one. The first successful definition keeps its place.
        let mut known = self.constants.iter_mut();
        match known.find(|(key, _)| key == name) {
            Some((_, previous)) => *previous = value,
            None => self.constants.push((name.to_vec(), value)),
        }
    }

    /// The file reader can encounter the same owner more than once. Start
    /// afresh for each root, keeping the constants through its includes.
    pub(super) fn read_definitions() -> impl FnMut(&template::Constant, bool) -> Vec<Vec<u8>> {
        let mut seen = Script::default();
        move |constant, first| {
            if first {
                seen.constants.clear();
            }
            let source = Source::from(constant);
            let mut reader = Reader::new(&source, &[], &seen.constants);
            let mut lines = Vec::new();
            reader.reload = Some(&mut lines);
            if let Some(value) = reader.constant_of() {
                seen.define(source.name, value);
            }
            lines
        }
    }

    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    pub fn constants(&self) -> &[(Vec<u8>, Literal)] {
        &self.constants
    }
}

/// While the files are read there is nobody and nothing that a value could be.
type Fixed = Value<(), (), ()>;

impl Reader<'_> {
    fn say(&mut self, parts: &[&[u8]]) {
        if let Some(lines) = &mut self.reload {
            lines.push(parts.concat());
        }
    }

    /// EvalValue reports only the part that it evaluates. In particular
    /// a stopped logical expression never reports its right hand side.
    fn not_read(&mut self, wrong: &Wrong) {
        if self.reload.is_none() {
            return;
        }
        let name = self.source.name;
        match wrong {
            Wrong::Unreadable { text, word } => {
                self.say(&[
                    b"Invalid syntax in evaluate (",
                    name,
                    b"): \"",
                    text,
                    b" ()\"",
                ]);
                self.say(&[b"error caused by \"", word, b"\""]);
            }
            Wrong::Unbalanced(left, right) => self.say(&[
                format!("Mis-matched {left}{right}'s - function ").as_bytes(),
                name,
            ]),
            Wrong::TooManyLevels => self.say(&[format!(
                "Parts of programs are {MOST_LEVELS} deep inside each other: no more"
            )
            .as_bytes()]),
            _ => {}
        }
    }

    /// The left variable may have a name. The temporary right operand
    /// and the destination of the expression both start unnamed.
    fn math(&mut self, left: &Operand, operator: &Operator, why: &super::Mismatch) {
        use super::{Mismatch, OPERATORS};
        if self.reload.is_none() {
            return;
        }
        match why {
            Mismatch::NoSum(..) => self.say(&[b"Improper types in Variable Add"]),
            Mismatch::NotComparable(a, b) => {
                let name = match left {
                    Operand::Name { name, .. } if self.constant(name).is_some() => name.as_slice(),
                    _ => &[],
                };
                self.say(&[
                    b"Incompatible types in Variable Compare: ",
                    name,
                    format!(" - {},  - {}", *a as i32, *b as i32).as_bytes(),
                ]);
            }
            Mismatch::NoNumbers(a, b) => {
                let word = match operator {
                    Operator::Unknown(bytes) => bytes.as_slice(),
                    _ => OPERATORS
                        .into_iter()
                        .find(|(_, op)| op == operator)
                        .map_or(&b""[..], |(word, _)| word.as_bytes()),
                };
                self.say(&[
                    b"Operators are only allowed with integer-type variables ",
                    format!("(, {{{},{}}}, '", *a as i32, *b as i32).as_bytes(),
                    word,
                    b"')",
                ]);
            }
            Mismatch::DividedByZero => self.say(&[b"Division by 0"]),
            Mismatch::UnknownOperator(word) => self.say(&[b"Unknown operator in math (): ", word]),
            Mismatch::NoValueYet => {}
        }
    }

    /// A definition can use any earlier constant. No shipped definition calls a function.
    fn constant_of(&mut self) -> Option<Literal> {
        let expression = self.expression(Part::all(self.source.code));
        match self.fixed(&expression)? {
            Value::None => Some(Literal::Nothing),
            Value::Number(number) => Some(Literal::Number(number)),
            Value::Text(text) => Some(Literal::Text(text)),
            _ => None,
        }
    }

    /// EvalValue reads a group, a negated value and a present right operand into
    /// a fresh variable. Each starts with nothing, even when the inner read fails.
    fn fixed_inside(&mut self, expression: &Expression) -> Fixed {
        self.fixed(expression).unwrap_or(Value::None)
    }

    fn fixed(&mut self, expression: &Expression) -> Option<Fixed> {
        let (first, operator, rest) = match expression {
            Expression::Value(first) => return self.fixed_part(first),
            Expression::Minus(value) => {
                let value = self.fixed_inside(value);
                let Value::Number(number) = value else {
                    if self.reload.is_some() {
                        self.say(&[
                            b"Wrong type in negation operator: ",
                            (value.kind() as i32).to_string().as_bytes(),
                            b" (",
                            self.source.name,
                            b")",
                        ]);
                    }
                    self.report(
                        Part::all(self.source.code),
                        Wrong::NotNegative(value.kind()),
                    );
                    return None;
                };
                return Some(Value::Number(number.wrapping_neg()));
            }
            Expression::Joined(first, operator, rest) => (first, operator, Some(rest)),
            Expression::Half(first, operator) => (first, operator, None),
            Expression::Empty => return None,
            Expression::Unreadable(why) => {
                self.not_read(why);
                return None;
            }
        };
        let left = first;
        let first = self.fixed_part(left)?;
        if operator.is_decided_by(first.is_true()) {
            return Some(first);
        }
        let Some(rest) = rest else {
            self.say(&[b"Expecting rhs, but got none! (", self.source.name, b")"]);
            return None;
        };
        let second = self.fixed_inside(rest);
        let mut result = Value::None;
        if let Err(why) = first.join(operator, &second, &mut result) {
            self.math(left, operator, &why);
            // Variable::Math can complain and still give a result. The reader
            // already reports an unknown operator where it appears.
            let failed = why.is_failure();
            if !matches!(operator, Operator::Unknown(_)) {
                self.report(Part::all(self.source.code), Wrong::Mismatch(why));
            }
            if failed {
                return None;
            }
        }
        Some(result)
    }

    fn fixed_part(&mut self, operand: &Operand) -> Option<Fixed> {
        match operand {
            Operand::Name { otherwise, .. } => match otherwise {
                Ok(value) => Some(value.value()),
                Err(why) => {
                    self.not_read(why);
                    None
                }
            },
            Operand::Text(text) => Some(Value::Text(text.clone())),
            Operand::Group(group) => Some(self.fixed_inside(group)),
            Operand::Not(value) => Some(Value::truth(!self.fixed_inside(value).is_true())),
            Operand::Call(_) => None,
        }
    }
}

/// A part of the code of a function, which knows where it is.
#[derive(Clone, Copy)]
struct Part<'a> {
    code: &'a [u8],
    start: usize,
    end: usize,
}

impl<'a> Part<'a> {
    fn all(code: &'a [u8]) -> Part<'a> {
        Part {
            code,
            start: 0,
            end: code.len(),
        }
    }

    fn bytes(self) -> &'a [u8] {
        &self.code[self.start..self.end]
    }

    fn first(self) -> Option<u8> {
        self.bytes().first().copied()
    }

    /// Without the first `count` bytes.
    fn after(self, count: usize) -> Part<'a> {
        Part {
            start: self.start + count,
            ..self
        }
    }

    /// Only the first `count` bytes.
    fn before(self, count: usize) -> Part<'a> {
        Part {
            end: self.start + count,
            ..self
        }
    }

    /// Up to the first byte that is like this, and from there on.
    fn split(self, ends: impl Fn(u8) -> bool) -> (Part<'a>, Part<'a>) {
        let count = self.bytes().iter().position(|byte| ends(*byte));
        let count = count.unwrap_or(self.bytes().len());
        (self.before(count), self.after(count))
    }

    fn without_space(self) -> Part<'a> {
        self.split(|byte| !is_space(byte)).1
    }

    /// The letters, digits and underscores at the beginning, and the rest.
    fn word(self) -> (Part<'a>, Part<'a>) {
        self.split(|byte| !is_word(byte))
    }

    /// What is between the bracket that this begins with and the one that belongs to it, and
    /// what comes after that: `GetBtwChars`. Brackets in quotes do not count, and neither does
    /// anything behind `//` in a line, also in quotes.
    fn between(self, open: u8, close: u8) -> Result<(Part<'a>, Part<'a>), Wrong> {
        let bytes = self.bytes();
        if bytes.first() != Some(&open) {
            return Err(Wrong::Expected(char::from(open)));
        }
        let mut depth = 0;
        let mut quoted = false;
        let mut at = 0;
        while let Some(&byte) = bytes.get(at) {
            if byte == close && (byte != open || depth == 1) {
                if !quoted {
                    depth -= 1;
                }
                if depth == 0 {
                    return Ok((self.after(1).before(at - 1), self.after(at + 1)));
                }
            } else if byte == open {
                depth += i32::from(!quoted);
            } else if byte == b'"' {
                quoted = !quoted;
            } else if byte == b'/' && bytes.get(at + 1) == Some(&b'/') {
                at += self.after(at).split(is_line_end).0.bytes().len();
            }
            at += 1;
        }
        Err(Wrong::Unbalanced(char::from(open), char::from(close)))
    }

    /// How far a value goes, up to a comma, a `//` or the end: `EvalLength`. An operator at the
    /// very end does not belong to it.
    fn value(self) -> Result<Part<'a>, Cut> {
        let mut rest = self;
        let mut end = None;
        while rest.first().is_some() {
            rest = rest.without_space().word().1;
            end = Some(rest.start);
            rest = rest.without_space();
            let bracket = match rest.first() {
                None => break,
                Some(b'(') => b')',
                Some(b'"') => b'"',
                Some(byte) if is_operator(byte) => {
                    rest = rest.after(1);
                    continue;
                }
                Some(b'/') if rest.bytes().get(1) != Some(&b'/') => {
                    rest = rest.after(1);
                    continue;
                }
                Some(b'/' | b',') => break,
                Some(_) => return Err(Cut::Silent),
            };
            let open = rest.first().unwrap_or(bracket);
            rest = rest.between(open, bracket).map_err(Cut::Logged)?.1;
            end = Some(rest.start);
        }
        let end = end.ok_or(Cut::Silent)?;
        Ok(self.before(end - self.start))
    }
}

/// Those that end what a `!` is about, and that a value can go on after.
fn is_operator(byte: u8) -> bool {
    matches!(
        byte,
        b'+' | b'*' | b'-' | b'>' | b'<' | b'&' | b'|' | b'=' | b'!' | b'~'
    )
}

/// Reads one function.
struct Reader<'a> {
    source: &'a Source<'a>,
    /// All functions of the script.
    functions: &'a [Source<'a>],
    constants: &'a [(Vec<u8>, Literal)],
    reload: Option<&'a mut Vec<Vec<u8>>>,
    problems: Vec<Problem>,
    /// How many parts of the function are open, one inside the other.
    level: u32,
    /// Names that something in this function gives a value.
    variables: Vec<Vec<u8>>,
    /// Names that are only right if they are among those.
    unknown: Vec<(Vec<u8>, Problem)>,
}

impl<'a> Reader<'a> {
    fn new(
        source: &'a Source<'a>,
        functions: &'a [Source<'a>],
        constants: &'a [(Vec<u8>, Literal)],
    ) -> Reader<'a> {
        Reader {
            source,
            functions,
            constants,
            reload: None,
            problems: Vec::new(),
            level: 0,
            variables: Vec::new(),
            unknown: Vec::new(),
        }
    }

    fn finish(self) -> Vec<Problem> {
        let mut problems = self.problems;
        let is_variable = |name: &Vec<u8>| {
            let mut variables = self.variables.iter();
            variables.any(|variable| variable.eq_ignore_ascii_case(name))
        };
        let unknown = self.unknown.into_iter();
        let unknown = unknown.filter(|(name, _)| !is_variable(name));
        problems.extend(unknown.map(|(_, problem)| problem));
        problems.sort_by_key(|problem| problem.line);
        problems
    }

    fn line(&self, part: Part) -> u32 {
        let before = &part.code[..part.start];
        let ends = before.iter().filter(|byte| **byte == b'\n').count();
        self.source.code_line + ends as u32
    }

    fn problem(&self, line: u32, wrong: Wrong) -> Problem {
        Problem {
            file: self.source.file.into(),
            line,
            wrong,
        }
    }

    fn report(&mut self, part: Part, wrong: Wrong) -> Wrong {
        let problem = self.problem(self.line(part), wrong.clone());
        self.problems.push(problem);
        wrong
    }

    fn report_cut(&mut self, part: Part, cut: Cut) -> Cut {
        self.report(
            part,
            match &cut {
                Cut::Silent if part.first().is_none() => Wrong::Empty,
                Cut::Silent => Wrong::Odd(part.bytes().into()),
                Cut::Logged(wrong) => wrong.clone(),
            },
        );
        cut
    }

    /// The place of the function that is meant by a name.
    fn own(&self, name: &[u8]) -> Option<usize> {
        let mut functions = self.functions.iter();
        let same = |other: &Source| !name.is_empty() && other.name.eq_ignore_ascii_case(name);
        functions.position(same)
    }

    fn constant(&self, name: &[u8]) -> Option<&Literal> {
        let mut constants = self.constants.iter();
        let found = constants.find(|(constant, _)| constant == name);
        found.map(|(_, value)| value)
    }

    fn parameters(&mut self, triggered: bool) -> Vec<Parameter> {
        let mut parameters = Vec::new();
        for text in template::parameters(self.source.parameters) {
            let equals = text.iter().position(|byte| *byte == b'=');
            let parameter = match equals {
                Some(at) => Parameter {
                    name: text[..at].to_vec(),
                    value: Literal::Text(text[at + 1..].into()),
                    fixed: false,
                },
                None if triggered => Parameter {
                    name: Vec::new(),
                    value: number(text).map_or(Literal::Text(text.into()), Literal::Number),
                    fixed: true,
                },
                None => Parameter {
                    name: text.to_vec(),
                    value: Literal::Nothing,
                    fixed: false,
                },
            };
            if !parameter.fixed && !parameter.name.iter().all(|byte| is_word(*byte)) {
                let problem = self.problem(self.source.line, Wrong::Odd(text.to_vec()));
                self.problems.push(problem);
            }
            self.variables.push(parameter.name.clone());
            parameters.push(parameter);
        }
        parameters
    }

    /// Reads what is one level further inside. The server never comes so far that there are too many.
    fn inside<T>(&mut self, part: Part<'a>, read: impl FnOnce(&mut Self) -> T) -> Result<T, Wrong> {
        if self.level == MOST_LEVELS {
            return Err(self.report(part, Wrong::TooManyLevels));
        }
        self.level += 1;
        let result = read(self);
        self.level -= 1;
        Ok(result)
    }

    fn lines(&mut self, code: Part<'a>) -> Lines {
        let lines = self.inside(code, |reader| reader.lines_inside(code));
        lines.unwrap_or_default()
    }

    fn lines_inside(&mut self, code: Part<'a>) -> Lines {
        let mut lines = Vec::new();
        let mut rest = code;
        while rest.first().is_some() {
            let line = rest.without_space();
            let (text, after) = line.split(is_line_end);
            rest = after;
            let Some(does) = self.statement(text, line, &mut rest) else {
                continue;
            };
            let stuck = matches!(does, Statement::Stuck(_));
            lines.push(Line {
                number: self.line(line),
                does,
            });
            if stuck {
                break;
            }
        }
        Lines(lines)
    }

    /// What the line `text` does, or nothing for a comment. `all` is everything from there on,
    /// and `rest` where the next line begins, which is moved if this one has lines of its own.
    fn statement(
        &mut self,
        text: Part<'a>,
        all: Part<'a>,
        rest: &mut Part<'a>,
    ) -> Option<Statement> {
        let wrong = |wrong| Some(Statement::Wrong(wrong));
        match text.bytes() {
            [] | [b'/', b'/', ..] => return None,
            [b'[', .., last] if *last != b'[' => {
                return Some(self.stuck(text, Wrong::Expected('[')));
            }
            [b'[', ..] => {
                // The bracket at the end of the line is the one that counts.
                let bracket = Part {
                    start: text.end - 1,
                    ..all
                };
                return Some(match bracket.between(b'[', b']') {
                    Ok((commands, after)) => {
                        *rest = after;
                        self.commands(commands)
                    }
                    Err(why) => self.stuck(text, why),
                });
            }
            [b'%', ..] => return self.assign(text.after(1)),
            [first, ..] if !first.is_ascii_alphabetic() => {
                return wrong(self.report(text, Wrong::Nonsense(text.bytes().into())));
            }
            _ => {}
        }
        let (word, after) = text.word();
        let name = word.bytes();
        if Trigger::reserved(name).is_some() {
            return wrong(self.report(text, Wrong::Nonsense(text.bytes().into())));
        }
        if name == b"if" {
            return Some(self.check(all, rest));
        }
        if self.own(name).is_some() {
            return Some(Statement::Own(self.expression(text)));
        }
        Some(match name {
            b"return" => {
                let value = after.without_space();
                let value = value.first().map(|_| self.value(value));
                Statement::Return(value)
            }
            b"break" => Statement::Break,
            _ => {
                if let Some(builtin) = Builtin::named(name) {
                    return Some(Statement::Builtin(self.builtin(builtin, text).0));
                }
                if let Some(block) = BlockName::named(name) {
                    return Some(self.block(block, all, rest));
                }
                if name == b"continue" {
                    return Some(Statement::Continue);
                }
                return wrong(self.report(text, Wrong::Nonsense(text.bytes().into())));
            }
        })
    }

    fn stuck(&mut self, part: Part, wrong: Wrong) -> Statement {
        Statement::Stuck(self.report(part, wrong))
    }

    /// `HandleLiteralCall`: `$name` is a variable, and `$$` is a `$`.
    fn commands(&mut self, text: Part<'a>) -> Statement {
        // Each of them is a level more, and none is done where there is no more.
        if self.level == MOST_LEVELS {
            self.report(text, Wrong::TooManyLevels);
        }
        let mut commands = Vec::new();
        let mut rest = text.without_space();
        while rest.first().is_some() {
            let (line, after) = rest.split(is_line_end);
            rest = after.without_space();
            let mut pieces = Vec::new();
            let mut left = line;
            while left.first().is_some() {
                let (plain, variable) = left.split(|byte| byte == b'$');
                let mut plain = plain.bytes().to_vec();
                left = variable;
                if left.bytes().starts_with(b"$$") {
                    plain.push(b'$');
                    left = left.after(2);
                }
                if !plain.is_empty() {
                    pieces.push(Piece::Text(plain));
                } else if left.first().is_some() {
                    let (name, after) = left.after(1).word();
                    pieces.push(self.variable(name));
                    left = after;
                }
            }
            commands.push(pieces);
        }
        Statement::Commands(commands)
    }

    fn variable(&mut self, name: Part) -> Piece {
        let constant = self.constant(name.bytes()).cloned();
        let name_bytes = name.bytes().to_vec();
        if constant.is_none() {
            let wrong = Wrong::NoVariable(name_bytes.clone());
            let problem = self.problem(self.line(name), wrong);
            self.unknown.push((name_bytes.clone(), problem));
        }
        Piece::Variable {
            name: name_bytes,
            constant,
        }
    }

    /// `HandleAssignCall`
    fn assign(&mut self, text: Part<'a>) -> Option<Statement> {
        let (name, rest) = text.without_space().word();
        let bytes = name.bytes();
        let wrong = if bytes.is_empty() {
            Some(Wrong::NoName)
        } else if self.own(bytes).is_some()
            || Trigger::reserved(bytes).is_some()
            || Builtin::named(bytes).is_some()
            || BlockName::named(bytes).is_some()
            || self.constant(bytes).is_some()
        {
            Some(Wrong::Taken(bytes.to_vec()))
        } else {
            None
        };
        if let Some(wrong) = wrong {
            return Some(Statement::Wrong(self.report(text, wrong)));
        }
        let (operator, rest) = rest.without_space().split(ends_operator);
        let how = Assignment::named(operator.bytes());
        if let Assignment::Unknown(operator) = &how {
            self.report(name, Wrong::UnknownOperator(operator.clone()));
        }
        self.variables.push(variable_name(bytes));
        let value = self.value(rest.without_space());
        Some(Statement::Assign {
            name: bytes.to_vec(),
            how,
            value,
        })
    }

    /// `HandleIfCall`
    fn check(&mut self, all: Part<'a>, rest: &mut Part<'a>) -> Statement {
        let (check, body, after) = match self.head_and_body(all) {
            Ok(parts) => parts,
            Err(wrong) => return self.stuck(all, wrong),
        };
        let mut after = after.without_space();
        let mut otherwise = None;
        let (word, behind) = after.word();
        if word.bytes() == b"else" {
            match behind.without_space().between(b'{', b'}') {
                Ok((body, behind)) => {
                    otherwise = Some(body);
                    after = behind;
                }
                Err(wrong) => return self.stuck(word, wrong),
            }
        }
        *rest = after;
        Statement::If {
            check: self.expression(check),
            then: self.lines(body),
            otherwise: otherwise.map(|body| self.lines(body)).unwrap_or_default(),
        }
    }

    /// What is in the parentheses and in the braces behind the word that `all` begins with, and
    /// what comes after them.
    #[allow(clippy::type_complexity)]
    fn head_and_body(&self, all: Part<'a>) -> Result<(Part<'a>, Part<'a>, Part<'a>), Wrong> {
        let head = all.word().1.without_space();
        let (head, rest) = head.between(b'(', b')')?;
        let (body, after) = rest.without_space().between(b'{', b'}')?;
        Ok((head, body, after))
    }

    /// `HandleBracketedCall`
    fn block(&mut self, name: BlockName, all: Part<'a>, rest: &mut Part<'a>) -> Statement {
        let (head, body, after) = match self.head_and_body(all) {
            Ok(parts) => parts,
            Err(wrong) => return self.stuck(all, wrong),
        };
        *rest = after.without_space();
        let (values, cut) = if name == BlockName::While {
            // Its condition is not a list.
            (vec![self.expression(head)], None)
        } else {
            self.values(head, MOST_FOR_A_BLOCK)
        };
        if name.sets_a_variable()
            && let Some(Expression::Value(Operand::Text(text))) = values.first()
        {
            self.variables.push(variable_name(text.bytes()));
        }
        if name != BlockName::While && cut.is_none() && values.len() != name.arguments() {
            self.report(all, Wrong::BlockArguments(name));
        }
        let body = if name == BlockName::MakeString {
            let text = body.split(|byte| byte == b'[').1;
            let text = text
                .between(b'[', b']')
                .map(|(text, _)| text.bytes().into());
            let text = text.map_err(|wrong| {
                let unbalanced = matches!(wrong, Wrong::Unbalanced(..));
                self.report(body, Wrong::NoText { unbalanced })
            });
            Body::Text(text)
        } else {
            Body::Lines(self.lines(body))
        };
        Statement::Block(Block {
            name,
            values,
            cut,
            body,
        })
    }

    /// A value that may be followed by something else.
    fn value(&mut self, text: Part<'a>) -> Result<Expression, Cut> {
        match text.value() {
            Ok(value) => Ok(self.expression(value)),
            Err(cut) => Err(self.report_cut(text, cut)),
        }
    }

    /// The values between two parentheses. Only a comma is right behind one, but the server
    /// passes over any byte, so `a , b` is three values with nothing in the middle.
    fn values(&mut self, list: Part<'a>, most: usize) -> (Vec<Expression>, Option<Cut>) {
        let mut values = Vec::new();
        let mut rest = list.without_space();
        while rest.first().is_some() {
            let value = match rest.value() {
                Ok(value) => value,
                Err(cut) => return (values, Some(self.report_cut(rest, cut))),
            };
            values.push(self.expression(value));
            rest = rest.after(value.bytes().len());
            if rest.first().is_some() {
                rest = rest.after(1).without_space();
            }
        }
        if values.len() > most {
            self.report(list, Wrong::TooMany(most));
        }
        (values, None)
    }

    /// The arguments behind the name that `text` begins with, and what comes after them.
    fn arguments(&mut self, text: Part<'a>) -> (Arguments, Option<Part<'a>>) {
        let list = text.word().1.without_space();
        match list.between(b'(', b')') {
            Ok((list, after)) => {
                let (values, cut) = self.values(list, MOST_ARGUMENTS);
                (Arguments::List { values, cut }, Some(after))
            }
            Err(wrong) => (Arguments::Missing(self.report(text, wrong)), None),
        }
    }

    /// Reports a call of a function of the script that is not called with so few arguments. One
    /// that a trigger calls can have values of its own, and is not looked at here.
    fn count_for(&mut self, place: usize, arguments: &Arguments, text: Part) {
        let function = &self.functions[place];
        let Arguments::List { values, cut: None } = arguments else {
            return;
        };
        let parameters = function.parameters.split(|byte| *byte == b',');
        let wanted = parameters.filter(|text| !without_space(text).is_empty());
        let wanted = wanted.count();
        if Trigger::named(function.name).is_none() && values.len() < wanted {
            let got = values.len();
            self.report(text, Wrong::TooFew { wanted, got });
        }
    }

    /// The call that `text` begins with, and what comes after it.
    fn builtin(&mut self, builtin: Builtin, text: Part<'a>) -> (Call, Option<Part<'a>>) {
        let (arguments, after) = self.arguments(text);
        if let Arguments::List { values, cut: None } = &arguments
            && !builtin.takes(values.len())
        {
            self.report(text, Wrong::Arguments(builtin));
        }
        let what = Callee::Builtin(builtin);
        (Call { what, arguments }, after)
    }

    /// `EvalExpression`
    fn expression(&mut self, text: Part<'a>) -> Expression {
        let value = self.inside(text, |reader| reader.expression_inside(text));
        value.unwrap_or_else(Expression::Unreadable)
    }

    fn expression_inside(&mut self, text: Part<'a>) -> Expression {
        if text.first().is_none() {
            self.report(text, Wrong::Empty);
            return Expression::Empty;
        }
        let text = text.without_space();
        let (word, after) = text.word();
        let name = word.bytes();
        let (operand, rest) = if let Some(place) = self.own(name) {
            let (arguments, after) = self.arguments(text);
            self.count_for(place, &arguments, text);
            let what = Callee::Own(place);
            (Operand::Call(Call { what, arguments }), after)
        } else if let Some(builtin) = Builtin::named(name) {
            let (call, after) = self.builtin(builtin, text);
            (Operand::Call(call), after)
        } else if !name.is_empty() {
            (self.name(text, name), Some(after))
        } else {
            match self.symbol(text) {
                Ok(found) => found,
                Err(whole) => return whole,
            }
        };
        // Nothing comes after a call that is not finished.
        let rest = rest.map_or(text.after(text.bytes().len()), Part::without_space);
        if rest.first().is_none() {
            return Expression::Value(operand);
        }
        let (name, behind) = rest.split(ends_operator);
        let operator = Operator::named(name.bytes());
        if behind.first().is_none() {
            self.report(rest, Wrong::NothingBehind(name.bytes().into()));
            return Expression::Half(operand, operator);
        }
        if let Operator::Unknown(name) = &operator {
            self.report(rest, Wrong::UnknownOperator(name.clone()));
        }
        Expression::Joined(operand, operator, Box::new(self.expression(behind)))
    }

    /// A word that is no function.
    fn name(&mut self, text: Part, name: &[u8]) -> Operand {
        let literal = self.constant(name).cloned();
        let literal = literal.or_else(|| number(name).map(Literal::Number));
        let otherwise = literal.ok_or_else(|| Wrong::Unreadable {
            text: text.bytes().into(),
            word: name.into(),
        });
        if let Err(wrong) = &otherwise {
            let problem = self.problem(self.line(text), wrong.clone());
            self.unknown.push((name.to_vec(), problem));
        }
        Operand::Name {
            name: name.to_vec(),
            otherwise,
        }
    }

    /// Something that does not begin with a word, and what comes after it. An error is a whole
    /// expression: nothing that follows belongs to anything else.
    #[allow(clippy::type_complexity)]
    fn symbol(&mut self, text: Part<'a>) -> Result<(Operand, Option<Part<'a>>), Expression> {
        match text.first() {
            Some(b'"') => match text.between(b'"', b'"') {
                Ok((text, after)) => Ok((Operand::Text(text.bytes().into()), Some(after))),
                Err(wrong) => Err(Expression::Unreadable(self.report(text, wrong))),
            },
            Some(b'(') => match text.between(b'(', b')') {
                Ok((group, after)) => {
                    let group = Box::new(self.expression(group));
                    Ok((Operand::Group(group), Some(after)))
                }
                Err(wrong) => Err(Expression::Unreadable(self.report(text, wrong))),
            },
            Some(b'-') => {
                let rest = self.expression(text.after(1));
                Err(Expression::Minus(Box::new(rest)))
            }
            Some(b'!') => {
                let begin = text.after(1).without_space();
                let mut rest = begin;
                while let Some(byte) = rest.first()
                    && !is_operator(byte)
                {
                    rest = match byte {
                        b'(' => match rest.between(b'(', b')') {
                            Ok((_, after)) => after,
                            Err(wrong) => {
                                return Err(Expression::Unreadable(self.report(text, wrong)));
                            }
                        },
                        _ => rest.after(1),
                    };
                }
                let value = self.expression(begin.before(rest.start - begin.start));
                Ok((Operand::Not(Box::new(value)), Some(rest)))
            }
            _ => {
                let wrong = Wrong::Unreadable {
                    text: text.bytes().into(),
                    word: Vec::new(),
                };
                Err(Expression::Unreadable(self.report(text, wrong)))
            }
        }
    }
}

/// `CLEAROPR`: an operator goes up to a space, a word, a parenthesis or a quote.
fn ends_operator(byte: u8) -> bool {
    is_space(byte) || is_word(byte) || matches!(byte, b'(' | b'"')
}
