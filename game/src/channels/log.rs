//! What the server has to say of itself: for the file of its log, for the gods in the game, or for both.
//! `log_msg`, `nolog` and `WriteToImmort` in utility.c, and `do_setlog` in act.wizard.c.
//!
//! An [`Entry`] says what it is about and whom it is for, and [`logs`] brings it there. Which god reads it is
//! one question. Each of them has a switch for each [`Subject`]: [`setlog`].

use std::fmt::Display;

use rules::install::{Failed, Step};

pub use super::entry::{Entry, Gods, LogLine, Subject, Wanted};
use super::{Blocked, Channel};
use crate::commands::{Group, Groups, begins, whole};
use crate::telling::{Attention, Connections, Stage, Telling};
use crate::world::live::{CharacterId, World};
use crate::world::trust::{GRUNT, Trust};

/// What gods read of a file that could not be written, or that may not last: `install_save` in recept.c.
pub fn not_written(file: impl Display, failed: &Failed<impl Display>) -> String {
    let step = match failed.step {
        Step::Create => "create",
        Step::Write => "write",
        Step::Flush => "flush",
        Step::Swap => "rename",
        Step::FlushFolder => "flush the folder of",
    };
    let why = failure(&failed.why);
    format!("Can't {step} {file}.tmp: {why}")
}

/// RenameChar reports an unsuccessful move in the same words as the system.
pub fn not_renamed(from: impl Display, to: impl Display, why: &impl Display) -> String {
    format!("Can't rename({from}, {to}): {}", failure(why))
}

/// Like strerror, with no error number behind the reason.
pub(crate) fn failure(why: &impl Display) -> String {
    let mut why = why.to_string();
    if let Some(at) = why.find(" (os error ") {
        why.truncate(at);
    }
    why
}

/// How `setlog` calls it.
struct Names {
    typed: &'static str,
    /// In the list of those that are on.
    short: &'static str,
    long: &'static str,
}

const fn names(subject: Subject) -> Names {
    let (typed, short, long) = match subject {
        Subject::Programs => ("mprog", "MPROG ", "MOBprog"),
        Subject::Players => ("player", "PLAYER ", "Player"),
        Subject::Gods => ("immort", "IMMORTAL ", "Immortal"),
        Subject::Errors => ("error", "ERROR ", "Error"),
        Subject::Quilan => ("quilan", "QUILAN ", "Quilan's Project"),
        Subject::Connections => ("connect", "CONNECT ", "Connection"),
    };
    Names { typed, short, long }
}

/// Whoever is asked whether they read an entry, in the body that they are in now. There a god has what they
/// may do only if it is their own.
#[derive(Clone, Copy, Debug)]
struct Reader {
    wanted: Wanted,
    blocked: Blocked,
    groups: Groups,
    trust: Trust,
    attention: Attention,
}

impl Reader {
    fn of(game: &impl Connections, who: CharacterId) -> Option<Reader> {
        let world = game.world();
        let rank = &world.character(who)?.player()?.rank;
        Some(Reader {
            wanted: world.wants_of_the_log(who),
            blocked: world.blocked(who),
            groups: Groups(rank.god.commands.into()),
            trust: Trust::from_number(rank.trust),
            attention: game.attention(who),
        })
    }

    fn reads(self, subject: Subject, least: i32) -> bool {
        self.attention == Attention::Reads
            && self.groups.has(Group::General)
            && self.trust >= least
            && self.blocked.hears(Channel::Log)
            && self.wanted.has(subject)
    }
}

/// This is said to whomever it is for.
pub fn logs(game: &mut impl Telling, entry: Entry<'_>) {
    if let Some(line) = entry.kept() {
        game.keep(line);
    }
    let Some((subject, least, text)) = entry.for_gods() else {
        return;
    };
    // WriteToImmort has 500 bytes including the final zero. Even the closing bracket can fall away.
    let text = &text[..text.len().min(498)];
    let mut line = [b"[", text, b"]\n\r"].concat();
    line.truncate(499);
    for who in game.playing() {
        let reader = Reader::of(game, who);
        if reader.is_some_and(|reader| reader.reads(subject, least)) {
            game.tell(who, &line);
        }
    }
}

/// The file has this, and all gods read it who want to read of errors. It is one, or nobody has said what else:
/// `log_msg` with one argument.
pub fn all_gods_read(game: &mut impl Telling, text: &(impl AsRef<[u8]> + ?Sized)) {
    logs(game, Entry::new(Subject::Errors, Gods::All, text));
}

/// Only the file has this: `slog`.
pub fn the_file_has(game: &mut impl Telling, text: &(impl AsRef<[u8]> + ?Sized)) {
    super::entry::file_only(text.as_ref(), |line| game.keep(line));
}

/// Only gods as trusted as a grunt read this. It stays out of the file.
pub fn nolog(game: &mut impl Telling, text: &(impl AsRef<[u8]> + ?Sized)) {
    let entry = Entry::new(Subject::Errors, Gods::From(GRUNT), text);
    logs(game, entry.unwritten());
}

/// A god says of what they want to read: `do_setlog`.
pub fn setlog(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let wanted = game.world().wants_of_the_log(who);
    let hears = |world: &World| world.blocked(who).hears(Channel::Log);
    match whole(argument) {
        b"all" => {
            game.world_mut().wants_to_read(who, Wanted::ALL);
            if !hears(game.world()) {
                let mut blocked = game.world().blocked(who);
                blocked.listen(Channel::Log);
                game.world_mut().block(who, blocked);
                game.tell(who, "Turning log channel on.\n\r");
            }
            game.tell(who, "All logs turned on.\n\r");
        }
        b"none" => {
            game.world_mut().wants_to_read(who, Wanted::NONE);
            game.tell(who, "All logs turned off.\n\r");
        }
        b"show" => {
            if !hears(game.world()) {
                game.tell(who, "Your log channel is off.\n\r");
            }
            if wanted == Wanted::NONE {
                return game.tell(who, "All logs are off.\n\r");
            }
            if wanted == Wanted::ALL {
                game.tell(who, "All logs are on.\n\r");
            }
            let on = Subject::ALL.iter().filter(|subject| wanted.has(**subject));
            let on: String = on.map(|subject| names(*subject).short).collect();
            game.tell(who, "The following flags are set:\n\r");
            game.tell(who, &format!("{on}\n\r"));
        }
        typed => {
            let is_meant = |subject: &&Subject| begins(typed, names(**subject).typed);
            let Some(subject) = Subject::ALL.iter().find(is_meant) else {
                return usage(game, who);
            };
            let wanted = wanted.switched(*subject);
            game.world_mut().wants_to_read(who, wanted);
            let on = if wanted.has(*subject) { "on" } else { "off" };
            let name = names(*subject).long;
            game.tell(who, &format!("{name} logs turned {on}\n\r"));
        }
    }
}

fn usage(game: &mut impl Telling, who: CharacterId) {
    let first = "To use the setlog function, use one of the following syntax:\n\r";
    let mut text = first.to_owned();
    for subject in &Subject::ALL {
        let Names { typed, long, .. } = names(*subject);
        text += &format!("setlog {typed}:\ttoggles {long} logs.\n\r");
    }
    text += "setlog all:\tmakes all logs active.\n\r";
    text += "setlog none:\tmakes all logs inactive.\n\r";
    text += "setlog show:\tshows all active logs.\n\r";
    game.tell(who, &text);
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// The condition of `WriteToImmort` in utility.c, written out from there.
    #[kani::proof]
    fn it_is_read_as_in_the_server() {
        let attention = [Attention::Away, Attention::Reads, Attention::Writes];
        let (n, m): (usize, usize) = (kani::any(), kani::any());
        kani::assume(n < attention.len() && m < Subject::ALL.len());
        let (attention, subject) = (attention[n], Subject::ALL[m]);
        let (log_flags, channels): (i64, i32) = (kani::any(), kani::any());
        let (cmdset, trust): (i64, i8) = (kani::any(), kani::any());
        let hidden: i32 = kani::any();
        let (file_only, kept, restricted): (bool, bool, bool) = kani::any();
        let level = if restricted { hidden } else { 0 };
        let gods = if restricted {
            Gods::From(hidden)
        } else {
            Gods::All
        };
        let text = b"a line";
        let entry = if file_only {
            Entry::of_the_file(text)
        } else {
            let entry = Entry::new(subject, gods, text);
            if kept { entry } else { entry.unwritten() }
        };
        let reader = Reader {
            wanted: Wanted::from_bits(log_flags),
            blocked: Blocked::from_bits(channels),
            groups: Groups(cmdset),
            trust: Trust::from_number(trust),
            attention,
        };
        let loglevel: i64 = match subject {
            Subject::Programs => 1 << 0,
            Subject::Players => 1 << 1,
            Subject::Gods => 1 << 2,
            Subject::Errors => 1 << 3,
            Subject::Quilan => 1 << 4,
            Subject::Connections => 1 << 5,
        };
        let is_playing = attention != Attention::Away;
        let is_writing = attention == Attention::Writes;
        let reads = !file_only
            && is_playing
            && cmdset & 1 != 0
            && i32::from(trust) >= level
            && channels & 0x020 == 0
            && !is_writing
            && log_flags & loglevel != 0;
        kani::cover!(reads && level > 0, "it is for those above only");
        kani::cover!(
            reads && trust == 0,
            "whoever has the commands needs no trust"
        );
        kani::cover!(!reads && is_writing, "they write");
        kani::cover!(file_only, "the file alone");
        kani::cover!(reads && !kept, "only the gods");
        assert!(entry.kept().is_some() == (file_only || kept));
        let told = entry
            .for_gods()
            .is_some_and(|(what, least, _)| reader.reads(what, least));
        assert!(told == reads);
    }
}
