//! What can be wrong with a program, found when it is read or when it runs.

use std::fmt;

use super::builtin::{Block, Builtin};
use super::value::{Kind, Mismatch};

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

/// What is wrong with a line of the newer language. Those up to [`Wrong::NoConstant`] are found
/// when the script is read, and most of them are said again whenever the line runs. The others
/// depend on what a variable holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// A line that begins with nothing that means anything. It is passed over.
    Nonsense(Vec<u8>),
    /// This has to come here.
    Expected(char),
    Unbalanced(char, char),
    /// There is no value where there has to be one.
    Empty,
    /// Something behind a value that is no part of it, so the line does nothing.
    Odd(Vec<u8>),
    /// No variable, constant or number, and nothing else that has a value.
    Unreadable {
        text: Vec<u8>,
        word: Vec<u8>,
    },
    NoVariable(Vec<u8>),
    /// `%` without a name.
    NoName,
    /// Functions and constants cannot get a value.
    Taken(Vec<u8>),
    /// An operator without a value behind it.
    NothingBehind(Vec<u8>),
    UnknownOperator(Vec<u8>),
    /// Those after the first so many are left out.
    TooMany(usize),
    /// A function of the script does not run with so few arguments.
    TooFew {
        wanted: usize,
        got: usize,
    },
    Arguments(Builtin),
    BlockArguments(Block),
    /// The text of a `MakeString` is not between `[` and `]`.
    NoText {
        unbalanced: bool,
    },
    /// The arguments of a function that a trigger starts are not what the trigger looks for.
    Head,
    /// Only a number, a text or another constant can be one.
    NoConstant(Vec<u8>),

    /// One of them, which the trigger now came to.
    HeadKind(usize, Kind),
    /// A function got something else than it can use.
    Kinds(Builtin, Vec<Kind>),
    BlockKinds(Block, Vec<Kind>),
    Mismatch(Mismatch),
    /// Only a number can have a `-` before it.
    NotNegative(Kind),
    /// Nobody is there who could do it.
    Nobody,
    /// Something that is not there has no variables.
    NoOwner,
    /// A variable has to have a name.
    NamelessVariable,
    /// A block about somebody or a room that does not exist.
    NobodyFor(Block),
    NoRoomFor(Block),
    NoDirection(i64),
    NoDoor(i64),
    UnknownFlags(Vec<u8>),
    UnknownFlagNumber(i64),
    /// Hit points go from 1 to the most that somebody can have, and mana and experience from 0.
    TooMuchOrLittle {
        what: &'static str,
        asked: i64,
        gets: i64,
    },
    /// Nobody can come into the game in a room with this number.
    NoHome(i64),
    /// What this flag says is not for a program to change.
    OwnedFlag(&'static str),
    /// Levels and the most of hit points and mana cannot be set, and experience only taken.
    Fixed,
    UnknownTime,
    OnAPlayer,
    NegativeLength,
    /// `Mid` with a negative number.
    NegativePart,
    /// `Mid` beyond the end of the text.
    BeyondTheEnd,
    /// A `While` that has gone round 10000 times.
    TooManyRounds,
    /// A program and all that it started have done [`super::MOST_STEPS`].
    TooManySteps,
    /// [`super::MOST_PROGRAMS`] run inside each other.
    TooDeep,
    /// [`super::MOST_LEVELS`] are inside each other.
    TooManyLevels,
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = String::from_utf8_lossy;
        match self {
            Wrong::Nonsense(line) => write!(f, "this means nothing: {}", text(line)),
            Wrong::Expected(byte) => write!(f, "a {byte} is missing"),
            Wrong::Unbalanced(open, close) => write!(f, "an {open} without its {close}"),
            Wrong::Empty => write!(f, "a value is missing"),
            Wrong::Odd(rest) => write!(f, "this cannot be read: {}", text(rest)),
            Wrong::Unreadable { text: all, word } if word.is_empty() => {
                write!(f, "this is no value: {}", text(all))
            }
            Wrong::Unreadable { word, .. } => write!(f, "nothing is called {}", text(word)),
            Wrong::NoVariable(name) => write!(f, "there is no variable {}", text(name)),
            Wrong::NoName => write!(f, "a variable without a name"),
            Wrong::Taken(name) => write!(f, "{} is no variable", text(name)),
            Wrong::NothingBehind(name) => write!(f, "nothing comes after {}", text(name)),
            Wrong::UnknownOperator(name) => write!(f, "there is no operator \"{}\"", text(name)),
            Wrong::TooMany(most) => write!(f, "more than {most} arguments"),
            Wrong::TooFew { wanted, got } => write!(f, "{got} arguments instead of {wanted}"),
            Wrong::Arguments(function) => {
                write!(f, "{} takes another number of arguments", function.name())
            }
            Wrong::BlockArguments(block) => {
                let (name, count) = (block.name(), block.arguments());
                write!(f, "the arguments of {name} are not {count}")
            }
            Wrong::NoText { .. } => write!(f, "MakeString needs its text between [ and ]"),
            Wrong::Head => write!(f, "the trigger does not understand these arguments"),
            Wrong::HeadKind(place, kind) => {
                write!(
                    f,
                    "the trigger does not expect {kind:?} as argument {}",
                    place + 1
                )
            }
            Wrong::NoConstant(value) => write!(f, "this is no constant: {}", text(value)),
            Wrong::Kinds(function, kinds) => {
                write!(f, "{} cannot use {kinds:?}", function.name())
            }
            Wrong::BlockKinds(block, kinds) => write!(f, "{} cannot use {kinds:?}", block.name()),
            Wrong::Mismatch(why) => write!(f, "{why}"),
            Wrong::NotNegative(kind) => write!(f, "{kind:?} cannot be negative"),
            Wrong::Nobody => write!(f, "nobody is there to do it"),
            Wrong::NoOwner => write!(f, "a variable of nobody"),
            Wrong::NamelessVariable => write!(f, "a variable without a name"),
            Wrong::NobodyFor(block) => write!(f, "{} for nobody", block.name()),
            Wrong::NoRoomFor(block) => write!(f, "{} without a room", block.name()),
            Wrong::NoDirection(number) => write!(f, "{number} is no direction"),
            Wrong::NoDoor(number) => write!(f, "nothing leads into direction {number}"),
            Wrong::UnknownFlags(name) => write!(f, "there are no flags {}", text(name)),
            Wrong::UnknownFlagNumber(number) => write!(f, "there are no flags {number}"),
            Wrong::TooMuchOrLittle { what, asked, gets } => {
                write!(f, "they cannot have {asked} {what}, so they have {gets}")
            }
            Wrong::NoHome(number) => write!(f, "no room can have the number {number}"),
            Wrong::OwnedFlag(name) => write!(f, "the flag {name} stays as it is"),
            Wrong::Fixed => write!(f, "this cannot be set"),
            Wrong::UnknownTime => write!(f, "only Hour, Day, Month and Year are known"),
            Wrong::OnAPlayer => write!(f, "a player keeps their name"),
            Wrong::NegativeLength => write!(f, "a negative length"),
            Wrong::NegativePart => write!(f, "a negative place or length"),
            Wrong::BeyondTheEnd => write!(f, "beyond the end of the text"),
            Wrong::TooManyRounds => write!(f, "a While does not end"),
            Wrong::TooManySteps => write!(f, "the program does not end"),
            Wrong::TooDeep => write!(f, "too many programs run inside each other"),
            Wrong::TooManyLevels => write!(f, "too many parts are inside each other"),
        }
    }
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Mismatch::NoSum(a, b) => write!(f, "{a:?} and {b:?} cannot be added"),
            Mismatch::NotComparable(a, b) => write!(f, "{a:?} and {b:?} cannot be compared"),
            Mismatch::NoNumbers(a, b) => write!(f, "{a:?} and {b:?} are not two numbers"),
            Mismatch::DividedByZero => write!(f, "a division by 0"),
            Mismatch::UnknownOperator(name) => {
                write!(
                    f,
                    "there is no operator \"{}\"",
                    String::from_utf8_lossy(name)
                )
            }
            Mismatch::NoValueYet => write!(f, "the variable has no value yet"),
        }
    }
}
