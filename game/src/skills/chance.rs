//! How likely somebody is to succeed with a skill, and how they get better by using it.

use super::table::{Modifiers, Skill};
use crate::class::{Class, Classes};
use crate::effects::numbers::Numbers;
use crate::random::Random;
use crate::world::code::Sex;

/// How well somebody knows a skill, in percent. 0 is not at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Known(pub u8);

/// What of somebody counts when they use a skill or learn from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Learner {
    pub classes: Classes,
    /// As they are now, with all that changes them. Six abilities and the sex count.
    ///
    /// The server never lets an ability count for more than the race of a player can have, and for
    /// monsters and gods not for more than 25 (`GET_STR` and the like in utils.h). TODO(#19):
    /// [`World::numbers_of`] does not do that yet, so whoever asks has to.
    ///
    /// [`World::numbers_of`]: crate::world::live::World::numbers_of
    pub numbers: Numbers,
    pub alignment: i32,
    pub race: i16,
}

/// What came of using a skill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Learning {
    /// They read that they have improved, even if their intelligence gives nothing.
    Improved(Known),
    Nothing,
}

const DWARF: i16 = 2;
const GNOME: i16 = 4;

/// For each number of an ability from 1 to 25.
const FOR_ABILITY: [i32; 25] = [
    -15, -13, -12, -10, -8, -6, -4, -2, 0, 0, 0, 0, 1, 4, 6, 8, 12, 14, 16, 18, 20, 20, 20, 20, 20,
];

/// What one use teaches, for each intelligence from 1 to 25.
const TEACHES: [u8; 25] = [
    1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 6, 6, 6, 6,
];

fn for_ability<T: Copy>(table: &[T; 25], ability: i8) -> T {
    table[(ability.clamp(1, 25) - 1) as usize]
}

impl Skill {
    /// Whether somebody has a class that can learn this at their level: `CanLearn` in
    /// spell_parser.c. The server has gods learn everything.
    pub fn is_open_to(self, classes: &Classes) -> bool {
        let least = &self.terms().levels;
        let open = |class: &Class| {
            classes.set.has(*class) && classes.levels.of(*class) >= least.of(*class)
        };
        Class::ALL.iter().any(open)
    }

    /// In percent, how likely it is that this goes well: 0 for those who do not know it, or lost
    /// the level that it takes. It can be below 0. `skill_chance` in utility.c.
    pub fn chance(self, known: Known, who: &Learner) -> i32 {
        let terms = self.terms();
        if known.0 == 0 || !who.classes.levels.reach(&terms.levels) {
            return 0;
        }
        let has = |modifier| terms.modifiers.has(modifier);
        let abilities: i32 = [
            (Modifiers::STR, who.numbers.strength.points),
            (Modifiers::INT, who.numbers.intelligence),
            (Modifiers::WIS, who.numbers.wisdom),
            (Modifiers::DEX, who.numbers.dexterity),
            (Modifiers::CON, who.numbers.constitution),
            (Modifiers::CHA, who.numbers.charisma),
        ]
        .iter()
        .filter(|(modifier, _)| has(*modifier))
        .map(|(_, ability)| for_ability(&FOR_ABILITY, *ability))
        .sum();
        // These count against those who are not so.
        let nature: i32 = [
            (Modifiers::GOOD, who.alignment > 350),
            (Modifiers::EVIL, who.alignment < -350),
            (Modifiers::FEMALE, who.numbers.sex == Sex::Female as i8),
        ]
        .iter()
        .filter(|(modifier, _)| has(*modifier))
        .map(|(_, so)| if *so { 1 } else { -1 })
        .sum();
        // These do not. The server means to give elves something for the spells that have
        // Modifiers::ELF, and by a semicolon too many gives it to everybody, for everything.
        let race = [(Modifiers::DWARF, DWARF), (Modifiers::GNOME, GNOME)]
            .iter()
            .filter(|(modifier, race)| has(*modifier) && who.race == *race)
            .count() as i32
            + 1;
        (i32::from(known.0) + abilities + 5 * (nature + race)).min(99)
    }

    /// What somebody learns from having used it: `skill_learn` in utility.c. It draws if there is
    /// something left to learn.
    pub fn learn(self, known: Known, who: &Learner, random: &mut impl Random) -> Learning {
        let terms = self.terms();
        let can_improve =
            known.0 != 0 && who.classes.levels.reach(&terms.levels) && known.0 < self.most();
        if !can_improve || i32::from(terms.learning) <= random.number(0, 1000) {
            return Learning::Nothing;
        }
        let more = for_ability(&TEACHES, who.numbers.intelligence);
        Learning::Improved(Known((known.0 + more).min(self.most())))
    }
}
