//! The save of somebody who is not in the world.

use super::item;
use crate::save::Writable;
use crate::world::live::World;

/// Somebody is in the world, and what they have there counts, not their save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plays;

/// The save of somebody who is not in the world was written, as when a god changes a password or an
/// auction ends: `SaveUnplayedChar` in recept.c. Its items count for the limits of the zones.
pub fn was_written(world: &mut World, save: &Writable) -> Result<(), Plays> {
    let save = save.save();
    let name = save.character.names.name.as_bytes();
    if plays(world, name) {
        return Err(Plays);
    }
    world.save_counts(name, item::numbers(&save.items));
    Ok(())
}

/// The save of `name` is deleted: `DelChar` in recept.c. Whoever plays goes on with what they have.
pub fn was_deleted(world: &mut World, name: &[u8]) {
    world.save_counts_no_more(name);
}

fn plays(world: &World, name: &[u8]) -> bool {
    let mut players = world.characters().filter_map(|(_, one)| one.player());
    players.any(|player| player.name.as_bytes().eq_ignore_ascii_case(name))
}
