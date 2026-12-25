//! What is left of programs between one and the next.

use std::collections::BTreeMap;

use crate::world::live::{CharacterId, ItemId, RoomId, World};

use super::old::Act;
use super::value::Value;
use super::world::{Owner, Variables};

/// With whom or what something is.
type With = Owner<CharacterId, ItemId, RoomId>;
type Left = Variables<CharacterId, ItemId, RoomId>;

/// The variables that programs have left with somebody or something, and what monsters have seen and
/// not acted on yet. Neither is ever saved.
#[derive(Debug, Default)]
pub struct Memory {
    variables: BTreeMap<With, Left>,
    seen: BTreeMap<CharacterId, Act<CharacterId, ItemId>>,
    /// What everybody else has.
    nothing: Left,
}

impl Memory {
    pub fn of(&self, with: With) -> &Left {
        self.variables.get(&with).unwrap_or(&self.nothing)
    }

    pub fn leave(&mut self, with: With, name: &[u8], value: Value<CharacterId, ItemId, RoomId>) {
        self.variables.entry(with).or_default().set(name, value);
    }

    /// In the place of what they saw before.
    pub fn saw(&mut self, who: CharacterId, act: Act<CharacterId, ItemId>) {
        self.seen.insert(who, act);
    }

    pub fn forgets_what_they_saw(&mut self, who: CharacterId) -> Option<Act<CharacterId, ItemId>> {
        self.seen.remove(&who)
    }

    /// Nobody can ask any more for what was with whoever is gone. This only makes room.
    pub fn forgets_the_gone(&mut self, world: &World) {
        self.seen.retain(|who, _| world.character(*who).is_some());
        self.variables.retain(|with, _| match with {
            Owner::Character(who) => world.character(*who).is_some(),
            Owner::Item(item) => world.item(*item).is_some(),
            Owner::Room(room) => world.room(*room).is_some(),
        });
    }
}
