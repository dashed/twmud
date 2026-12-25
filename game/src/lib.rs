//! The game server of Thieves' World in Rust, as far as it is ported. README.md beside this
//! crate says how it is built up, and what has to be true of each part.

#![forbid(unsafe_code)]

pub mod aliases;
pub mod asking;
pub mod attacking;
pub mod bank;
pub mod boards;
pub mod calendar;
pub mod carrying;
pub mod channels;
pub mod class;
pub mod client;
pub mod color;
pub mod commands;
pub mod decay;
pub mod doors;
pub mod effects;
pub mod feelings;
pub mod fight;
pub mod find;
pub mod following;
pub mod gods;
pub mod gold;
pub mod guilds;
pub mod hunt;
pub mod learning;
pub mod lightning;
pub mod looking;
pub mod map;
pub mod moment;
pub mod monsters;
pub mod movement;
pub mod newcomers;
pub mod notices;
pub mod oneself;
pub mod peace;
pub mod pkill;
pub mod player;
pub mod presence;
pub mod program;
pub mod prompt;
pub mod pulse;
pub mod random;
pub mod reading;
pub mod recovery;
pub mod save;
pub mod session;
pub mod settings;
pub mod shapes;
pub mod shops;
pub mod sight;
pub mod skills;
pub mod socials;
pub mod sounds;
pub mod speech;
pub mod spells;
pub mod tag;
pub mod telling;
pub mod tells;
pub mod wearing;
pub mod who;
pub mod world;
pub mod zones;

pub use savefile::slot;
