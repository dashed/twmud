//! Mana and movement: what is left of them. Only here are they written.
//!
//! To pay is only to pay: whether somebody has enough is for the skill to ask, and most do. A few do
//! not, such as a gouge, and leave less than 0, as in the C++ server, but never more than there was.
//! What drains somebody takes nothing below 0, and what comes back stops at the most that they can
//! have. That is below 0 for whomever items take more than all. Whoever has more than that, as after
//! taking off something that gives some, keeps it until the next hour.

use rules::life::restored;

use super::{CharacterId, World};

#[cfg(kani)]
mod proofs;

/// What is left of each. It is paid, drained or comes back, and nobody else can write it:
///
/// ```compile_fail,E0616
/// fn refresh(energy: &mut game::world::live::Energy) {
///     energy.mana = 100;
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Energy {
    mana: i16,
    movement: i16,
}

/// What is left after a cost. It may be below 0, and stops at the least that there is.
fn paid(left: i16, cost: i32) -> i16 {
    let left = i32::from(left).saturating_sub(cost);
    left.clamp(i16::MIN.into(), i16::MAX.into()) as i16
}

/// An aura checks the price before acting. The payment after it acts stops at zero.
fn after_upkeep(left: i16, cost: u8) -> i16 {
    paid(left, cost.into()).max(0)
}

/// What a drain of this strength takes from somebody who has so much left: no more than there is,
/// and nothing of less than nothing.
fn taken(left: i16, strength: i32) -> u16 {
    strength.clamp(0, i32::from(left).max(0)) as u16
}

/// With what comes back in time, up to the most. Who has more than that is cut down to it.
fn after_some_time(left: i16, given: u64, most: i16) -> i16 {
    // It is one of the two, or between them.
    restored(left.into(), given, most.into()) as i16
}

/// With what a spell, a drain or a god gives back, up to the most. It takes nothing from anybody.
fn come_back(left: i16, gain: u32, most: i16) -> i16 {
    after_some_time(left, gain.into(), most).max(left)
}

impl Energy {
    pub fn new(mana: i16, movement: i16) -> Energy {
        Energy { mana, movement }
    }

    /// Remember the old amount for a monster's borrowed blast.
    pub(super) fn exchanges_mana(&mut self, mana: i16) -> i16 {
        std::mem::replace(&mut self.mana, mana)
    }

    pub fn mana(&self) -> i16 {
        self.mana
    }

    pub fn movement(&self) -> i16 {
        self.movement
    }
}

/// Whoever is gone pays nothing and gets nothing.
impl World {
    pub fn pay_mana(&mut self, who: CharacterId, cost: i32) {
        self.change(who, |left| left.mana = paid(left.mana, cost));
    }

    pub(in super::super) fn pay_upkeep(&mut self, who: CharacterId, cost: u8) {
        self.change(who, |left| left.mana = after_upkeep(left.mana, cost));
    }

    /// Somebody takes mana from somebody else, and gets half of it, up to `most`, which is what they
    /// can have. The answer is how much was taken.
    pub fn drain_mana(
        &mut self,
        by: CharacterId,
        who: CharacterId,
        strength: i32,
        most: i16,
    ) -> u16 {
        self.drain(by, who, strength, most, |left| &mut left.mana)
    }

    /// Time gives so much back, and cuts whoever has more than they can have down to that.
    pub fn recover_energy(&mut self, who: CharacterId, mana: u64, movement: u64, most: Energy) {
        self.change(who, |left| {
            left.mana = after_some_time(left.mana, mana, most.mana);
            left.movement = after_some_time(left.movement, movement, most.movement);
        });
    }

    /// `most` is what `mana_limit` in limits.c works out.
    pub fn mana_comes_back(&mut self, who: CharacterId, gain: u32, most: i16) {
        self.change(who, |left| left.mana = come_back(left.mana, gain, most));
    }

    /// Somebody in a new shape begins with so much, and a god says how much somebody has.
    pub(crate) fn has_energy(&mut self, who: CharacterId, energy: Energy) {
        self.change(who, |left| *left = energy);
    }

    pub fn pay_movement(&mut self, who: CharacterId, cost: i32) {
        self.change(who, |left| left.movement = paid(left.movement, cost));
    }

    /// As [`World::drain_mana`].
    pub fn drain_movement(
        &mut self,
        by: CharacterId,
        who: CharacterId,
        strength: i32,
        most: i16,
    ) -> u16 {
        self.drain(by, who, strength, most, |left| &mut left.movement)
    }

    /// `most` is what `move_limit` in limits.c works out.
    pub fn movement_comes_back(&mut self, who: CharacterId, gain: u32, most: i16) {
        self.change(who, |left| {
            left.movement = come_back(left.movement, gain, most);
        });
    }

    fn drain(
        &mut self,
        by: CharacterId,
        who: CharacterId,
        strength: i32,
        most: i16,
        of: fn(&mut Energy) -> &mut i16,
    ) -> u16 {
        let Some(from) = self.characters.get_mut(who) else {
            return 0;
        };
        let left = of(&mut from.energy);
        let taken = taken(*left, strength);
        *left = paid(*left, taken.into());
        if taken > 0 {
            self.change(by, |has| {
                let has = of(has);
                *has = come_back(*has, u32::from(taken) / 2, most);
            });
        }
        taken
    }

    fn change(&mut self, who: CharacterId, change: impl FnOnce(&mut Energy)) {
        if let Some(who) = self.characters.get_mut(who) {
            change(&mut who.energy);
        }
    }
}
