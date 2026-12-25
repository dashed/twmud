//! What players write down for whoever looks after the game, in the land of [`telling`](crate::telling) on the
//! side of `game`. The driver writes into the folder that it was told of last, as for the boards.

use game::notes::{Note, Notes};

use crate::telling::Ours;

#[derive(Default)]
pub struct Notebook {
    /// Nobody can write into the file of these.
    pub is_closed: Option<Note>,
    written: Vec<(Note, Vec<u8>)>,
}

impl Notebook {
    /// All that the file has.
    pub fn file(&self, note: Note) -> Vec<u8> {
        let of_it = self.written.iter().filter(|(kind, _)| *kind == note);
        of_it.flat_map(|(_, line)| line.clone()).collect()
    }
}

impl Notes for Ours<'_> {
    fn note_down(&mut self, note: Note, line: &[u8]) -> bool {
        let is_open = self.notebook.is_closed != Some(note);
        if is_open {
            self.notebook.written.push((note, line.to_vec()));
        }
        is_open
    }
}
