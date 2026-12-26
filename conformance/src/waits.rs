//! How long somebody has to wait, as each driver says it: `fight_delay` of a monster, and `wait` of the
//! connection of a player.

use std::collections::BTreeMap;

use game::world::live::{CharacterId, World};

/// The connections of a game, as far as somebody waits there. Each goes along from body to body with its
/// player, so it is here by the player's own one.
#[derive(Debug, Default)]
pub(crate) struct Waits(BTreeMap<CharacterId, u32>);

impl Waits {
    /// As the loop of the game does it.
    pub(crate) fn take(&mut self, world: &mut World) {
        for (body, pulses) in world.takes_delays() {
            self.0.insert(world.player_in(body).unwrap_or(body), pulses);
        }
    }

    /// In pulses. The connection of a player may not be there, which the world does not know.
    pub(crate) fn of(&self, world: &World, body: CharacterId, is_connected: bool) -> i64 {
        let is = world.character(body).expect("they are there");
        let pulses = match world.player_in(body).filter(|_| is.is_player()) {
            Some(player) if is_connected => self.0.get(&player).copied().unwrap_or(0),
            Some(_) => 0,
            None => world.held_back(body),
        };
        pulses.into()
    }
}
