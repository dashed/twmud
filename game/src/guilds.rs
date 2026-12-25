//! The two files of the guilds: [`file`] and [`log`]. What there is of each guild and who is in it is in
//! [`world::live::guilds`](crate::world::live), and their gold in the same ledger as all other gold.
//!
//! The original authors have switched the guilds off: nothing calls `bootguilds`. So there is none
//! before [`World::open_guilds`](crate::world::live::World::open_guilds), and whoever types one of the
//! commands reads that there is none, as in the server.

pub mod file;
pub mod log;

/// One of the files in which the guilds are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    /// `guilds.dat`
    Guilds,
    /// `guilds.log`
    Log,
}
