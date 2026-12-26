//! How likely somebody is to succeed with a skill, and how they get better by using it.

use rules::abilities::CutAbilities;

use super::table::{Modifiers, Skill};
use crate::class::{Class, Classes};
use crate::effects::race::{DWARF, GNOME};
use crate::random::Random;

/// How well somebody knows a skill, in percent. 0 is not at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Known(pub u8);

impl Known {
    /// So many percent. There is no more than 255, and no less than 0: nothing begins at 0 again.
    pub fn percent(percent: i32) -> Known {
        Known(percent.clamp(0, u8::MAX.into()) as u8)
    }

    /// Nobody knows it so well by their mistakes alone that they know it better.
    pub(super) const BY_MISTAKES: Known = Known(90);

    /// What it teaches somebody that it has gone badly: `LearnFromMistake` in utility.c. It draws if there
    /// is something left to learn so.
    pub(super) fn after_a_mistake(self, random: &mut impl Random) -> Learning {
        let can_improve = self.0 > 0 && self < Known::BY_MISTAKES;
        if !can_improve || random.number(1, 101) <= i32::from(self.0 / 2) {
            return Learning::Nothing;
        }
        Learning::Improved(Known(self.0 + 2).min(Known::BY_MISTAKES))
    }

    /// How good that is, in stars with [colors](crate::telling::colored), and in a second row for whoever is
    /// better than anybody can learn to be: `how_good` in spec_utils.c.
    ///
    /// ```
    /// use game::skills::Known;
    /// assert_eq!(Known(0).stars(), " [        ]");
    /// assert_eq!(Known(11).stars(), " [$Ck*$Cr*$CN      ]");
    /// let all = " [$Ck*$Cr*$Cy*$Cg*$Cc*$Cb*$Cm*$Cw*$CN]";
    /// assert_eq!(Known(100).stars(), all);
    /// assert_eq!(Known(101).stars(), format!("{all} [        ]"));
    /// assert_eq!(Known(131).stars(), format!("{all} [$Cw*$Cm*$CN      ]"));
    /// ```
    pub fn stars(self) -> String {
        const COLORS: [&str; 8] = ["$Ck", "$Cr", "$Cy", "$Cg", "$Cc", "$Cb", "$Cm", "$Cw"];
        /// From above which percentage there is one star more, in either row.
        const FIRST: [u8; 8] = [0, 10, 20, 40, 55, 70, 80, 90];
        const SECOND: [u8; 8] = [115, 130, 145, 160, 175, 190, 210, 230];
        let row = |above: [u8; 8], mut colors: [&str; 8], is_second: bool| {
            if is_second {
                colors.reverse();
            }
            let count = above.iter().filter(|percent| self.0 > **percent).count();
            let stars: String = colors[..count]
                .iter()
                .map(|color| format!("{color}*"))
                .collect();
            let end = if count > 0 { "$CN" } else { "" };
            format!(" [{stars}{end}{:1$}]", "", colors.len() - count)
        };
        let first = row(FIRST, COLORS, false);
        match self.0 {
            ..=100 => first,
            _ => first + &row(SECOND, COLORS, true),
        }
    }
}

/// What of somebody counts when they use a skill or learn from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Learner {
    pub classes: Classes,
    /// [`World::abilities_of`](crate::world::live::World::abilities_of)
    pub abilities: CutAbilities,
    /// With all that changes it: `Numbers::is_woman`.
    pub is_woman: bool,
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

/// For each number of an ability from 1 to 25.
const FOR_ABILITY: [i32; 25] = [
    -15, -13, -12, -10, -8, -6, -4, -2, 0, 0, 0, 0, 1, 4, 6, 8, 12, 14, 16, 18, 20, 20, 20, 20, 20,
];

/// What one use teaches, for each intelligence from 1 to 25.
const TEACHES: [u8; 25] = [
    1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 6, 6, 6, 6,
];

fn for_ability<T: Copy>(table: &[T; 25], ability: u8) -> T {
    table[usize::from(ability.clamp(1, 25) - 1)]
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
            (Modifiers::STR, who.abilities.strength()),
            (Modifiers::INT, who.abilities.intelligence()),
            (Modifiers::WIS, who.abilities.wisdom()),
            (Modifiers::DEX, who.abilities.dexterity()),
            (Modifiers::CON, who.abilities.constitution()),
            (Modifiers::CHA, who.abilities.charisma()),
        ]
        .iter()
        .filter(|(modifier, _)| has(*modifier))
        .map(|(_, ability)| for_ability(&FOR_ABILITY, *ability))
        .sum();
        // These count against those who are not so.
        let nature: i32 = [
            (Modifiers::GOOD, who.alignment > 350),
            (Modifiers::EVIL, who.alignment < -350),
            (Modifiers::FEMALE, who.is_woman),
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
        let more = for_ability(&TEACHES, who.abilities.intelligence());
        Learning::Improved(Known((known.0 + more).min(self.most())))
    }
}
