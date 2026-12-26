//! The numbers of a character that effects and worn items change.
//!
//! A character has their own ones, and what is seen is worked out from these and from all that
//! changes them now. So whatever was put on and taken off before, and in which order, nothing of it
//! can stay behind.

use super::change::{Change, On};
use crate::abilities::heaviest_weapon;

/// Seconds that pass while a year does in the game: `SECS_PER_MUD_YEAR`.
pub const YEAR: i64 = 12 * 30 * 24 * 75;

/// Everything but the skills, which are in [`skill`].
///
/// They go round at the ends of their types, as those of the server do, but strength does not. What
/// can be worn at once does not get to the ends of the others.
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
    /// When they were born, in seconds since 1970.
    pub born: i64,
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
            _ if self.points < 127 => Strength {
                points: self.points + 1,
                ..self
            },
            // The number does not go round. What somebody shows ends at 25 anyway.
            _ => self,
        }
    }

    fn down(self) -> Strength {
        match (self.points, self.percent) {
            (18, 1..) => Strength {
                percent: self.percent - 10,
                ..self
            },
            _ if self.points > -128 => Strength {
                points: self.points - 1,
                ..self
            },
            _ => self,
        }
    }

    /// So many steps up, or down for less than 0.
    pub fn by(self, steps: i64) -> Strength {
        let mut strength = self;
        let mut left = steps;
        while left > 0 {
            strength = strength.up();
            left -= 1;
        }
        while left < 0 {
            strength = strength.down();
            left += 1;
        }
        strength
    }

    /// The strength from which so many steps lead to one with the points of this one. For more than 100
    /// steps down or 140 up there may be none, since a strength ends at 127 and at -128.
    /// The way back is not always the way there. Two steps down from 20 are 18, and two up from 18
    /// are 18 and 20 percent: it takes 18 and 100 percent to be at 20 again.
    pub fn before(self, steps: i64) -> Strength {
        let mut before = self.by(0i64.wrapping_sub(steps));
        let mut after = before.by(steps);
        while after.points < self.points {
            before = before.up();
            after = after.up();
        }
        while after.points > self.points {
            before = before.down();
            after = after.down();
        }
        before
    }
}

/// The steps of strength that one change makes: no more than 128, which is further than any strength
/// goes.
fn steps(change: Change) -> i64 {
    match (On::of(change.on), change.by) {
        (On::Strength, ..-128) => -128,
        (On::Strength, by @ -128..=128) => by,
        (On::Strength, _) => 128,
        _ => 0,
    }
}

/// So many steps of strength do all of these make together: those that [`Numbers::changed`] takes.
fn strength_steps(changes: &[Change]) -> i64 {
    let mut all: i64 = 0;
    let mut at = 0;
    while at < changes.len() {
        all = all.wrapping_add(steps(changes[at]));
        at += 1;
    }
    all
}

/// The other one of the two. Whoever is neither has none.
const fn other_sex(sex: i8) -> i8 {
    match sex {
        1 => 2,
        2 => 1,
        neither => neither,
    }
}

/// Whether all of these together give somebody the other sex.
fn turn(changes: &[Change]) -> bool {
    let mut turned = false;
    let mut at = 0;
    while at < changes.len() {
        if let On::Sex = On::of(changes[at].on) {
            turned = !turned;
        }
        at += 1;
    }
    turned
}

impl Numbers {
    /// Whether they are called "she", and have the titles of a woman. Everybody is who is neither a man
    /// nor without a sex: a save can hold any number.
    #[must_use]
    pub fn is_woman(&self) -> bool {
        self.sex != 0 && self.sex != 1
    }

    /// What is seen of these with all that changes them, in any order.
    #[must_use]
    pub fn changed(self, changes: &[Change]) -> Numbers {
        let mut numbers = self;
        let mut strength: i64 = 0;
        let mut at = 0;
        while at < changes.len() {
            let change = changes[at];
            numbers.add(On::of(change.on), change.by);
            strength = strength.wrapping_add(steps(change));
            at += 1;
        }
        numbers.strength = numbers.strength.by(strength);
        numbers
    }

    /// The own numbers of a monster who has just put on a weapon of this weight, if these were theirs
    /// and all of this changes them now: `GiveMinStrToWield` in db.relate.c.
    ///
    /// Whatever their strength was, it is seen as 16 from now on, or as much more as the weapon needs,
    /// up to 26.
    #[must_use]
    pub fn armed(self, weight: i32, changes: &[Change]) -> Numbers {
        let seen = self.changed(changes).strength;
        let mut needs = Strength { points: 16, ..seen };
        while needs.points <= 25 && weight > heaviest_weapon(needs) {
            needs.points += 1;
        }
        if needs.points == seen.points {
            return self;
        }
        Numbers {
            strength: needs.before(strength_steps(changes)),
            ..self
        }
    }

    /// The own numbers of somebody who is seen like this from now on, if these were theirs and they were
    /// seen like that. All of this changes them, before and after, and counts in what is seen. So nothing is
    /// left of it when it ends.
    ///
    /// Their guild stays. Strength has the points that are wanted, and maybe other percents: see
    /// [`Strength::before`].
    #[must_use]
    pub fn seen_as(self, was: Numbers, now: Numbers, changes: &[Change]) -> Numbers {
        const fn byte(own: i8, was: i8, now: i8) -> i8 {
            own.wrapping_add(now.wrapping_sub(was))
        }
        const fn word(own: i16, was: i16, now: i16) -> i16 {
            own.wrapping_add(now.wrapping_sub(was))
        }
        const fn long(own: i32, was: i32, now: i32) -> i32 {
            own.wrapping_add(now.wrapping_sub(was))
        }
        let mut saving_throws = self.saving_throws;
        let mut which = 0;
        while which < saving_throws.len() {
            let (own, was, now) = (
                saving_throws[which],
                was.saving_throws[which],
                now.saving_throws[which],
            );
            saving_throws[which] = word(own, was, now);
            which += 1;
        }
        let is_as_strong = was.strength.points == now.strength.points
            && was.strength.percent == now.strength.percent;
        Numbers {
            strength: if is_as_strong {
                self.strength
            } else {
                now.strength.before(strength_steps(changes))
            },
            dexterity: byte(self.dexterity, was.dexterity, now.dexterity),
            intelligence: byte(self.intelligence, was.intelligence, now.intelligence),
            wisdom: byte(self.wisdom, was.wisdom, now.wisdom),
            constitution: byte(self.constitution, was.constitution, now.constitution),
            charisma: byte(self.charisma, was.charisma, now.charisma),
            weight: long(self.weight, was.weight, now.weight),
            height: long(self.height, was.height, now.height),
            more_mana: word(self.more_mana, was.more_mana, now.more_mana),
            more_movement: word(self.more_movement, was.more_movement, now.more_movement),
            most_hit_points: long(
                self.most_hit_points,
                was.most_hit_points,
                now.most_hit_points,
            ),
            armor: word(self.armor, was.armor, now.armor),
            hit_bonus: word(self.hit_bonus, was.hit_bonus, now.hit_bonus),
            damage_bonus: word(self.damage_bonus, was.damage_bonus, now.damage_bonus),
            saving_throws,
            dice: byte(self.dice, was.dice, now.dice),
            sides: byte(self.sides, was.sides, now.sides),
            sex: if turn(changes) {
                other_sex(now.sex)
            } else {
                now.sex
            },
            born: self.born.wrapping_add(now.born.wrapping_sub(was.born)),
            guild: self.guild,
        }
    }

    /// All but strength and the skills.
    fn add(&mut self, on: On, by: i64) {
        let (byte, word, long) = (by as i8, by as i16, by as i32);
        match on {
            On::Dexterity => self.dexterity = self.dexterity.wrapping_add(byte),
            On::Intelligence => self.intelligence = self.intelligence.wrapping_add(byte),
            On::Wisdom => self.wisdom = self.wisdom.wrapping_add(byte),
            On::Constitution => self.constitution = self.constitution.wrapping_add(byte),
            On::Charisma => self.charisma = self.charisma.wrapping_add(byte),
            On::Sex => self.sex = other_sex(self.sex),
            On::Age => self.born = self.born.wrapping_sub(by.wrapping_mul(YEAR)),
            On::Weight => self.weight = self.weight.wrapping_add(long),
            On::Height => self.height = self.height.wrapping_add(long),
            On::MostMana => self.more_mana = self.more_mana.wrapping_add(word),
            On::MostHitPoints => self.most_hit_points = self.most_hit_points.wrapping_add(long),
            On::MostMovement => self.more_movement = self.more_movement.wrapping_add(word),
            On::Armor => self.armor = self.armor.wrapping_add(word),
            On::HitBonus => self.hit_bonus = self.hit_bonus.wrapping_add(word),
            On::DamageBonus => self.damage_bonus = self.damage_bonus.wrapping_add(word),
            On::HitAndDamage => {
                self.hit_bonus = self.hit_bonus.wrapping_add(word);
                self.damage_bonus = self.damage_bonus.wrapping_add(word);
            }
            On::SavingThrow(which) => {
                self.saving_throws[which] = self.saving_throws[which].wrapping_add(word)
            }
            On::SavingThrows => {
                let mut which = 0;
                while which < self.saving_throws.len() {
                    self.saving_throws[which] = self.saving_throws[which].wrapping_add(word);
                    which += 1;
                }
            }
            On::Dice => self.dice = self.dice.wrapping_add(byte),
            On::Sides => self.sides = self.sides.wrapping_add(byte),
            On::DiceAndSides => {
                self.dice = self.dice.wrapping_add(byte);
                self.sides = self.sides.wrapping_add(byte);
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
            | On::Weapon
            | On::Food
            | On::Page
            | On::Poison
            | On::Nothing => {}
        }
    }
}

/// How well somebody can do the skill of this number, who has learned it so far, with all that
/// changes it. The sum can be less than nothing or more than 255. It is made first, and cut then, so
/// no order matters.
pub fn skill(number: usize, learned: u8, changes: &[Change]) -> u8 {
    let mut sum = learned as i64;
    let mut at = 0;
    while at < changes.len() {
        let change = changes[at];
        if let On::Skill(its) = On::of(change.on)
            && its == number
        {
            sum = sum.wrapping_add(change.by);
        }
        at += 1;
    }
    match sum {
        ..0 => 0,
        0..=255 => sum as u8,
        _ => 255,
    }
}
