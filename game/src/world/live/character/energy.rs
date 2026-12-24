//! Mana and movement: what is left of them. Only here are they written.
//!
//! To pay is only to pay: whether somebody has enough is for the skill to ask, and most do. A few do
//! not, such as a gouge, and leave less than 0, as in the C++ server, but never more than there was.
//! What drains somebody stops at 0, and what comes back stops at the most that they can have, as long
//! as that is not below 0.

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

/// What is left when somebody loses so much, or all that they have.
fn drained(left: i16, by: i32) -> i16 {
    let left = i32::from(left).saturating_sub(by);
    if left < 0 { 0 } else { left as i16 }
}

/// With what comes back, up to the most. Who has more than that is cut down to it.
///
/// It keeps 16 bits, as the server does. That matters for one: a druid whom effects leave with less than
/// no mana loses some each hour, and what is below -32,768 comes out above 32,000 for an hour.
fn come_back(left: i16, gain: i32, most: i32) -> i16 {
    let left = i32::from(left).saturating_add(gain);
    if left < most {
        left as i16
    } else {
        most as i16
    }
}

impl Energy {
    pub fn new(mana: i16, movement: i16) -> Energy {
        Energy { mana, movement }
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

    pub fn drain_mana(&mut self, who: CharacterId, by: i32) {
        self.change(who, |left| left.mana = drained(left.mana, by));
    }

    /// `most` is what `mana_limit` in limits.c works out.
    pub fn mana_comes_back(&mut self, who: CharacterId, gain: i32, most: i32) {
        self.change(who, |left| left.mana = come_back(left.mana, gain, most));
    }

    pub fn pay_movement(&mut self, who: CharacterId, cost: i32) {
        self.change(who, |left| left.movement = paid(left.movement, cost));
    }

    pub fn drain_movement(&mut self, who: CharacterId, by: i32) {
        self.change(who, |left| left.movement = drained(left.movement, by));
    }

    /// `most` is what `move_limit` in limits.c works out.
    pub fn movement_comes_back(&mut self, who: CharacterId, gain: i32, most: i32) {
        self.change(who, |left| {
            left.movement = come_back(left.movement, gain, most);
        });
    }

    fn change(&mut self, who: CharacterId, change: impl FnOnce(&mut Energy)) {
        if let Some(who) = self.characters.get_mut(who) {
            change(&mut who.energy);
        }
    }
}
