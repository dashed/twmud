//! The classes, and the level that somebody has in each.

use rules::experience::Learner;

pub mod rise;
mod titles;

/// The value is the place of its level in the files and in the server's tables: `*_LEVEL_IND`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
#[repr(u8)]
pub enum Class {
    Mage = 0,
    Cleric = 1,
    Warrior = 2,
    Thief = 3,
    Paladin = 4,
    Druid = 5,
    Psionicist = 6,
    Ranger = 7,
    Shifter = 8,
    Monk = 9,
    Bard = 10,
}

impl Class {
    pub const ALL: [Class; 11] = [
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

    /// The class that somebody means by its first letter, or by another one for a class whose name begins as
    /// that of an earlier one: a knight, a psionicist (`s`), a shifter (`h`) and a monk (`o`).
    pub fn by_letter(letter: u8) -> Option<Class> {
        Some(match letter.to_ascii_lowercase() {
            b'm' => Class::Mage,
            b'c' => Class::Cleric,
            b'w' => Class::Warrior,
            b't' => Class::Thief,
            b'k' => Class::Paladin,
            b'd' => Class::Druid,
            b's' => Class::Psionicist,
            b'r' => Class::Ranger,
            b'h' => Class::Shifter,
            b'o' => Class::Monk,
            b'b' => Class::Bard,
            _ => return None,
        })
    }
}

/// A level for each class: of somebody, 0 for a class that they do not have, or of what one can
/// learn, the least that it takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Levels(pub [u8; Class::ALL.len()]);

impl Levels {
    pub const fn of(&self, class: Class) -> u8 {
        self.0[class as usize]
    }

    /// This level in one class, and in no other. A monster is a warrior.
    pub const fn one(class: Class, level: u8) -> Levels {
        let mut levels = [0; Class::ALL.len()];
        levels[class as usize] = level;
        Levels(levels)
    }

    /// This level in each class in which there is one.
    pub fn all_at(self, level: u8) -> Levels {
        Levels(self.0.map(|had| if had > 0 { level } else { 0 }))
    }

    /// What counts of them for who learns.
    pub fn learner(&self) -> Learner {
        Learner::of(&self.0)
    }

    /// What somebody is called who has these: the title of each class, as in "Seer/Veteran"
    /// (`ClassTitles`).
    pub fn titles(&self, is_woman: bool) -> String {
        let classes = Class::ALL.iter().filter(|class| self.of(**class) > 0);
        let titles = classes.map(|class| class.title(self.of(*class), is_woman));
        titles.collect::<Vec<_>>().join("/")
    }

    /// Whether any class has at least the level that `least` has there.
    pub fn reach(&self, least: &Levels) -> bool {
        self.0.iter().zip(&least.0).any(|(have, need)| have >= need)
    }
}

/// Some of the classes: a bit for each, as in the files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClassSet(pub u16);

impl ClassSet {
    pub const fn has(self, class: Class) -> bool {
        self.0 >> class as u8 & 1 != 0
    }

    pub const fn of(class: Class) -> ClassSet {
        ClassSet(0).with(class)
    }

    #[must_use]
    pub const fn with(self, class: Class) -> ClassSet {
        ClassSet(self.0 | 1 << class as u8)
    }

    /// Whether none of these is missing among the others.
    pub const fn is_within(self, others: ClassSet) -> bool {
        const ALL: u16 = (1 << Class::ALL.len()) - 1;
        self.0 & !others.0 & ALL == 0
    }
}

/// What somebody is, and how good at it.
///
/// The server keeps the two apart, and they can differ: every monster has the level of a warrior,
/// but few have a class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Classes {
    pub set: ClassSet,
    pub levels: Levels,
}

impl Classes {
    /// How many somebody has: those with a level, and if there is none, all of the set.
    /// `HowManyClasses` in multiclass.c.
    pub fn count(&self) -> u32 {
        match self.levels.0.iter().filter(|level| **level != 0).count() {
            0 => Class::ALL
                .iter()
                .filter(|class| self.set.has(**class))
                .count() as u32,
            some => some as u32,
        }
    }

    /// Whether they have a single class, which makes some spells and skills stronger:
    /// `IS_PURE_CLASS`.
    pub fn is_pure(&self) -> bool {
        self.count() == 1
    }

    /// The class whose level counts when they cast a spell, which is not the one with the highest
    /// level: `BestMagicClass`. It is the cleric if they have none.
    pub fn best_for_magic(&self) -> Class {
        const ORDER: [Class; 11] = [
            Class::Mage,
            Class::Cleric,
            Class::Druid,
            Class::Psionicist,
            Class::Bard,
            Class::Shifter,
            Class::Paladin,
            Class::Ranger,
            Class::Monk,
            Class::Thief,
            Class::Warrior,
        ];
        let best = ORDER.into_iter().find(|class| self.levels.of(*class) != 0);
        best.unwrap_or(Class::Cleric)
    }
}
