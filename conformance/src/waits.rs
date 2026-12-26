//! How long somebody has to wait, as each driver says it: `fight_delay` of a monster, and `wait` of the
//! connection of a player.

use std::collections::BTreeMap;

use game::world::live::{CharacterId, World};

/// The connections of a game, as far as somebody waits there, each by the body that acts.
#[derive(Debug, Default)]
pub(crate) struct Waits(BTreeMap<CharacterId, u32>);

impl Waits {
    /// As the loop of the game does it.
    pub(crate) fn take(&mut self, world: &mut World) {
        self.0.extend(world.takes_delays());
    }

    /// In pulses. The connection of a player may not be there, which the world does not know.
    pub(crate) fn of(&self, world: &World, body: CharacterId, is_connected: bool) -> i64 {
        let is = world.character(body).expect("they are there");
        let pulses = match world.player_in(body).filter(|_| is.is_player()) {
            Some(_) if is_connected => self.0.get(&body).copied().unwrap_or(0),
            Some(_) => 0,
            None => world.held_back(body),
        };
        pulses.into()
    }
}
