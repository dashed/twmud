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

use crate::channels::log::all_gods_read;
use crate::player::saving::{Owner, Saving};
use crate::telling::Pages;

/// One of the files in which the guilds are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    /// `guilds.dat`
    Guilds,
    /// `guilds.log`
    Log,
}

/// What the guilds need besides telling, the world and the files of players.
pub trait Scene: Saving + Pages {
    /// The file is to have these bytes from now on, or stay as it is. False if it stays.
    fn writes(&mut self, file: File, bytes: &[u8]) -> bool;
}

/// The guilds are written as they are now: `write_guilds`. Unless that is certain, [`write_again`] tries
/// it once more.
fn keep(game: &mut impl Scene) -> bool {
    let bytes = file::write(game.world());
    let is_written = game.writes(File::Guilds, &bytes);
    game.world_mut().guilds_are_written(is_written);
    if !is_written {
        all_gods_read(game, "Error writing guildfile");
    }
    is_written
}

/// An hour of the game begins. What could not be written before may be written now.
pub fn write_again(game: &mut impl Scene) {
    if !game.world().are_guilds_written() {
        keep(game);
    }
}

/// All guilds have one file.
struct All;

impl<G: Scene> Owner<G> for All {
    fn is_written(&self, game: &mut G) -> bool {
        keep(game)
    }

    fn keeps_it(&self, _: &G) -> bool {
        true
    }

    fn name(&self, _: &G) -> Vec<u8> {
        b"the guilds".to_vec()
    }
}
