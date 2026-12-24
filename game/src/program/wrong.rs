//! What can be wrong with a program.

use std::fmt;

use super::builtin::{Block, Builtin};
use super::value::Mismatch;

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

/// What is wrong with a line of the newer language, found when the script is read.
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
            Wrong::NoConstant(value) => write!(f, "this is no constant: {}", text(value)),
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
        }
    }
}
