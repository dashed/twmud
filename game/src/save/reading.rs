//! A save as it was read.

use super::{Damage, Note, Save, Section};

/// A save as it was read, and what of the file is not in it.
#[derive(Debug, PartialEq)]
#[must_use = "the notes say what is lost if this save is written again"]
pub struct Reading {
    pub(super) save: Save,
    pub(super) notes: Vec<Note>,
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
    Ok(Reading { save, notes })
}

/// Whether the file says who the player is, also when nobody can read what they have: `LoadChar` for
/// `READ_PLAYER`.
pub fn is_of_a_player(file: &[u8]) -> bool {
    // The part of the character is read first.
    let is_behind = |damage: Damage| matches!(damage.at.section, Section::Items | Section::Aliases);
    read(file).map_or_else(is_behind, |_| true)
}
