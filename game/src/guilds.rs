//! The guilds: `guild` and all that it does ([`commands`]), their bank ([`bank`]), and their two files
//! ([`file`], [`log`]). What there is of each guild and who is in it is in
//! [`world::live::guilds`](crate::world::live), and their gold in the same ledger as all other gold.
//!
//! The original authors have switched the guilds off: nothing calls `bootguilds`. So there is none
//! before [`World::open_guilds`](crate::world::live::World::open_guilds), and whoever types one of the
//! commands reads that there is none, as in the server.

pub mod bank;
pub mod commands;
pub mod file;
pub mod log;

use crate::telling::{Pages, Stage};
use crate::world::live::CharacterId;

/// One of the files in which the guilds are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    /// `guilds.dat`
    Guilds,
    /// `guilds.log`
    Log,
}

/// What the guilds need besides telling and the world.
pub trait Scene: Stage + Pages {
    /// Write down what the player has: `SaveChar`.
    fn saves(&mut self, who: CharacterId);
    /// The same, and where they are: whoever cannot leave the game as they should comes back there.
    fn saves_here(&mut self, who: CharacterId);
    /// The file is to have these bytes from now on, or stay as it is. False if it stays.
    fn writes(&mut self, file: File, bytes: &[u8]) -> bool;
}

/// The guilds are written as they are now: `write_guilds`.
fn keep(game: &mut impl Scene) -> bool {
    let bytes = file::write(game.world());
    let is_written = game.writes(File::Guilds, &bytes);
    if !is_written {
        game.log(b"Error writing guildfile");
    }
    is_written
}
