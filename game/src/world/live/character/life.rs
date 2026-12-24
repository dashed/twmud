//! Hit points, position, experience and level. Only here are they written.
//!
//! This is only the frame for the rules of fights and of death, which are not here yet.

use rules::position::Position;

use super::super::super::code::Coded;
use super::{CharacterId, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Life {
    hit_points: i32,
    position: Coded<Position>,
    experience: i64,
    level: u8,
}

impl Life {
    pub fn new(hit_points: i32, position: Coded<Position>, experience: i64, level: u8) -> Life {
        Life {
            hit_points,
            position,
            experience,
            level,
        }
    }

    /// What is left of them.
    pub fn hit_points(&self) -> i32 {
        self.hit_points
    }

    pub fn position(&self) -> Coded<Position> {
        self.position
    }

    pub fn experience(&self) -> i64 {
        self.experience
    }

    pub fn level(&self) -> u8 {
        self.level
    }
}

impl World {
    /// Takes whatever it is given. TODO(#20): the rules of fights and of death take its place, and
    /// nothing else may use it before. False if they are gone.
    pub fn set_life(&mut self, who: CharacterId, life: Life) -> bool {
        let who = self.characters.get_mut(who);
        who.map(|who| who.life = life).is_some()
    }
}
