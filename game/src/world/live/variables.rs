//! Variables belong to this body, item or room until it goes. The two
//! languages and the rules of the game all read them from here.

use std::collections::BTreeMap;

use super::{CharacterId, ItemId, Owner, RoomId, World};
use crate::world::variables::{Value, Variables};

type With = Owner<CharacterId, ItemId, RoomId>;
type Left = Variables<CharacterId, ItemId, RoomId>;

#[derive(Debug, Default)]
pub(super) struct Kept {
    with: BTreeMap<With, Left>,
    nothing: Left,
}

impl Kept {
    pub(super) fn forget(&mut self, with: With) {
        self.with.remove(&with);
    }
}

impl World {
    /// All variables kept here, the newest first. None of them is saved.
    pub fn variables_of(&self, with: With) -> &Left {
        let kept = &self.variables;
        kept.with.get(&with).unwrap_or(&kept.nothing)
    }

    /// The one way for a program to write a variable. Nobody who has gone since
    /// the program began can keep one.
    pub fn leaves_variable(
        &mut self,
        with: With,
        name: &[u8],
        value: Value<CharacterId, ItemId, RoomId>,
    ) {
        let still_here = match with {
            Owner::Character(who) => self.character(who).is_some(),
            Owner::Item(what) => self.item(what).is_some(),
            Owner::Room(room) => self.room(room).is_some(),
        };
        if still_here {
            self.variables
                .with
                .entry(with)
                .or_default()
                .set(name, value);
        }
    }
}
