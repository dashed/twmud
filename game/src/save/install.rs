//! A save takes the place of the last one of the same player.

use rules::install::{Disk, Failed, install};

use super::{TooLong, Writable};

/// A text view constructed once from the same key that recovery uses.
#[derive(Clone, PartialEq, Eq)]
pub struct FileName {
    key: rules::name::FileName,
    text: String,
}

fn letters(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

impl FileName {
    pub const LONGEST: usize = rules::name::FileName::LONGEST;

    pub fn of(name: &[u8]) -> Option<Self> {
        let key = rules::name::FileName::of(name)?;
        Some(Self {
            key,
            text: letters(key.as_bytes()),
        })
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn letter(&self) -> &str {
        &self.text[..self.key.letter().len()]
    }

    pub fn mail(&self) -> String {
        let mut path = [0; rules::name::FileName::MAIL_LENGTH];
        letters(self.key.mailbox(&mut path))
    }
}

impl std::ops::Deref for FileName {
    type Target = rules::name::FileName;

    fn deref(&self) -> &Self::Target {
        &self.key
    }
}

impl std::fmt::Debug for FileName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self.as_str(), f)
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
    /// A different or still unresolved transfer holds these items.
    Pending,
    /// These generations cannot be reconciled by writing a newer file.
    /// The last confirmed owner remains authoritative across restart.
    DeathNeedsRecovery,
    /// Neither primary changed.
    Refused(E),
    /// A durable receipt now decides the owner before the next start.
    Interrupted(E),
}

pub(crate) enum Route<D> {
    Ordinary(D),
    Together(Confirmed),
}

/// Only the transfer writer may confirm the second route. The installer
/// checks the exact key before counting this save as installed.
pub(crate) struct Confirmed(FileName);

impl<D> Route<D> {
    pub(crate) fn written_together(name: &FileName) -> Self {
        Self::Together(Confirmed(name.clone()))
    }
}

impl Writable {
    /// The validated name and all ordinary file bytes, before publication.
    pub(crate) fn image<E>(&self) -> Result<(FileName, Vec<u8>), Why<E>> {
        let name = self.save().character.names.name.as_bytes();
        let of = FileName::of(name).ok_or(Why::Name)?;
        let bytes = self.to_bytes().map_err(|TooLong| Why::TooLong)?;
        Ok((of, bytes))
    }

    /// See [`ToWrite::install`](crate::player::ToWrite::install), without which nobody gets here.
    pub(crate) fn install<D: Disk>(
        &self,
        files: impl FnOnce(&FileName, &[u8]) -> Result<Route<D>, Why<D::Error>>,
    ) -> Result<Installed, Why<D::Error>> {
        let (of, bytes) = self.image::<D::Error>()?;
        match files(&of, &bytes)? {
            Route::Ordinary(mut disk) => {
                let _ = install(&mut disk, &bytes).map_err(Why::Disk)?;
            }
            Route::Together(confirmed) if confirmed.0 == of => {}
            Route::Together(_) => return Err(Why::Pending),
        }
        Ok(Installed { of })
    }
}
