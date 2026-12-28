//! What is wrong with the files of the world: an error, for what cannot be read, and a note, for
//! what can be read and is odd.

use std::fmt;

use super::super::number::{Direction, ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use super::super::text::Text;

/// A place in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub file: String,
    /// Counted from 1.
    pub line: usize,
    /// What is described there, if that is known already.
    pub record: Option<Record>,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.file, self.line)?;
        match self.record {
            Some(record) => write!(f, ", {record}"),
            None => Ok(()),
        }
    }
}

/// What a part of a file describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Record {
    Room(RoomNumber),
    Monster(MonsterNumber),
    Item(ItemNumber),
    Zone(ZoneNumber),
    /// Counted from 0.
    Shop(usize),
    /// By the number of its command.
    Social(i32),
    /// Counted from 0. If a file is damaged the god reads the level, too.
    Pose {
        which: usize,
        level: i32,
    },
    /// By the number of the attack.
    Blow(i32),
    /// What the help says about a zone, by its number in that file.
    Guide(i32),
}

impl fmt::Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Record::Room(number) => write!(f, "room {number}"),
            Record::Monster(number) => write!(f, "monster {number}"),
            Record::Item(number) => write!(f, "item {number}"),
            Record::Zone(number) => write!(f, "zone {number}"),
            Record::Shop(which) => write!(f, "shop {which}"),
            Record::Social(command) => write!(f, "social {command}"),
            Record::Pose { which, .. } => write!(f, "pose {which}"),
            Record::Blow(attack) => write!(f, "blow {attack}"),
            Record::Guide(number) => write!(f, "the help on zone {number}"),
        }
    }
}

/// Why there is no world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadError {
    pub place: Place,
    pub problem: Problem,
}

impl std::error::Error for LoadError {}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.place, self.problem)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The file was not handed in.
    NoFile,
    /// The C++ server ends every line there.
    ZeroByte,
    /// The file ends inside of this.
    EndsIn(&'static str),
    /// Something else is where this number should be.
    NoNumber(&'static str),
    /// Something else is where this should be.
    Expected(&'static str),
    /// The text does not end within as many bytes as the server has room for.
    TextTooLong(usize),
    /// The server has no room for more of these.
    TooMany(usize),
    /// Nothing can have this number.
    Impossible(&'static str, i64),
    /// The room is behind the last room of the last zone.
    OutsideOfAnyZone,
    /// The record goes on where the next one begins.
    RunsIntoTheNext,
    /// A `%` in what a keeper says is no place for the name of the customer, or for a price behind
    /// that where there is one.
    NoSuchPlace,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NoFile => write!(f, "there is no such file"),
            Problem::ZeroByte => write!(f, "a zero byte"),
            Problem::EndsIn(what) => write!(f, "the file ends in {what}"),
            Problem::NoNumber(what) => write!(f, "no number for {what}"),
            Problem::Expected(what) => write!(f, "{what} should be here"),
            Problem::TextTooLong(most) => write!(f, "a text of more than {most} bytes"),
            Problem::TooMany(most) => write!(f, "more than {most} of them"),
            Problem::Impossible(what, number) => write!(f, "{what} cannot be {number}"),
            Problem::OutsideOfAnyZone => write!(f, "it is behind the last zone"),
            Problem::RunsIntoTheNext => write!(f, "it goes on where the next one begins"),
            Problem::NoSuchPlace => write!(f, "a % that is no place for a name or a price"),
        }
    }
}

/// What the server makes something of, and a builder should look at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub place: Place,
    pub oddity: Oddity,
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.place, self.oddity)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Oddity {
    /// A number that names nothing. It stays as it is.
    Dangling(Reference, Target),
    /// So many bytes of a text are not UTF-8. They stay as they are.
    NotUtf8(usize),
    /// A longer text than the server has room for: it leaves out the rest.
    TextCutOff,
    /// A number of more bits than the server has for it: it keeps the lower ones.
    TooBig {
        what: &'static str,
        written: i64,
        kept: i64,
    },
    /// A line that says nothing to the server.
    Skipped(Text),
    /// Described before with the same number: the server knows only the last.
    Again,
    /// The server looks a number up by halving the list, and does not find this one, because the
    /// list is not in order.
    NeverFound,
    /// The zone ends before the one in front of it does, so it has no rooms.
    NoRooms,
    /// An exit in the same direction as one before, which is lost.
    ExitAgain(Direction),
    /// More effects than an item can have: the server leaves this one out.
    EffectLeftOut,
    /// A ranged weapon that could be wielded or held: the server takes that away.
    RangedInHand,
    /// A sex that does not exist: the server makes it neutral.
    SexMended(i64),
    /// The shop ends in front of the number for its gold: it has none.
    NoGold,
    /// A social without a position: the server keeps that of the one before.
    PositionOfTheLast(i32),
    /// The list of the old programs ends with a new line, and the server then takes its last entry
    /// once more.
    LastEntryTwice,
    /// There is no such file for a program.
    NoProgram(String),
    /// The server reads the file with a program only up to here.
    ProgramBreaksOff(&'static str),
    /// It leaves out this line that includes a file or defines a constant.
    DirectiveLeftOut(&'static str),
    /// A text is missing in the help on a zone. The last one is what the next begins with.
    TakenFromTheNext,
}

/// Which number names nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reference {
    Exit(Direction),
    /// The key to a door.
    Key(Direction),
    /// The key to a container.
    ContainerKey,
    Teleport,
    /// What a command of a zone is about, by its letter in the file.
    Command(u8),
    ShopSells,
    ShopKeeper,
    ShopRoom,
    /// Who or what has a program.
    Program,
}

/// What it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Room(RoomNumber),
    Monster(MonsterNumber),
    Item(ItemNumber),
    /// The zone in which this room is.
    ZoneOf(RoomNumber),
}

impl fmt::Display for Oddity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Oddity::Dangling(reference, target) => {
                write!(f, "{reference} is {target}, which does not exist")
            }
            Oddity::NotUtf8(bytes) => write!(f, "{bytes} bytes are not UTF-8"),
            Oddity::TextCutOff => write!(f, "the text is too long and was cut off"),
            Oddity::TooBig {
                what,
                written,
                kept,
            } => write!(f, "{what} is {written}, of which {kept} is kept"),
            Oddity::Skipped(line) => write!(f, "skipped: {line}"),
            Oddity::Again => write!(f, "described before, and that is lost"),
            Oddity::NeverFound => write!(f, "never found, as the file is not in order"),
            Oddity::NoRooms => write!(f, "it has no rooms, as the zone before ends later"),
            Oddity::ExitAgain(direction) => write!(f, "another exit {direction:?}"),
            Oddity::EffectLeftOut => write!(f, "an effect too many was left out"),
            Oddity::RangedInHand => {
                write!(f, "a ranged weapon that can be wielded or held no more")
            }
            Oddity::SexMended(number) => write!(f, "sex {number} was made neutral"),
            Oddity::NoGold => write!(f, "nothing says how much gold it has"),
            Oddity::PositionOfTheLast(position) => {
                write!(
                    f,
                    "it has no position, and gets {position} from the one before"
                )
            }
            Oddity::LastEntryTwice => write!(f, "the last entry counts twice"),
            Oddity::NoProgram(file) => write!(f, "there is no program {file}"),
            Oddity::ProgramBreaksOff(why) => write!(f, "the rest is not read: {why}"),
            Oddity::DirectiveLeftOut(why) => write!(f, "the line is left out: {why}"),
            Oddity::TakenFromTheNext => {
                write!(
                    f,
                    "a text is missing, and the next entry begins with the last"
                )
            }
        }
    }
}

impl fmt::Display for Reference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reference::Exit(direction) => write!(f, "the exit {direction:?}"),
            Reference::Key(direction) => write!(f, "the key of the exit {direction:?}"),
            Reference::ContainerKey => write!(f, "the key"),
            Reference::Teleport => write!(f, "the target of the teleport"),
            Reference::Command(letter) => write!(f, "in a command {}", letter.escape_ascii()),
            Reference::ShopSells => write!(f, "what it sells"),
            Reference::ShopKeeper => write!(f, "who keeps it"),
            Reference::ShopRoom => write!(f, "where it is"),
            Reference::Program => write!(f, "who has the program"),
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Target::Room(number) => write!(f, "room {number}"),
            Target::Monster(number) => write!(f, "monster {number}"),
            Target::Item(number) => write!(f, "item {number}"),
            Target::ZoneOf(number) => write!(f, "the zone of room {number}"),
        }
    }
}
