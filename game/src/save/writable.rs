//! What may go into the file of a player.

use super::{Note, Reading, Save, TooLong, write};

/// A save that may be written over the last one: nothing of that was lost without a word.
///
/// Only this has bytes for a file, and there are two ways to it: a [`Reading`] that is
/// [exact](Reading::exact), and one whose [losses are accepted](Reading::accept_losses). So whoever has
/// read a damaged file cannot write what is left of it without the notes in their hands. And there is
/// no copy of one, which somebody could write later over a newer save.
///
/// ```compile_fail,E0423
/// # let reading = game::save::read(&[]).unwrap();
/// let save = game::save::Writable(reading.save().clone());
/// ```
///
/// ```compile_fail,E0603
/// # let reading = game::save::read(&[]).unwrap();
/// game::save::write::write(reading.save());
/// ```
///
/// ```compile_fail,E0599
/// # let save = game::save::read(&[]).unwrap().exact().unwrap();
/// let another = save.clone();
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Writable(Save);

impl Writable {
    pub fn save(&self) -> &Save {
        &self.0
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Result<Vec<u8>, TooLong> {
        write(&self.0)
    }
}

impl Reading {
    /// The save, if writing it gives the same file again. Else the reading comes back, with its
    /// notes.
    pub fn exact(self) -> Result<Writable, Box<Reading>> {
        if self.is_exact() {
            Ok(Writable(self.save))
        } else {
            Err(Box::new(self))
        }
    }

    /// The save as it was mended, for whoever has decided that the file may go. The notes say what
    /// goes with it: they are for a log, or for whoever has to be asked.
    #[must_use = "the notes say what is lost"]
    pub fn accept_losses(self) -> (Writable, Vec<Note>) {
        (Writable(self.save), self.notes)
    }
}
