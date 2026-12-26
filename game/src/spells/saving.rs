//! Saving throws: how somebody escapes a spell, or half of what it does.

use rules::experience::HIGHEST_MORTAL;

use crate::class::{Class, Levels};
use crate::effects::change::On;
use crate::random::Random;
use crate::sight::is_immortal;
use crate::world::live::{CharacterId, World};

#[cfg(kani)]
mod proofs;

/// What somebody saves themselves from: `SAVING_*` in spells.h. The value is its place in the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
#[repr(u8)]
pub enum Saving {
    Paralysis = 0,
    Rod = 1,
    Petrification = 2,
    Breath = 3,
    Spell = 4,
}

impl Saving {
    pub const ALL: [Saving; 5] = [
        Saving::Paralysis,
        Saving::Rod,
        Saving::Petrification,
        Saving::Breath,
        Saving::Spell,
    ];

    /// What changes how well somebody does it.
    pub const fn throw(self) -> On {
        On::SavingThrow(self as usize)
    }
}

/// For each class, after how many levels each of its throws gets better by one.
const LEVELS_FOR_ONE: [[u8; 5]; Class::ALL.len()] = [
    [11, 8, 9, 31, 10],
    [8, 12, 9, 31, 9],
    [8, 12, 9, 31, 9],
    [31, 8, 11, 11, 8],
    [8, 8, 17, 10, 12],
    [8, 12, 11, 8, 17],
    [9, 10, 8, 17, 11],
    [8, 10, 17, 8, 12],
    [8, 13, 8, 9, 17],
    [9, 9, 17, 12, 8],
    [8, 10, 10, 10, 17],
];

/// What a die with 20 sides has to beat for somebody of this class and level: `saving_throws` in
/// spell_parser.c.
pub fn throw(class: Class, level: u8, saving: Saving) -> i32 {
    // When judging a spell, monsters read even the unfilled rows above the last
    // mortal level. Against rods the psionicists have one fewer entry still.
    let short = class == Class::Psionicist && saving == Saving::Rod;
    if level > HIGHEST_MORTAL || (short && level == HIGHEST_MORTAL) {
        return 0;
    }
    let step = LEVELS_FOR_ONE[class as usize][saving as usize];
    18 - i32::from((level.min(HIGHEST_MORTAL - 1) + 1) / step)
}

/// The best throw that any of their classes gives: `BestSaveThrow`.
pub fn best_throw(levels: &Levels, saving: Saving) -> i32 {
    let throws = Class::ALL.map(|class| throw(class, levels.of(class).min(HIGHEST_MORTAL), saving));
    throws.into_iter().fold(20, i32::min)
}

/// Who has to save themselves.
#[derive(Clone, Copy, Debug)]
pub struct Saver {
    pub levels: Levels,
    /// From effects and items. Less is better.
    pub throws: [i16; 5],
    /// A god always does.
    pub is_immortal: bool,
}

impl Saver {
    /// None if they are gone.
    pub fn of(world: &World, who: CharacterId) -> Option<Saver> {
        let classes = world.classes_of(who).unwrap_or_default();
        Some(Saver {
            levels: classes.levels,
            throws: world.numbers_of(who)?.saving_throws,
            is_immortal: is_immortal(world.character(who)?, &world.rank(who)),
        })
    }

    /// Whether they save themselves: `ImpSaveSpell` in spell_parser.c. A `bonus` above 0 helps
    /// them. One time in twenty nobody does but a god, for whom nothing is drawn.
    pub fn saves(&self, saving: Saving, bonus: i32, random: &mut impl Random) -> bool {
        let own = i32::from(self.throws[saving as usize]);
        let throw = own - bonus + best_throw(&self.levels, saving);
        self.is_immortal || throw.max(1) < random.number(1, 20)
    }
}
