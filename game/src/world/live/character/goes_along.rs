//! What goes along when a player goes from one body into another, or comes back: what `SwitchStuff` in
//! magicutils.c does besides the things. When it happens, `live/bodies.rs` knows.
//!
//! What only a player has does not go anywhere: it stays with the own body, and
//! [`World::player_of`] finds it from the shape. In the C++ server these are copies: the skills, the
//! aliases, the guild, the home and the settings. A shape gets its own copy of the classes when it begins.

use super::{CharacterId, World};

impl World {
    /// The strength that is left to them, how hungry and drunk they are, and whether they are good.
    pub(in super::super) fn traits_go_along(&mut self, from: CharacterId, to: CharacterId) {
        let Some(from) = self.characters.get(from) else {
            return;
        };
        let (energy, conditions) = (from.energy, from.conditions);
        let alignment = from.traits.alignment;
        if let Some(to) = self.characters.get_mut(to) {
            (to.energy, to.conditions) = (energy, conditions);
            to.traits.alignment = alignment;
        }
    }
}
