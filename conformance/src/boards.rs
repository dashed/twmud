//! Boards on the side of `game`, with their files in memory.

use std::collections::{BTreeMap, BTreeSet};

use game::boards::{self, BoardNumber, Boarding, Boards, Draft, NotSaved, Shelf};
use game::commands::CommandNumber;
use game::telling::Telling;
use game::world::live::CharacterId;
use rules::install::Disk;

use crate::telling::{self, Event};
use crate::world::NOW;

/// Files by their names. While the disk is full, there is no room for a new one, but one that is there
/// can get another name.
#[derive(Clone, Debug, Default)]
pub struct Files {
    pub all: BTreeMap<String, Vec<u8>>,
    pub is_full: bool,
    /// These are there, and nobody can read them.
    pub unreadable: BTreeSet<String>,
    pub log: Vec<String>,
}

pub fn name_of(board: BoardNumber) -> String {
    format!("{board}.messages")
}

/// A new file, which is not among the others yet.
pub struct New<'a> {
    files: &'a mut Files,
    name: String,
    new: Vec<u8>,
}

const FULL: &str = "No space left on device";

impl Disk for New<'_> {
    type Error = &'static str;

    fn create(&mut self) -> Result<(), &'static str> {
        if self.files.is_full {
            Err(FULL)
        } else {
            Ok(())
        }
    }

    fn write(&mut self, save: &[u8]) -> Result<(), &'static str> {
        self.new = save.to_vec();
        Ok(())
    }

    fn flush(&mut self) -> Result<(), &'static str> {
        Ok(())
    }

    fn swap(&mut self) -> Result<(), &'static str> {
        let (name, new) = (self.name.clone(), self.new.clone());
        self.files.all.insert(name, new);
        Ok(())
    }

    fn flush_folder(&mut self) -> Result<(), &'static str> {
        Ok(())
    }
}

impl Shelf for Files {
    type Error = &'static str;
    type Disk<'a> = New<'a>;

    fn read(&mut self, board: BoardNumber) -> Result<Option<Vec<u8>>, &'static str> {
        if self.unreadable.contains(&name_of(board)) {
            return Err("Too many levels of symbolic links");
        }
        Ok(self.all.get(&name_of(board)).cloned())
    }

    fn also_call(&mut self, board: BoardNumber, behind: &str) -> Result<bool, &'static str> {
        let other = name_of(board) + behind;
        let is_new = !self.all.contains_key(&other);
        if is_new {
            let file = self.all.get(&name_of(board)).ok_or("No such file")?;
            self.all.insert(other, file.clone());
        }
        Ok(is_new)
    }

    fn disk(&mut self, board: BoardNumber) -> New<'_> {
        New {
            files: self,
            name: name_of(board),
            new: Vec::new(),
        }
    }

    fn log(&mut self, line: &str) {
        self.log.push(line.to_owned());
    }
}

/// The boards of the land of [`telling`](crate::telling), and who writes on them.
#[derive(Default)]
pub struct Ours {
    pub boards: Boards,
    pub files: Files,
    drafts: BTreeMap<usize, Draft>,
}

impl Ours {
    pub fn writes(&self, who: usize) -> bool {
        self.drafts.contains_key(&who)
    }

    /// Who writes on a board.
    pub fn writers(&self) -> Vec<usize> {
        self.drafts.keys().copied().collect()
    }
}

impl telling::Ours<'_> {
    /// As [`Server::at_board`](telling::Server::at_board).
    pub fn at_board(&mut self, who: usize, command: CommandNumber, argument: &[u8]) -> Vec<Event> {
        let who = self.land.characters[who];
        if boards::hears(self, who, command, argument) {
            self.events.push(Event::Takes);
        }
        self.happened()
    }

    /// As [`Server::posts`](telling::Server::posts).
    pub fn posts(&mut self, who: usize, text: &[u8]) -> Vec<Event> {
        let draft = self.boards.drafts.remove(&who).expect("they write");
        self.ends(who, draft, text);
        self.happened()
    }

    fn ends(&mut self, who: usize, draft: Draft, text: &[u8]) {
        let Ours { boards, files, .. } = &mut self.boards;
        if boards.add(draft.ends(text.to_vec()), files) == Err(NotSaved) {
            self.tell(self.land.characters[who], NotSaved::TEXT);
        }
    }
}

impl Boarding for telling::Ours<'_> {
    fn boards(&mut self) -> (&mut Boards, impl Shelf) {
        (&mut self.boards.boards, &mut self.boards.files)
    }

    fn is_written_on(&self, board: BoardNumber) -> bool {
        let mut drafts = self.boards.drafts.values();
        drafts.any(|draft| draft.board() == board)
    }

    fn begins(&mut self, who: CharacterId, draft: Draft) {
        // As `Sessions::write_on_board`, for whoever is made to write while they write.
        let who = self.land.number(who);
        if let Some(last) = self.boards.drafts.insert(who, draft) {
            self.ends(who, last, b"");
        }
    }

    fn clock(&mut self) -> Vec<u8> {
        machine::ctime(NOW.0)
    }
}
