//! What players and gods write down for whoever looks after the game, in the land of
//! [`telling`](crate::telling) on the side of `game`. The driver writes into the folder that it was told of
//! last, as for the boards.

use game::notes::{End, Line, Note, Notes};

use crate::telling::Ours;

#[derive(Default)]
pub struct Notebook {
    /// Nobody can write into the file of these.
    pub is_closed: Option<Note>,
    files: Vec<(Note, Vec<u8>)>,
}

impl Notebook {
    /// All that the file has.
    pub fn file(&self, note: Note) -> &[u8] {
        let file = self.files.iter().find(|(kind, _)| *kind == note);
        file.map_or(&[], |(_, file)| file)
    }

    pub fn file_mut(&mut self, note: Note) -> &mut Vec<u8> {
        let at = self.files.iter().position(|(kind, _)| *kind == note);
        let at = at.unwrap_or_else(|| {
            self.files.push((note, Vec::new()));
            self.files.len() - 1
        });
        &mut self.files[at].1
    }
}

impl Notes for Ours<'_> {
    fn note_down(&mut self, note: Note, line: &Line) -> bool {
        if self.notebook.is_closed == Some(note) {
            return false;
        }
        let file = self.notebook.file_mut(note);
        let line = line.behind(file.len() as u64);
        line.map(|line| file.extend(line)).is_ok()
    }

    fn last_notes(&mut self, note: Note) -> End {
        let file = self.notebook.file(note);
        let before = file.len().saturating_sub(End::MOST);
        End {
            bytes: file[before..].to_vec(),
            has_more: before > 0,
        }
    }
}
