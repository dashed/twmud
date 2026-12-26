//! A save takes the place of the last one of the same player.

use std::fmt;

use rules::install::{Disk, Failed, install};

use super::{TooLong, Writable};

/// The name of the file of a player: small letters and nothing else, so it leads to no other folder.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileName(String);

impl FileName {
    /// The longest name that somebody can choose.
    pub const LONGEST: usize = 16;

    /// Of the character with this name.
    pub fn of(name: &[u8]) -> Option<FileName> {
        let letters = !name.is_empty() && name.iter().all(u8::is_ascii_alphabetic);
        let small = |letter: &u8| char::from(letter.to_ascii_lowercase());
        (letters && name.len() <= FileName::LONGEST)
            .then(|| FileName(name.iter().map(small).collect()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The folder that the file is in.
    pub fn letter(&self) -> &str {
        &self.0[..1]
    }
}

impl fmt::Debug for FileName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// This player's save is the [`ToWrite`](crate::player::ToWrite) that was installed, and stays so when
/// the server is killed or the machine loses power. Nobody takes a player out of the world without one,
/// since the save is all that is left of them then: see [`extract_saved`](crate::world::live::World::extract_saved). Nobody
/// else can make one:
///
/// ```compile_fail,E0451
/// # let name = game::save::FileName::of(b"Ann").unwrap();
/// let installed = game::save::Installed { of: name };
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Installed {
    of: FileName,
}

impl Installed {
    pub fn of(&self) -> &FileName {
        &self.of
    }
}

/// What a login finds after a save for which there is no [`Installed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InFile {
    /// The save that was there before.
    Last,
    /// The new one. A loss of power can still bring the last one back.
    This,
    /// One of the two, but nobody can read it. For the world it is the last one.
    Unknown,
}

impl InFile {
    /// Whether whatever was new in that save is in the file.
    pub fn has_it(self) -> bool {
        match self {
            InFile::This => true,
            InFile::Last | InFile::Unknown => false,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Why<E> {
    /// The name in the save is none that a file can have.
    Name,
    TooLong,
    Disk(Failed<E>),
}

impl Writable {
    /// See [`ToWrite::install`](crate::player::ToWrite::install), without which nobody gets here.
    pub(crate) fn install<D: Disk>(
        &self,
        files: impl FnOnce(&FileName) -> D,
    ) -> Result<Installed, Why<D::Error>> {
        let name = self.save().character.names.name.as_bytes();
        let of = FileName::of(name).ok_or(Why::Name)?;
        let bytes = self.to_bytes().map_err(|TooLong| Why::TooLong)?;
        install(&mut files(&of), &bytes).map_err(Why::Disk)?;
        Ok(Installed { of })
    }
}
