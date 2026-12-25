//! What a program can ask and change between two of its steps.

use crate::moment::Moment;

use super::world::{Entry, From, World};
use super::wrong::Wrong;

/// Nobody can leave as long as there is one: with it, neither a command can be done nor another
/// function of a program begin.
pub(super) struct Look<'moment, W: World + ?Sized> {
    pub world: &'moment mut W,
    pub moment: &'moment Moment,
    /// Who has something to say.
    pub from: From<'moment, W>,
}

impl<W: World + ?Sized> Look<'_, W> {
    pub fn say(&mut self, entry: Entry) {
        self.world.log(&self.from, entry);
    }

    pub fn complain(&mut self, wrong: Wrong) {
        self.say(Entry::Wrong(&wrong));
    }
}
