//! From a save to the bytes of its file.

use super::note::Change;
use super::pass::{Part, Pass};
use super::{Header, LONGEST, Save};

/// A save would have more than [`LONGEST`] bytes, and nobody could read it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLong;

/// The bytes of a file of the current version, as `write_player` in db.player.c writes it.
pub(super) fn write(save: &Save) -> Result<Vec<u8>, TooLong> {
    // The way through a save is the same for reading, which changes it.
    let mut save = save.clone();
    let mut to = Writer::default();
    // Where the others are is not known yet.
    Header::default().pass(&mut to)?;
    let character = to.offset();
    save.character.pass(&mut to)?;
    let items = to.offset();
    save.items.pass(&mut to)?;
    let aliases = to.offset();
    save.aliases.pass(&mut to)?;

    let mut header = Writer::default();
    Header::new(character, items, aliases).pass(&mut header)?;
    to.file[..header.file.len()].copy_from_slice(&header.file);
    Ok(to.file)
}

#[derive(Default)]
struct Writer {
    file: Vec<u8>,
}

impl Writer {
    fn offset(&self) -> i32 {
        self.file.len() as i32 // At most LONGEST.
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), TooLong> {
        if bytes.len() > LONGEST - self.file.len() {
            return Err(TooLong);
        }
        self.file.extend_from_slice(bytes);
        Ok(())
    }
}

impl Pass for Writer {
    type Stop = TooLong;
    type Mark = ();

    fn next(&mut self, _: &'static str) {}

    fn nth(&mut self, _: usize) {}

    fn bytes(&mut self, bytes: &mut [u8]) -> Result<(), TooLong> {
        self.add(bytes)
    }

    fn run(&mut self, length: usize, text: &mut Vec<u8>) -> Result<(), TooLong> {
        debug_assert_eq!(length, text.len());
        self.add(text)
    }

    fn here(&self) {}

    fn change(&mut self, (): (), change: Change) {
        unreachable!("a save holds only what can be written: {change:?}");
    }

    fn below_none(&mut self, (): (), count: i32) -> TooLong {
        unreachable!("a save has {count} of something");
    }
}
