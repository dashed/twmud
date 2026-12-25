//! What somebody gains with one level more: `advance_level` in db.player.c, without what it tells.

use super::{Class, ClassSet, Classes};
use crate::random::Random;

/// Somebody who has just reached a level that they never had.
#[derive(Clone, Copy, Debug)]
pub struct Riser {
    /// The class in which they rise, and the level that they have there now.
    pub class: Class,
    pub level: u8,
    /// All that they are, with this level.
    pub classes: Classes,
    /// Their abilities as they count now.
    pub constitution: u8,
    pub wisdom: u8,
    /// By which of the two rules their hit points grow: `hpsystem`.
    pub rule: i32,
}

/// `con_app` in constants.c: hit points for each level.
const BY_CONSTITUTION: [i32; 26] = [
    -7, -6, -5, -4, -3, -2, -1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 2, 3, 3, 4, 5, 5, 5, 5, 5,
];
/// `wis_app`: how often one can practice for each level.
const BY_WISDOM: [i32; 26] = [
    0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 4, 4, 4, 4, 5, 5, 5, 5,
];

/// The rule for everybody who is not as old as the server.
const NEW_RULE: i32 = 1;
/// Whoever can practice as often as this gets no more for having few classes.
const MANY: i8 = 110;
const MOST_PRACTICES: i32 = 120;

fn of(table: &[i32; 26], ability: u8) -> i32 {
    table[usize::from(ability).min(table.len() - 1)]
}

impl Riser {
    /// So many hit points more, at least 1.
    pub fn hit_points(&self, random: &mut impl Random) -> i32 {
        let bonus = of(&BY_CONSTITUTION, self.constitution);
        let count = self.classes.count() as i32;
        let more = if self.rule == NEW_RULE {
            let more = 2 * bonus + self.usual() + random.number(0, 32) - 16;
            match count {
                ..=1 => more,
                _ => more / count + count - 1,
            }
        } else {
            let more = bonus + self.drawn(random);
            let more = match count {
                ..=1 => more,
                _ => more / (count - 1),
            };
            more + i32::from(self.level <= 25)
        };
        more.max(1)
    }

    /// What a class gets with a level by the new rule, more or less.
    fn usual(&self) -> i32 {
        match self.class {
            Class::Mage => 16,
            Class::Cleric | Class::Psionicist | Class::Bard => 19,
            Class::Thief | Class::Druid | Class::Shifter => 18,
            Class::Warrior => 23,
            Class::Paladin => 25,
            Class::Ranger => 22,
            Class::Monk => 26,
        }
    }

    /// The same by the old one.
    fn drawn(&self, random: &mut impl Random) -> i32 {
        let is = |class| self.classes.set.has(class);
        let casts = is(Class::Cleric) || is(Class::Mage);
        let (from, to) = match self.class {
            Class::Mage if self.level < 12 => (3, 6),
            Class::Mage => return 2,
            Class::Cleric if self.level < 25 => (3, 9),
            Class::Cleric => return 3,
            Class::Thief if !casts && is(Class::Warrior) => (2, 9),
            Class::Thief if !casts => (5, 9),
            Class::Thief if self.level < 25 => (3, 10),
            Class::Thief => return 2,
            Class::Warrior if !casts && is(Class::Thief) => (3, 20),
            Class::Warrior if !casts => (5, 20),
            Class::Warrior if self.level < 25 => (3, 20),
            Class::Warrior => return 4,
            Class::Paladin => (3, 12),
            Class::Druid | Class::Shifter => (2, 7),
            Class::Psionicist => (2, 6),
            Class::Ranger => (3, 14),
            Class::Bard => (6, 10),
            Class::Monk => (10, 25),
        };
        random.number(from, to)
    }

    /// How often they can practice now, if it was so often before.
    pub fn practices(&self, before: i8) -> i8 {
        let count = self.classes.count().max(1) as i32;
        let more = of(&BY_WISDOM, self.wisdom);
        let more = match count {
            _ if before >= MANY => more,
            1 => more.max(2),
            _ => (more / count).max(1),
        };
        (i32::from(before) + more).min(MOST_PRACTICES) as i8
    }
}

/// In which order somebody new gets the first level of each class that they have: `StartLevels` in
/// multiclass.c. It decides who draws what.
pub fn first_levels(set: ClassSet) -> impl Iterator<Item = Class> {
    const ORDER: [Class; 11] = [
        Class::Mage,
        Class::Cleric,
        Class::Warrior,
        Class::Thief,
        Class::Paladin,
        Class::Druid,
        Class::Psionicist,
        Class::Ranger,
        Class::Shifter,
        Class::Monk,
        Class::Bard,
    ];
    ORDER.into_iter().filter(move |class| set.has(*class))
}
