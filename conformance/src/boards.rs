//! Boards on the side of `game`, with their files in memory.

use std::collections::BTreeMap;

use game::boards::{self, BoardNumber, Boarding, Boards, Draft, NotSaved, Shelf};
use game::commands::CommandNumber;
use game::telling::Telling;
use game::world::live::CharacterId;

use crate::disk::{Files, New};
use crate::telling::{self, Event};
use crate::world::NOW;

pub fn name_of(board: BoardNumber) -> String {
    format!("{board}.messages")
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
        self.new_file(name_of(board))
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

    /// What they write is with whoever calls this, and nobody writes it any more.
    pub fn takes_from(&mut self, who: usize) -> Draft {
        self.drafts.remove(&who).expect("they write")
    }
}

impl telling::Ours<'_> {
    /// As [`Server::at_board`](telling::Server::at_board).
    pub fn at_board(&mut self, who: usize, command: CommandNumber, argument: &[u8]) -> Vec<Event> {
        let who = self.land.characters[who];
        if boards::hears(self, who, command, argument) {
            self.events.push(Event::Takes);
        }
        // That of the C++ server is not seen here.
        let is_logged = |event: &Event| matches!(event, Event::Log(_));
        let (logged, seen): (Vec<_>, _) = self.happened().into_iter().partition(is_logged);
        let logged = logged.into_iter().map(|line| match line {
            Event::Log(line) => String::from_utf8_lossy(line.as_bytes()).into_owned(),
            other => unreachable!("{other:?} is no line of the log"),
        });
        self.boards.files.log.extend(logged);
        seen
    }

    /// As [`Server::posts`](telling::Server::posts).
    pub fn posts(&mut self, who: usize, text: &[u8]) -> Vec<Event> {
        let draft = self.boards.takes_from(who);
        self.ends(who, draft, text);
        self.happened()
    }

    fn ends(&mut self, who: usize, draft: Draft, text: &[u8]) {
        let Ours { boards, files, .. } = &mut self.boards;
        let added = boards.add(draft.ends(text.to_vec()), files);
        let added = added.report(|line| files.log.push(line));
        if added == Err(NotSaved) {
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
