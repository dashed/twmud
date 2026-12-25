//! Something has gone wrong that nobody has thought of: `panic_save` in act.other.c.
//!
//! Nobody knows then what is still right in the world. So everybody is saved beside their last save and
//! never over it, each for themselves, and the server ends. `tw` compares both saves at the next start.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};

use game::player;
use game::presence::IN_THE_GAME;
use game::world::live::{CharacterId, World};

use crate::game::Game;
use crate::host::Host;
use crate::server::Server;

/// The world may be wrong, and everybody has been saved from it as far as that was possible. The program
/// ends now.
#[derive(Debug)]
#[must_use = "nothing may go on in this world"]
pub struct Crashed;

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
    /// Does this in the game.
    ///
    /// # Errors
    ///
    /// It has panicked.
    pub fn or_crashes<T>(&mut self, does: impl FnOnce(&mut Server<H>) -> T) -> Result<T, Crashed> {
        alone(|| does(self)).ok_or_else(|| self.crashes())
    }

    /// Saves everybody, whatever is broken.
    pub fn crashes(&mut self) -> Crashed {
        self.host.crashes();
        self.game.saves_what_is_left();
        Crashed
    }
}

/// None if it has panicked. The log has the reason by then.
fn alone<T>(does: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(does)).ok()
}

impl Game {
    fn saves_what_is_left(&mut self) {
        self.log(b"Something is broken. Everybody is saved in panic.d, and the server ends.");
        self.log(b"What was typed last:");
        for line in &self.last_lines.lines {
            self.log(line.trim_ascii_end());
        }
        for wrong in alone(|| self.world.check()).unwrap_or_default() {
            self.log(wrong.as_bytes());
        }
        for who in alone(|| players(&self.world)).unwrap_or_default() {
            let saved = alone(|| self.saves_beside(who));
            if let Err(why) = saved.unwrap_or_else(|| Err("it panicked".to_owned())) {
                self.log(format!("Somebody is not saved in panic.d: {why}").as_bytes());
            }
        }
    }

    fn saves_beside(&mut self, who: CharacterId) -> Result<(), String> {
        let now = self.heart.now();
        let saved = player::save(&mut self.world, who, IN_THE_GAME, now.0);
        let saved = saved.map_err(|why| format!("{why:?}"))?;
        self.files.keep_beside(saved.save)
    }
}

/// Each once, whatever body they are in.
fn players(world: &World) -> Vec<CharacterId> {
    let all = world.characters().map(|(id, _)| id);
    all.filter(|id| world.player_of(*id).is_some() && world.who_is(*id) == *id)
        .collect()
}
