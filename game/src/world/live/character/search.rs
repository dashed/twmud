//! What a monster seeks all over the world, from one of its turns to the next: `struct wraith_hunt` behind the
//! `act_ptr` of a wraith.

use super::{CharacterId, World};

/// It seeks one of the things that have a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Search {
    /// The how manieth of those that it sees, from 1 on. Once one of the others is gone, or a new one there,
    /// it may be another thing.
    pub nth: i32,
    /// Whoever has it.
    pub asked: Asked,
}

/// So often it has asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Never,
    Once,
    Twice,
}

impl World {
    /// None if it seeks nothing.
    pub fn search_of(&self, who: CharacterId) -> Option<Search> {
        self.character(who)?.search
    }

    /// It seeks this from now on, or nothing.
    pub fn searches(&mut self, who: CharacterId, search: Option<Search>) {
        if let Some(who) = self.characters.get_mut(who) {
            who.search = search;
        }
    }
}
