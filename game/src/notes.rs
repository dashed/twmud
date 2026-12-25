//! What players write down for whoever looks after the game: `do_bug`, `do_idea` and `do_typo` in
//! act.other.c.

use crate::commands::without_space;
use crate::find::unseen::real_names;
use crate::telling::{Stage, Telling};
use crate::world::live::{CharacterId, Kind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    Bug,
    Idea,
    Typo,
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
        }
    }
}

/// Whoever can keep them.
pub trait Notes: Stage {
    /// The line comes behind all others in the file. False if it cannot.
    fn note_down(&mut self, note: Note, line: &[u8]) -> bool;
}

/// Somebody types `bug`, `idea` or `typo` and this behind it.
pub fn note(game: &mut impl Notes, who: CharacterId, argument: &[u8], note: Note) {
    let texts = note.texts();
    let world = game.world();
    let is_player = match note {
        // Whoever has the shape of a monster has no ideas.
        Note::Idea => world
            .character(who)
            .is_some_and(|is| is.kind() == Kind::Player),
        Note::Bug | Note::Typo => world.player_of(who).is_some(),
    };
    let words = without_space(argument);
    if !is_player {
        return game.tell(who, texts.to_monsters);
    }
    if words.is_empty() {
        return game.tell(who, texts.to_nothing);
    }
    let room = world.room_of(who).and_then(|room| world.room(room));
    let room = room.map_or(-1, |room| room.number().0);
    let place = match note {
        Note::Idea => String::new(),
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
    let is_kept = game.note_down(note, &line);
    let answer = if is_kept {
        texts.thanks
    } else {
        texts.not_kept
    };
    game.tell(who, answer);
}
