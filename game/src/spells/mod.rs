//! Casting spells: who can, on whom, what it takes, and what comes of it.

mod blows;
pub mod casting;
mod ends;
pub mod gives;
pub mod harm;
pub mod heals;
mod identify;
mod locate;
pub mod makes;
pub mod saving;
mod songs;
pub mod target;
pub mod things;
mod words;
pub mod working;

pub(crate) use ends::dispel_all;
