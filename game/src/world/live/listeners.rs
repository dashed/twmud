//! Who listens to whom: whatever the one reads or types, the god reads, too.
//!
//! Both are known by their own characters, whatever bodies they act in. `spec/snoop.spock` proves for any
//! number of them what holds here: each listens to one at most, each has one listener at most, and
//! nobody listens in a circle, in which each text would come back twice as long.

use std::collections::BTreeMap;

use super::{CharacterId, World};

/// Who listens to whom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listeners<C = CharacterId> {
    /// By the one who is heard.
    by: BTreeMap<C, C>,
}

impl<C> Default for Listeners<C> {
    fn default() -> Listeners<C> {
        Listeners {
            by: BTreeMap::new(),
        }
    }
}

/// Why somebody cannot listen to somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotListen {
    /// Somebody listens to them already, perhaps this one.
    Busy,
    /// They read what this one reads, by however many others, or it is this one.
    Circle,
}

impl<C: Copy + Ord> Listeners<C> {
    pub fn listener(&self, of: C) -> Option<C> {
        self.by.get(&of).copied()
    }

    /// To whom this one listens.
    pub fn heard_by(&self, one: C) -> Option<C> {
        let mut all = self.by.iter();
        all.find_map(|(heard, by)| (*by == one).then_some(*heard))
    }

    /// From now on this one listens to the other, and to nobody else.
    pub fn begin(&mut self, one: C, to: C) -> Result<(), CannotListen> {
        if self.by.contains_key(&to) {
            return Err(CannotListen::Busy);
        }
        let mut reads = std::iter::successors(Some(one), |reader| self.listener(*reader));
        if reads.any(|reader| reader == to) {
            return Err(CannotListen::Circle);
        }
        self.stop(one);
        self.by.insert(to, one);
        Ok(())
    }

    /// This one listens to nobody any more.
    pub fn stop(&mut self, one: C) {
        self.by.retain(|_, by| *by != one);
    }

    /// This one has no part in it any more. Says who listened to them.
    pub fn leaves(&mut self, one: C) -> Option<C> {
        self.stop(one);
        self.by.remove(&one)
    }
}

impl World {
    /// Whoever is in the table is a player who is in the world, in their own name.
    pub(super) fn check_listeners(&self) -> Vec<String> {
        let all = self.listeners.by.iter().flat_map(|(heard, by)| [heard, by]);
        let gone = all.filter(|one| {
            let is = self.character(**one);
            is.is_none_or(|is| is.player().is_none())
        });
        gone.map(|one| format!("{one:?} listens or is heard, and is no player"))
            .collect()
    }

    pub fn listeners(&self) -> &Listeners {
        &self.listeners
    }

    /// Only `snoop` and a lost link change it. Whoever leaves the world goes from it by themselves.
    pub(crate) fn listeners_mut(&mut self) -> &mut Listeners {
        &mut self.listeners
    }
}
