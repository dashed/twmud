//! A save as it was read.

use super::{Damage, Digest, Note, Save};

/// A save as it was read, and what of the file is not in it.
#[derive(Debug, PartialEq)]
#[must_use = "the notes say what is lost if this save is written again"]
pub struct Reading {
    pub(super) save: Save,
    pub(super) notes: Vec<Note>,
    pub(super) origin: Digest,
}

impl Reading {
    pub fn save(&self) -> &Save {
        &self.save
    }

    /// In the order in which they were found.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Whether writing the save again gives the same file, byte for byte.
    pub fn is_exact(&self) -> bool {
        self.notes.is_empty()
    }
}

/// Reads what [`savefile::read`] does.
#[expect(clippy::disallowed_methods, reason = "this is the door")]
pub fn read(file: &[u8]) -> Result<Reading, Damage> {
    let (save, notes) = savefile::read(file)?;
    Ok(Reading {
        save,
        notes,
        origin: Digest::of(file),
    })
}

/// No `Reading` can come from these parts.
#[expect(clippy::disallowed_methods, reason = "this is the door")]
pub(crate) fn inspect(file: &[u8], visit: impl FnOnce(savefile::Seen<'_>)) -> Result<(), Damage> {
    savefile::inspect(file, visit)
}
