//! What a level makes of a monster, and what a monster is worth: `generate_mob_by_level` in act.wizard.c, and
//! `balance_exp` in db.mobile.c.

use std::num::NonZeroU8;

use super::a_fifth_more_or_less;
use crate::class::{Class, Levels};
use crate::effects::numbers::Numbers;
use crate::random::Random;

/// The level that a god or a program gives to a monster: 1 to 250. There is no 0, with which it would lie
/// there dying, and could never have another level again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GivenLevel(NonZeroU8);

impl GivenLevel {
    pub const HIGHEST: u8 = 250;

    /// The one that is nearest to what somebody asks for.
    pub fn nearest(asked: i32) -> GivenLevel {
        let level = asked.clamp(1, Self::HIGHEST.into()) as u8;
        GivenLevel(NonZeroU8::new(level).unwrap_or(NonZeroU8::MIN))
    }

    pub fn get(self) -> u8 {
        self.0.get()
    }

    /// The loop in generate_mob_by_level stops before bard. That level still counts for armor.
    fn for_monster(self, was: Levels) -> Levels {
        let mut given = was.all_at(self.get());
        given.0[Class::Bard as usize] = was.of(Class::Bard);
        given
    }
}

/// What a monster has of its own by its level alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ByLevel {
    hit_points: i32,
    /// So many dice with so many sides each, for its bare hands.
    dice: i8,
    /// To hit, and for what it does to whom it hits.
    bonus: i16,
    /// Of mana, and of movement.
    energy: i16,
    attacks: i16,
    gold: i32,
}

impl ByLevel {
    fn of(level: GivenLevel) -> ByLevel {
        let level = level.get();
        // A quarter of a wave: next to nothing at level 1, and all at level 250.
        #[expect(clippy::approx_constant, reason = "the C++ server has 3.14 here")]
        let wave = (3.14 * f64::from(level) / 500.0).sin();
        ByLevel {
            hit_points: hit_points(level),
            dice: (20.0 * wave + 2.0) as i8,
            bonus: (level / 2).into(),
            energy: (2500.0 * wave) as i16,
            attacks: i16::from(level / 10) + 1,
            gold: i32::from(level) * 1500,
        }
    }
}

/// The left half of a bell, from 10 at level 1 up to some 23,900 at level 250.
fn hit_points(level: u8) -> i32 {
    let bell = |below: f64| {
        let part = below / 100.0;
        (25_000.0 * (-part * part / 2.0).exp()) as i32
    };
    10 - bell(249.0) + bell(250.0 - f64::from(level))
}

/// What counts for what a monster is worth to whoever kills it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Worth {
    pub attacks: i16,
    /// The most that it can have.
    pub hit_points: i32,
    pub dice: i8,
    pub sides: i8,
    pub armor: i16,
    /// All but charisma: strength, intelligence, wisdom, dexterity and constitution.
    pub abilities: [i8; 5],
    pub level: u8,
}

impl Worth {
    /// `balance_exp`
    pub fn experience(self) -> i64 {
        let level = i64::from(self.level);
        let [a, b, c, d, e] = self.abilities.map(i64::from);
        let sum = i64::from(self.attacks) * 10
            + i64::from(self.hit_points / 2)
            + i64::from(self.dice) * i64::from(self.sides) * 10
            - i64::from(self.armor / 10)
            + (a + b + c + d + e)
            + level * 10;
        let factor = match self.level {
            ..10 => 1.0,
            10..30 => 1.5,
            30..55 => 2.0,
            55..75 => 2.33,
            75..130 => 2.66,
            130..170 => 3.0,
            170..220 => 3.33,
            220..255 => 4.0,
            255 => 2.0,
        };
        ((sum * level) as f64 * factor) as i64
    }
}

/// What a monster is from now on who was given a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::world) struct Raised {
    /// As others see them, with all that changes them at the moment.
    pub numbers: Numbers,
    pub energy: i16,
    pub attacks: i16,
    pub gold: u32,
    pub levels: Levels,
    pub experience: i64,
}

/// It gets a level, for the one that it has. `numbers` are its own as others see them, and `attacks` how
/// often it strikes in a round.
///
/// What it is worth is worked out with the armor and the attacks that it had before, as in the C++ server.
pub(in crate::world) fn raised(
    (levels, numbers, attacks): (Levels, Numbers, i16),
    level: GivenLevel,
    random: &mut impl Random,
) -> Raised {
    let has = ByLevel::of(level);
    let levels = level.for_monster(levels);
    let worth = Worth {
        attacks,
        hit_points: has.hit_points,
        dice: has.dice,
        sides: has.dice,
        armor: numbers.armor,
        abilities: [
            numbers.strength.points,
            numbers.intelligence,
            numbers.wisdom,
            numbers.dexterity,
            numbers.constitution,
        ],
        level: levels.of(Class::Warrior),
    };
    let experience = worth.experience();
    let mut varied = |value: f64| a_fifth_more_or_less(value, random);
    let hit_points = has.hit_points + varied(has.hit_points.into());
    let gold = has.gold + varied(has.gold.into());
    let experience = experience + i64::from(varied(experience as f64));
    Raised {
        numbers: Numbers {
            most_hit_points: hit_points,
            dice: has.dice,
            sides: has.dice,
            hit_bonus: has.bonus,
            damage_bonus: has.bonus,
            more_mana: has.energy,
            more_movement: has.energy,
            armor: (20 - i16::from(levels.learner().highest())) * 10,
            ..numbers
        },
        energy: has.energy,
        attacks: has.attacks,
        gold: gold.max(0).unsigned_abs(),
        levels,
        experience,
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(12)]
    fn questup_leaves_the_last_class_alone() {
        let before = Levels(kani::any());
        let asked: i32 = kani::any();
        let now = GivenLevel::nearest(asked).for_monster(before);
        let given = asked.clamp(1, 250) as u8;
        let mut highest = 0;
        for i in 0..11 {
            let old = before.0[i];
            let level = if old == 0 || i == 10 { old } else { given };
            assert_eq!(now.0[i], level);
            highest = highest.max(level);
        }
        assert_eq!(now.learner().highest(), highest);
        kani::cover!(asked == 45 && now.0[2] == 45 && now.0[10] == 80 && highest == 80);
        kani::cover!(asked > 250 && now.0[9] == 250 && highest == 255);
        kani::cover!(asked <= 0 && now.0[2] == 1 && now.0[10] == 0);
    }
}
