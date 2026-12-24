//! The numbers of a character that effects and worn items change.
//!
//! A character has their own ones, and what is seen is worked out from these and from all that
//! changes them now. So whatever was put on and taken off before, and in which order, nothing of it
//! can stay behind.

use super::change::{Change, On};

/// Seconds that pass while a year does in the game: `SECS_PER_MUD_YEAR`.
const YEAR: i64 = 12 * 30 * 24 * 75;

/// Everything but the skills, which are in [`skill`].
///
/// They go round at the ends of their types, as those of the server do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Numbers {
    pub strength: Strength,
    pub dexterity: i8,
    pub intelligence: i8,
    pub wisdom: i8,
    pub constitution: i8,
    pub charisma: i8,
    /// By its number, which may be one without a name.
    pub sex: i8,
    /// In seconds since 1970.
    pub birth: i64,
    pub weight: i32,
    pub height: i32,
    /// What is added to what level and abilities give: `max_mana` and `max_move`.
    pub more_mana: i16,
    pub more_movement: i16,
    pub most_hit_points: i32,
    /// Less is better.
    pub armor: i16,
    pub hit_bonus: i16,
    pub damage_bonus: i16,
    /// Against paralysis, rods, petrification, breath and spells.
    pub saving_throws: [i16; 5],
    /// Of the bare hands.
    pub dice: i8,
    pub sides: i8,
    pub guild: i32,
}

/// Up to 18 by ones, then ten steps of ten percent, and from 18 with 100 percent on by ones again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strength {
    pub points: i8,
    /// Counts for those with 18 points.
    pub percent: i16,
}

impl Strength {
    fn up(self) -> Strength {
        match (self.points, self.percent) {
            (18, ..100) => Strength {
                percent: self.percent + 10,
                ..self
            },
            _ => Strength {
                points: self.points.wrapping_add(1),
                ..self
            },
        }
    }

    fn down(self) -> Strength {
        match (self.points, self.percent) {
            (18, 1..) => Strength {
                percent: self.percent - 10,
                ..self
            },
            _ => Strength {
                points: self.points.wrapping_sub(1),
                ..self
            },
        }
    }

    /// So many steps up, or down for less than 0.
    pub fn by(self, steps: i64) -> Strength {
        let mut strength = self;
        for _ in 0..steps.unsigned_abs() {
            strength = match steps > 0 {
                true => strength.up(),
                false => strength.down(),
            };
        }
        strength
    }
}

/// The steps that one change makes: no more than 128, which is further than any strength goes.
fn steps(by: i64) -> i64 {
    by.clamp(-128, 128)
}

impl Numbers {
    /// What is seen of these with all that changes them, in any order.
    #[must_use]
    pub fn changed(mut self, changes: impl IntoIterator<Item = Change>) -> Numbers {
        let mut strength = 0;
        for Change { on, by, .. } in changes {
            match On::of(on) {
                On::Strength => strength += steps(by),
                on => self.add(on, by),
            }
        }
        self.strength = self.strength.by(strength);
        self
    }

    fn add(&mut self, on: On, by: i64) {
        let (byte, word, long) = (by as i8, by as i16, by as i32);
        let add_8 = |to: &mut i8| *to = to.wrapping_add(byte);
        let add_16 = |to: &mut i16| *to = to.wrapping_add(word);
        let add_32 = |to: &mut i32| *to = to.wrapping_add(long);
        match on {
            On::Dexterity => add_8(&mut self.dexterity),
            On::Intelligence => add_8(&mut self.intelligence),
            On::Wisdom => add_8(&mut self.wisdom),
            On::Constitution => add_8(&mut self.constitution),
            On::Charisma => add_8(&mut self.charisma),
            // The other one of the two. Whoever is neither has none.
            On::Sex => {
                self.sex = match self.sex {
                    1 => 2,
                    2 => 1,
                    neither => neither,
                }
            }
            On::Age => self.birth = self.birth.wrapping_sub(by.wrapping_mul(YEAR)),
            On::Weight => add_32(&mut self.weight),
            On::Height => add_32(&mut self.height),
            On::MostMana => add_16(&mut self.more_mana),
            On::MostHitPoints => add_32(&mut self.most_hit_points),
            On::MostMovement => add_16(&mut self.more_movement),
            On::Armor => add_16(&mut self.armor),
            On::HitBonus => add_16(&mut self.hit_bonus),
            On::DamageBonus => add_16(&mut self.damage_bonus),
            On::HitAndDamage => {
                add_16(&mut self.hit_bonus);
                add_16(&mut self.damage_bonus);
            }
            On::SavingThrow(which) => add_16(&mut self.saving_throws[which]),
            On::SavingThrows => self.saving_throws.iter_mut().for_each(add_16),
            On::Dice => add_8(&mut self.dice),
            On::Sides => add_8(&mut self.sides),
            On::DiceAndSides => {
                add_8(&mut self.dice);
                add_8(&mut self.sides);
            }
            // The last one, if there are several. Only one item of the game does this.
            On::Guild => self.guild = long,
            On::Strength
            | On::Skill(_)
            | On::Affected
            | On::More
            | On::Resistant
            | On::Immune
            | On::Susceptible
            | On::FlagsOfMore
            | On::Nothing => {}
        }
    }
}

/// How well somebody can do the skill of this number, who has learned it so far, with all that
/// changes it.
pub fn skill(number: usize, learned: u8, changes: impl IntoIterator<Item = Change>) -> u8 {
    let changes = changes.into_iter();
    changes
        .filter(|change| On::of(change.on) == On::Skill(number))
        .fold(learned, |learned, change| {
            learned.wrapping_add(change.by as u8)
        })
}
