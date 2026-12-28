//! Something has gone wrong that nobody has thought of: `panic_save` in act.other.c.
//!
//! A crash leaves a separate save beside each player's last one. Any player
//! whose files are reserved keeps their original file for recovery alone.
//! `tw` settles the name and compares the other saves at the next start.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process;

use game::player::saving::{IN_THE_GAME, keep};
use game::world::live::{CharacterId, World};

use crate::host::Host;
use crate::server::Server;

/// What was typed last, for the report: `RingLog`.
#[derive(Default)]
pub struct LastLines {
    lines: VecDeque<Vec<u8>>,
    bytes: usize,
}

impl LastLines {
    /// So many bytes are kept.
    const MOST: usize = 4096;

    pub fn add(&mut self, line: Vec<u8>) {
        self.bytes += line.len();
        self.lines.push_back(line);
        while self.bytes > LastLines::MOST {
            self.bytes -= self.lines.pop_front().map_or(self.bytes, |line| line.len());
        }
    }
}

impl<H: Host> Server<H> {
    /// Does this in the game. If it panics, nobody gets the server back.
    pub fn or_crashes<T>(mut self, does: impl FnOnce(&mut Server<H>) -> T) -> (Server<H>, T) {
        match alone(|| does(&mut self)) {
            Some(done) => (self, done),
            None => self.crashes(),
        }
    }

    /// Saves what can be saved and ends the program.
    pub fn crashes(mut self) -> ! {
        self.host.crashes();
        self.saves_what_is_left();
        process::abort()
    }

    pub(crate) fn saves_beside(&mut self) {
        self.game.files.saves_beside();
        if self.game.files.reserved_player().is_some() {
            self.game
                .log(b"A player file needs recovery. Only the other players go in panic.d.");
        } else {
            self.game
                .log(b"Something is broken. Everybody is saved in panic.d, and the server ends.");
        }
        for who in alone(|| players(&self.game.world)).unwrap_or_default() {
            if self.game.files.reserved_player() == Some(who) {
                continue;
            }
            let why = match alone(|| keep(&mut self.play(), who, IN_THE_GAME)) {
                Some(Ok(_)) => continue,
                Some(Err(file)) => format!("the file there has: {file:?}"),
                None => "it panicked".to_owned(),
            };
            self.game
                .log(format!("Somebody is not saved in panic.d: {why}").as_bytes());
        }
    }

    fn saves_what_is_left(&mut self) {
        self.saves_beside();
        // There may be no time left for this, and it matters less than the saves.
        self.game.log(b"What was typed last:");
        for line in &self.game.last_lines.lines {
            self.game.log(line.trim_ascii_end());
        }
        for wrong in alone(|| self.game.world.check()).unwrap_or_default() {
            self.game.log(wrong.as_bytes());
        }
    }
}

/// None if it has panicked. The log has the reason by then.
fn alone<T>(does: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(does)).ok()
}

/// Each once, whatever body they are in.
fn players(world: &World) -> Vec<CharacterId> {
    let all = world.characters().map(|(id, _)| id);
    all.filter(|id| world.who_is(*id) == *id && world.has_a_save(world.body_of(*id)))
        .collect()
}
