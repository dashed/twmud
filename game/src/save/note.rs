//! What a reader of a save has to say besides what the save says.
//!
//! Nothing here has any of the values of a save, only where they are.

use std::fmt;

/// Where something is in a save: where it begins, and not where it was found out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    /// In bytes from the beginning of the file.
    pub offset: usize,
    pub section: Section,
    /// Which item or alias, counted from 0.
    pub nth: Option<usize>,
    /// The name that it has in the [`record`](super::record): the innermost that has one.
    pub field: &'static str,
}

impl At {
    pub(super) fn start(section: Section, offset: usize) -> At {
        At {
            offset,
            section,
            nth: None,
            field: "",
        }
    }

    /// One of the five numbers of the header.
    pub(super) fn header(field: &'static str) -> At {
        let numbers = ["magic", "version", "character", "items", "aliases"];
        let before = numbers.iter().take_while(|number| **number != field);
        At {
            field,
            ..At::start(Section::Header, 4 * before.count())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// The first 20 bytes: what the file is, and where the others are.
    Header,
    Character,
    Items,
    Aliases,
}

/// Why a save cannot be read. The file has nothing usable then, as far as the server knows: whoever
/// asked for the character must not write over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damage {
    pub at: At,
    pub problem: Problem,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The first four bytes are not those of a save.
    NotASave,
    /// It is a save of another version: see the [module](super) about them.
    Version(i32),
    /// The file ends in this field, or before it.
    Ends,
    /// There are less than none of something, or it is somewhere before the file.
    BelowNone(i32),
    /// The file has more than [`LONGEST`](super::LONGEST) bytes.
    TooLong,
}

/// Something that was read, but is not kept as the file has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub at: At,
    pub change: Change,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The byte after the tongues is not 0. That is so in saves of the first servers, and means
    /// nothing.
    NoTongue,
    /// The file has another number of tongues. One that it does not have is not spoken.
    Tongues { count: usize },
    /// So many bytes at the end of a text are lost: they come after a byte 0, or after the most
    /// that a text can have.
    TextCut { lost: usize },
    /// There were so many more of something than the game can have. They are lost.
    LeftOut { count: usize },
    /// The item was worn somewhere where nothing can be worn. If it is in nothing, it is carried.
    NoSlot { position: i16 },
    /// The item was in something that does not come before it. It is carried.
    NoHolder,
    /// The word or the line of an alias was empty. It is no alias.
    NoAlias,
    /// What can only be yes or no was another number than 1. It is a yes, as for the C++ server.
    OddYes { byte: u8 },
    /// So many bytes belong to nothing that the file has. They are lost.
    NotRead { bytes: usize },
    /// Nothing is lost, but no server writes it like this: from here on, the bytes of this save
    /// will be others when it is written again. It is not said beside other notes.
    Unusual,
}

impl fmt::Display for Section {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Section::Header => "header",
            Section::Character => "character",
            Section::Items => "items",
            Section::Aliases => "aliases",
        })
    }
}

impl fmt::Display for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "byte {}, {}", self.offset, self.section)?;
        if let Some(nth) = self.nth {
            write!(f, " {}", nth + 1)?;
        }
        if !self.field.is_empty() {
            write!(f, ", {}", self.field)?;
        }
        Ok(())
    }
}

impl fmt::Display for Damage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.at)?;
        match self.problem {
            Problem::NotASave => f.write_str("this is not a save"),
            Problem::Version(version) => write!(f, "a save of version {version}"),
            Problem::Ends => f.write_str("the file ends here"),
            Problem::BelowNone(number) => write!(f, "{number} is less than none"),
            Problem::TooLong => f.write_str("the file is too long for a save"),
        }
    }
}

impl std::error::Error for Damage {}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.at)?;
        match self.change {
            Change::NoTongue => f.write_str("a byte that is no tongue"),
            Change::Tongues { count } => write!(f, "{count} tongues"),
            Change::TextCut { lost } => write!(f, "{lost} bytes of the text are lost"),
            Change::LeftOut { count } => write!(f, "{count} more than there can be are lost"),
            Change::NoSlot { position } => write!(f, "worn at {position}, where nothing can be"),
            Change::NoHolder => f.write_str("in an item that is not there, so carried"),
            Change::NoAlias => f.write_str("an alias without a word or a line"),
            Change::OddYes { byte } => write!(f, "{byte} for a yes"),
            Change::NotRead { bytes } => write!(f, "{bytes} bytes that belong to nothing"),
            Change::Unusual => f.write_str("no server writes it like this"),
        }
    }
}
