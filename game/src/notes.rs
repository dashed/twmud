//! What players and gods write down for whoever looks after the game: `do_bug`, `do_idea` and `do_typo` in
//! act.other.c, and `do_wizrep` and `do_viewfile` in act.wizard.c.
//!
//! These files only grow, as they are for somebody to read, and nobody but them takes anything out. So a file
//! that has [`MOST`] takes no more. A [`Line`] shows itself only to whoever says how much is there, and only
//! if it fits:
//!
//! ```compile_fail,E0616
//! fn bytes(line: game::notes::Line) -> Vec<u8> {
//!     line.0
//! }
//! ```

use crate::commands::whole;
use crate::find::unseen::real_names;
use crate::reading;
use crate::telling::{Pages, Stage, Telling};
use crate::world::live::{CharacterId, Kind};
use crate::world::template::Writings;
use crate::world::trust::LORD;

/// The most bytes that one of these files may have: `MOST_NOTES`.
pub const MOST: u64 = 1024 * 1024;

/// A report on reads of saves or on actions in the game. Like the notes it takes whole lines.
pub(crate) const MOST_RECORDED: u64 = 256 * 1024 * 1024;

/// The most bytes of one that anybody is shown at once: `bigbuf` in act.wizard.c, without its last 0.
const SHOWN: usize = 31_999;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    Bug,
    Idea,
    Typo,
    /// What one god has for the others.
    Report,
}

/// What they read.
struct Texts {
    to_monsters: &'static str,
    to_nothing: &'static str,
    not_kept: &'static str,
    thanks: &'static str,
}

impl Note {
    /// The file that has all of them.
    pub fn file(self) -> &'static str {
        match self {
            Note::Bug => "bugs",
            Note::Idea => "ideas",
            Note::Typo => "typos",
            Note::Report => "wizreport",
        }
    }

    fn texts(self) -> Texts {
        match self {
            Note::Bug => Texts {
                to_monsters: "You are a monster! Bug off!\n\r",
                to_nothing: "Pardon?\n\r",
                not_kept: "Could not open the bug-file.\n\r",
                thanks: "Ok.\n\r",
            },
            Note::Idea => Texts {
                to_monsters: "Monsters can't have ideas - Go away.\n\r",
                to_nothing: "That doesn't sound like a good idea to me.. Sorry.\n\r",
                not_kept: "Could not open the idea-file.\n\r",
                thanks: "Ok. Thanks.\n\r",
            },
            Note::Typo => Texts {
                to_monsters: "Monsters can't spell - leave me alone.\n\r",
                to_nothing: "I beg your pardon?\n\r",
                not_kept: "Could not open the typo-file.\n\r",
                thanks: "Ok. thanks.\n\r",
            },
            Note::Report => Texts {
                to_monsters: "You are a monster! Bug off!\n\r",
                to_nothing: "Pardon?\n\r",
                not_kept: "Could not open the wiz-report-file.\n\r",
                thanks: "Ok.\n\r",
            },
        }
    }
}

/// A line for one of these files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line(Vec<u8>);

/// There is no room for it in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

impl Line {
    /// What goes to the end of a file that has so many bytes.
    pub fn behind(&self, bytes: u64) -> Result<&[u8], Full> {
        match fits(MOST, bytes, self.0.len()) {
            true => Ok(&self.0),
            false => Err(Full),
        }
    }
}

pub(crate) fn fits(most: u64, bytes: u64, more: usize) -> bool {
    let left = most.checked_sub(bytes);
    left.is_some_and(|left| more as u64 <= left)
}

/// The end of one of these files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct End {
    /// No more than [`End::MOST`].
    pub bytes: Vec<u8>,
    /// The file has more in front of that.
    pub has_more: bool,
}

impl End {
    /// So many bytes have all that can be shown.
    pub const MOST: usize = SHOWN + 1;

    /// Its last lines with a `\r` behind each, as many as there is room for: `last_notes` in util_str.c.
    fn shown(&self) -> Vec<u8> {
        const OLDER: &[u8] = b"[Older ones are left out.]\n\r";
        let mut lines: Vec<_> = self.bytes.split_inclusive(|byte| *byte == b'\n').collect();
        let takes = |line: &&[u8]| line.len() + 1;
        let is_all = !self.has_more && lines.iter().map(takes).sum::<usize>() <= SHOWN;
        let mut text = Vec::new();
        if !is_all {
            text.extend(OLDER);
            // With more in front, the first of them can be the end of a line. There is never room for that one.
            let mut left = SHOWN - OLDER.len();
            let has_room = |line: &&&[u8]| {
                let room = left.checked_sub(takes(line));
                left = room.unwrap_or(0);
                room.is_some()
            };
            let count = lines.iter().rev().take_while(has_room).count();
            lines.drain(..lines.len() - count);
        }
        for line in lines {
            text.extend(line);
            text.push(b'\r');
        }
        text
    }
}

/// Whoever can keep them.
pub trait Notes: Stage {
    /// The line comes behind all others in the file. False if it cannot.
    fn note_down(&mut self, note: Note, line: &Line) -> bool;
    /// Nothing if the file cannot be read.
    fn last_notes(&mut self, note: Note) -> End;
}

/// Somebody types `bug`, `idea`, `typo` or `wizrep` and this behind it.
pub fn note(game: &mut impl Notes, who: CharacterId, argument: &[u8], note: Note) {
    let texts = note.texts();
    let world = game.world();
    let is_player = match note {
        // Whoever has the shape of a monster has no ideas.
        Note::Idea => world
            .character(who)
            .is_some_and(|is| is.kind() == Kind::Player),
        Note::Bug | Note::Typo | Note::Report => world.player_of(who).is_some(),
    };
    let words = whole(argument);
    if !is_player {
        return game.tell(who, texts.to_monsters);
    }
    if words.is_empty() {
        return game.tell(who, texts.to_nothing);
    }
    let room = world.room_of(who).and_then(|room| world.room(room));
    let room = room.map_or(-1, |room| room.number().0);
    let place = match note {
        Note::Idea | Note::Report => String::new(),
        Note::Bug | Note::Typo => format!("[{room}]"),
    };
    let line = [
        real_names(world, who),
        place.as_bytes(),
        b": ",
        words,
        b"\n",
    ]
    .concat();
    let is_kept = game.note_down(note, &Line(line));
    let answer = if is_kept {
        texts.thanks
    } else {
        texts.not_kept
    };
    game.tell(who, answer);
}

/// Somebody types `viewfile` and this behind it.
pub fn view(
    game: &mut (impl Notes + Pages),
    who: CharacterId,
    argument: &[u8],
    writings: &Writings,
) {
    let sees_all = game.world().rank(who).trust >= LORD;
    let note = match whole(argument) {
        b"bug" => Note::Bug,
        b"idea" => Note::Idea,
        b"typo" => Note::Typo,
        b"wizreport" if sees_all => Note::Report,
        b"wizreport" => return game.tell(who, "You cannot look at that file!\n\r"),
        b"motd" => return reading::read(game, who, &writings.today),
        b"imotd" => return reading::read(game, who, &writings.today_for_gods),
        b"twstory" => return reading::read(game, who, &writings.story),
        _ => {
            game.tell(
                who,
                "Usage:  viewfile [bug | typo | idea | motd | imotd | twstory",
            );
            let end = if sees_all {
                " | wizreport ].\n\r"
            } else {
                " ].\n\r"
            };
            return game.tell(who, end);
        }
    };
    let text = game.last_notes(note).shown();
    game.page(who, &text);
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Whatever a file has, it has no more than it may once a line is behind that, and a line is refused for
    /// nothing else.
    #[kani::proof]
    fn no_file_grows_over_its_bound() {
        let (bytes, more): (u64, usize) = (kani::any(), kani::any());
        let sum = u128::from(bytes) + more as u128;
        let most: u64 = kani::any();
        kani::cover!(
            fits(most, bytes, more) && sum == u128::from(most),
            "it is full now"
        );
        kani::cover!(
            !fits(most, bytes, more) && bytes > most,
            "it was longer before"
        );
        assert!(fits(most, bytes, more) == (sum <= u128::from(most)));
    }
}
