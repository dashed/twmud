//! What gods write for everybody: the news, and what somebody reads as they come. `do_fedit` and
//! `do_fsave` in act.wizard.c.
//!
//! A god writes one with `fedit`, and nobody reads it before somebody types `fsave`. There is one such
//! text at a time for all gods. While somebody writes it, it is with their connection and nowhere here,
//! as a text for a [board](crate::boards) is. When it ends, however it ends, it is [`Ready`], which
//! always has a text and knows its file.

use std::fmt;

use rules::install::{Disk, install};

use crate::commands::halves;
use crate::telling::{Attention, Stage, Telling};
use crate::world::live::CharacterId;
use crate::world::template::Notice;

/// What a god has written, and is in no file yet. The text is not empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    notice: Notice,
    text: Vec<u8>,
}

impl Ready {
    /// None if nothing was written.
    pub fn of(notice: Notice, text: Vec<u8>) -> Option<Ready> {
        (!text.is_empty()).then_some(Ready { notice, text })
    }
}

/// What `fedit` and `fsave` need besides the world and its players.
pub trait Publishing: Stage {
    type Error: fmt::Display + 'static;

    fn ready(&mut self) -> &mut Option<Ready>;
    /// Whether a god writes one now:
    /// [`Sessions::writes_a_notice`](crate::session::Sessions::writes_a_notice).
    fn is_written(&self) -> bool;
    /// What somebody types from now on is this text.
    fn begins(&mut self, who: CharacterId, notice: Notice);
    /// To put a new file in the place of the old one.
    fn disk(&mut self, notice: Notice) -> impl Disk<Error = Self::Error>;
    /// This is in the file, and what everybody reads from now on.
    fn shows(&mut self, notice: Notice, file: &[u8]);
}

const TAKEN: &str = "Someone is currently writing a message.\n\r";
const HOW: &str = "\
    fedit news:   edit news.\n\r\
    fedit motd:   edit motd.\n\r\
    fedit imotd:  edit imotd.\n\r\
    fedit report: show what's ready to be saved.\n\r";

enum Does {
    Writes(Notice),
    Reports,
    Clears,
}

impl Does {
    /// The beginning of a word is enough.
    fn read(argument: &[u8]) -> Option<Does> {
        let word = halves(argument).0.to_ascii_lowercase();
        let is = |whole: &str| !word.is_empty() && whole.as_bytes().starts_with(&word);
        let notice = Notice::ALL.into_iter().find(|notice| is(notice.file()));
        let writes = notice.map(Does::Writes);
        let reports = || is("report").then_some(Does::Reports);
        writes
            .or_else(reports)
            .or_else(|| is("clear").then_some(Does::Clears))
    }
}

/// Somebody types `fedit` and this behind it: `do_fedit`.
pub fn edits(game: &mut impl Publishing, who: CharacterId, argument: &[u8]) {
    if game.attention(who) == Attention::Away {
        return;
    }
    let Some(does) = Does::read(argument) else {
        return game.tell(who, HOW);
    };
    if game.is_written() {
        return game.tell(who, TAKEN);
    }
    match does {
        Does::Writes(notice) => {
            *game.ready() = None;
            game.begins(who, notice);
            let text = format!(
                "Writing {}. End Message with @, and use fsave to commit your change.\n\r",
                notice.file()
            );
            game.tell(who, &text);
        }
        Does::Reports => match game.ready().clone() {
            Some(Ready { notice, text }) => {
                let head = format!("\n\rFilename: {}\n\r", notice.file());
                game.tell(who, &[head.as_bytes(), &text, b"\n\r"].concat());
            }
            None => game.tell(who, "There is currently nothing written to save.\n\r"),
        },
        Does::Clears => *game.ready() = None,
    }
}

/// Somebody types `fsave`: `do_fsave`. If the file cannot be written, the text waits for the next one.
pub fn saves(game: &mut impl Publishing, who: CharacterId) {
    if game.is_written() {
        return game.tell(who, TAKEN);
    }
    let Some(Ready { notice, text }) = game.ready().clone() else {
        let text = "There is no file to be saved. You need to write some content, using fedit.\n\r";
        return game.tell(who, text);
    };
    let installed = install(&mut game.disk(notice), &text);
    if let Err(failed) = installed {
        let (step, why) = (failed.step, failed.why);
        let line = format!("Can't save {}: {step:?}: {why}", notice.file());
        game.log(line.as_bytes());
        let text = "It could not be saved, and the log says why. You can use fsave again.\n\r";
        return game.tell(who, text);
    }
    game.shows(notice, &text);
    *game.ready() = None;
    let text = format!("{} saved.\n\r", notice.file().to_uppercase());
    game.tell(who, &text);
}
