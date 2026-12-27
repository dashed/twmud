//! Lattimore remembers a short description, even after its owner
//! leaves. It can be the name of a different visitor the next day.

use super::{CharacterId, Text, World, search::Duty};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Initial,
    Lockers,
    FoodRun,
    Eating,
    GoHome,
    Hiding,
    Sleeping,
    Run,
    Reward,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Memory {
    pub(crate) mode: Mode,
    // The barrel uses the same index as the last gift. It need
    // not point at anybody, even when the orc has an enemy.
    index: usize,
    friends: Vec<(Text, i32)>,
}

impl Memory {
    /// A fight also changes the score, but leaves the index alone.
    pub(crate) fn remembers(&mut self, name: Text, change: i32, gift: bool) {
        let i = match self.friends.iter().position(|(old, _)| *old == name) {
            Some(i) => {
                self.friends[i].1 = self.friends[i].1.wrapping_add(change);
                i
            }
            None => {
                self.friends.push((name, change));
                self.friends.len() - 1
            }
        };
        if gift {
            self.index = i;
        }
    }

    pub(crate) fn selected(&self) -> Option<&(Text, i32)> {
        self.friends.get(self.index)
    }

    pub(crate) fn discharged(&mut self) {
        if let Some((_, score)) = self.friends.get_mut(self.index) {
            *score = 0;
            self.mode = Mode::GoHome;
        }
    }

    /// The turn on which he climbs up counts as zero.
    pub(crate) fn on_barrel(&mut self, already_up: bool) -> bool {
        self.index = if already_up {
            self.index.saturating_add(1)
        } else {
            0
        };
        self.index == 50
    }
}

impl World {
    /// His first unoccupied turn or a gift starts a record. No
    /// part of it survives him.
    pub(crate) fn orc_memory(&mut self, who: CharacterId) -> Option<&mut Memory> {
        let duty = &mut self.characters.get_mut(who)?.duty;
        if matches!(duty, Duty::Free) {
            *duty = Duty::Orc(Box::default());
        }
        match duty {
            Duty::Orc(memory) => Some(memory),
            _ => None,
        }
    }
}
