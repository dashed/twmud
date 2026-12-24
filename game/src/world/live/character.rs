//! Monsters and players in the game.

use rules::position::Position;

use super::super::code::{Coded, Sex};
use super::super::flags::{AffectFlags, MonsterFlags};
use super::super::number::MonsterNumber;
use super::super::template::{Dice, Immunity, Sounds};
use super::super::text::Text;

/// Somebody in the game.
///
/// Where they are is not here, nor whom they follow or ride and what they carry: that is between
/// things, and the [`World`](super::World) has it once. So it will be with who fights whom.
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    pub(in crate::world) kind: Kind,
    pub name: Text,
    pub short_description: Text,
    pub long_description: Text,
    pub description: Text,
    pub sounds: Option<Sounds>,
    pub flags: MonsterFlags,
    pub affected_by: AffectFlags,
    pub alignment: i32,
    pub level: u8,
    pub race: i16,
    pub sex: Coded<Sex>,
    pub weight: i32,
    pub height: i32,
    pub abilities: Abilities,
    pub hit_points: Points<i32>,
    pub mana: Points<i16>,
    pub movement: Points<i16>,
    pub gold: i32,
    pub experience: i64,
    pub attacks: i16,
    pub hit_bonus: i16,
    pub armor: i16,
    /// Of the bare hands.
    pub damage: Dice<i8, i16>,
    pub position: Coded<Position>,
    pub default_position: Coded<Position>,
    pub immunity: Immunity,
    pub saving_throws: [i16; 5],
    pub conditions: Conditions,
    /// Drawn for each: `tick`, below 200.
    pub beat: u8,
}

/// Which of the two it is, for good.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Player,
    Monster(MonsterNumber),
}

impl Character {
    pub fn kind(&self) -> Kind {
        self.kind
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Abilities {
    pub strength: i8,
    pub intelligence: i8,
    pub wisdom: i8,
    pub dexterity: i8,
    pub constitution: i8,
    pub charisma: i8,
}

/// Something that is used up and comes back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Points<N> {
    pub now: N,
    pub most: N,
}

impl<N: Copy> Points<N> {
    pub fn full(most: N) -> Points<N> {
        Points { now: most, most }
    }
}

/// How drunk, full and quenched somebody is. A monster has -1 everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conditions {
    pub drunk: i8,
    pub full: i8,
    pub thirst: i8,
}
