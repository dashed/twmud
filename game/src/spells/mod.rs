//! Casting spells: who can, on whom, what it takes, and what comes of it.

use crate::commands::Call;
use crate::skills::Played;
pub(crate) use breaths::breathe;
pub(crate) use caster::{monster_casts, of_a_monster, writes_a_page};
use casting::{Art, cast};
pub(crate) use ends::dispel_all;
pub use harm::poison;
pub use within::{LetsOut, Unleashed};

mod blows;
mod breaths;
mod caster;
pub mod casting;
pub mod company;
mod copies;
pub mod due;
mod ends;
mod forms;
pub mod gives;
pub mod harm;
pub mod heals;
pub(crate) mod identify;
mod items;
mod locate;
pub mod makes;
mod moods;
pub mod moves;
pub mod returns;
pub mod saving;
mod skies;
pub(crate) mod songs;
pub mod target;
pub mod things;
pub mod together;
pub(crate) mod within;
mod words;
pub mod working;

/// Somebody types a command that lets a spell out: their own, or one of a thing that they have.
/// False for any other command.
pub fn use_magic<S: Played>(stage: &mut S, call: &Call) -> bool {
    let line = call.argument();
    match call.command().name() {
        "breath" => {
            let who = stage.player();
            breathe(stage, who, line);
        }
        "cast" => cast(stage, Art::Magic, line),
        "sing" => cast(stage, Art::Song, line),
        "quaff" => items::quaff(stage, line),
        "recite" => items::recite(stage, line),
        "use" => items::use_held(stage, line),
        _ => return false,
    }
    true
}
