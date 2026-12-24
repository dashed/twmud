//! How much somebody can have of hit points, mana and movement, and how much of it comes back in
//! an hour: limits.c, and the three `..._gain` in periodic.c.
//!
//! This is only arithmetic with a [`Body`]. Its numbers are as wide as those of a save or of a file of
//! the world, so any of them may come out of one that is damaged. The proofs below say that nothing
//! overflows for any of them.

use crate::class::{Class, Classes};
use crate::random::Random;
use crate::world::code::{Coded, Sector};
use crate::world::flags::{AffectFlags, MonsterFlags};
use rules::position::Position;

const ELF: i16 = 1;
const DWARF: i16 = 2;

/// Somebody, as far as it matters for how they recover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Not in the shape of a monster: the server's `!IS_NPC`.
    pub is_player: bool,
    pub flags: MonsterFlags,
    pub affected: AffectFlags,
    pub position: Coded<Position>,
    pub classes: Classes,
    /// The highest of a player, or that of a monster's file.
    pub level: u8,
    pub race: i16,
    /// In years.
    pub age: i16,
    /// As it counts in play, within what the race allows.
    pub constitution: u8,
    /// How well they can meditate, in percent.
    pub meditation: u8,
    pub is_hungry: bool,
    pub is_thirsty: bool,
    pub sector: Coded<Sector>,
    pub is_outside: bool,
    /// What they can have before age and classes count.
    pub most_hit_points: i32,
    pub more_mana: i16,
    pub more_movement: i16,
}

/// What comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gain {
    pub points: i32,
    /// Druids and rangers feel stronger in the wild, and read so.
    pub feels_at_home: bool,
}

/// What changes with age: `graf`. From 15 on it goes from one value to the next every 15 years. From
/// 60 on it goes on for 40 years, and so twice as far as the sixth.
fn by_age(age: i16, values: [i32; 7]) -> i32 {
    let age = i32::from(age);
    let [young, at_15, at_30, at_45, at_60, at_80, old] = values;
    match age {
        ..15 => young,
        15..30 => at_15 + (age - 15) * (at_30 - at_15) / 15,
        30..45 => at_30 + (age - 30) * (at_45 - at_30) / 15,
        45..60 => at_45 + (age - 45) * (at_60 - at_45) / 15,
        60..=100 => at_60 + (age - 60) * (at_80 - at_60) / 20,
        _ => old,
    }
}

impl Body {
    fn is(&self, class: Class) -> bool {
        self.classes.set.has(class)
    }

    /// Whether a player is behind it, also one in another shape: `IS_PC`.
    pub fn is_played(&self) -> bool {
        self.is_player || self.flags.has(MonsterFlags::POLYSELF)
    }

    /// Whether they recover as players do. A shifter does so in every shape.
    fn recovers_as_a_player(&self) -> bool {
        self.is_player || self.flags.has(MonsterFlags::SHIFTER)
    }

    fn is_in(&self, position: Position) -> bool {
        self.position == position.into()
    }

    fn is_starved(&self) -> bool {
        self.is_hungry || self.is_thirsty
    }

    fn is_in_the_wild(&self) -> bool {
        use Sector::{Field, Forest, Hills, Mountain};
        matches!(self.sector.known(), Some(Field | Forest | Hills | Mountain))
    }

    fn casts_much(&self) -> bool {
        self.is(Class::Mage)
            || self.is(Class::Cleric)
            || self.is(Class::Druid)
            || self.is(Class::Shifter)
            || self.is(Class::Psionicist)
            || self.is(Class::Paladin)
    }

    /// `mana_limit`. The first of the classes in this order counts, with its level.
    pub fn most_mana(&self) -> i32 {
        const MANA: [(Class, i32); 9] = [
            (Class::Mage, 10),
            (Class::Cleric, 8),
            (Class::Psionicist, 8),
            (Class::Bard, 7),
            (Class::Druid, 6),
            (Class::Paladin, 5),
            (Class::Ranger, 4),
            (Class::Shifter, 6),
            (Class::Monk, 7),
        ];
        let mut most = 100;
        for (class, each_level) in MANA {
            if self.is(class) {
                most += i32::from(self.classes.levels.of(class)) * each_level;
                break;
            }
        }
        most + i32::from(self.more_mana)
    }

    /// `hit_limit`: at least 1, whatever they wear. No login cuts what a save has, so it can be the
    /// largest number that there is, and more than that is none. The server's sum overflows then.
    pub fn most_hit_points(&self) -> i32 {
        let by_age = if self.is_player && !self.flags.has(MonsterFlags::SHIFTER) {
            by_age(self.age, [2, 4, 17, 14, 8, 4, 3])
        } else {
            0
        };
        self.most_hit_points.saturating_add(by_age).max(1)
    }

    /// `move_limit`.
    pub fn most_movement(&self) -> i32 {
        let mut most = if self.is_played() {
            let mut levels = 0;
            for level in self.classes.levels.0 {
                levels += i32::from(level);
            }
            100 + i32::from(self.age) + levels
        } else {
            i32::from(self.more_movement)
        };
        if self.flags.has(MonsterFlags::STEED) {
            most *= 2;
        }
        most += match self.race {
            DWARF => -30,
            ELF => 25,
            _ => 0,
        };
        most + i32::from(self.more_movement)
    }

    /// `mana_gain`.
    pub fn mana_gain(&self, random: &mut impl Random) -> i32 {
        let is_monster = !self.is_played() && !self.flags.has(MonsterFlags::SHIFTER);
        let by = if is_monster {
            i32::from(self.level)
        } else {
            i32::from(self.age)
        };
        let mut gain = (by * 3 / 5).max(5);
        if self.is_in(Position::Sleeping) {
            gain += gain;
        } else if self.is_in(Position::Resting) {
            gain += gain >> 1;
        } else if self.is_in(Position::Sitting) {
            gain += gain >> 2;
        } else if self.is_in(Position::Standing) {
            gain += gain >> 6;
        }
        if self.casts_much() {
            gain += gain;
        }
        if self.affected.has(AffectFlags::POISON) {
            gain >>= 2;
        }
        if self.is_starved() || self.flags.has(MonsterFlags::IT) && self.is_played() {
            gain >>= 2;
        }
        if self.is_in_the_wild() {
            if self.is(Class::Druid) {
                gain = self.most_mana() / 4;
            }
            if self.is(Class::Ranger) {
                gain += gain >> 3;
            }
        }
        gain + self.meditated(random)
    }

    /// `hit_gain`.
    pub fn hit_gain(&self, random: &mut impl Random) -> Gain {
        let mut gain = if self.recovers_as_a_player() {
            let rested = if self.is_in(Position::Fighting) {
                0
            } else {
                by_age(self.age, [2, 5, 10, 18, 6, 4, 2])
            };
            rested + self.more_at_rest(rested)
        } else {
            let slowly =
                self.affected.has(AffectFlags::CHARM) || self.flags.has(MonsterFlags::POLYSELF);
            let (least, most) = match self.level {
                _ if slowly => (3, 6),
                ..10 => (3, 6),
                10..20 => (5, 15),
                20..30 => (7, 25),
                30..40 => (10, 40),
                40.. => (15, 65),
            };
            random.number(least, most)
        };
        if self.race == DWARF {
            gain += 3;
        }
        if self.is_starved() || self.flags.has(MonsterFlags::IT) && !self.is_played() {
            gain >>= 2;
        }
        let mut feels_at_home = false;
        if self.is_in_the_wild() || self.sector == Sector::Desert.into() {
            if self.is(Class::Druid) {
                gain = self.most_hit_points() / 4;
                feels_at_home = true;
            }
            if self.is(Class::Ranger) {
                gain += gain >> 3;
                feels_at_home = true;
            }
        }
        gain += self.meditated(random);
        if self.affected.has(AffectFlags::REGENERATE) {
            gain *= 2;
        }
        Gain {
            points: gain,
            feels_at_home,
        }
    }

    /// `move_gain`.
    pub fn movement_gain(&self, random: &mut impl Random) -> i32 {
        let mut gain = if !self.is_played() {
            if self.flags.has(MonsterFlags::STEED) {
                50
            } else {
                25
            }
        } else {
            let rested = if self.is_in(Position::Fighting) {
                0
            } else {
                5 + i32::from(self.constitution)
            };
            rested + self.more_at_rest(rested)
        };
        if self.race == DWARF {
            gain += 8;
        }
        if self.affected.has(AffectFlags::POISON) {
            gain >>= 2;
        }
        if self.is_starved() || self.flags.has(MonsterFlags::IT) && !self.is_played() {
            gain >>= 2;
        }
        if self.is_outside {
            if self.is(Class::Druid) {
                gain = self.most_movement() / 4;
            }
            if self.is(Class::Ranger) {
                gain += gain >> 3;
            }
        }
        gain + self.meditated(random)
    }

    fn more_at_rest(&self, gain: i32) -> i32 {
        if self.is_in(Position::Sleeping) {
            gain >> 1
        } else if self.is_in(Position::Resting) {
            gain >> 2
        } else if self.is_in(Position::Sitting) {
            gain >> 3
        } else {
            0
        }
    }

    /// What a psionicist or a monk gets by meditating in the wild: `CheckMeditating`.
    fn meditated(&self, random: &mut impl Random) -> i32 {
        let can = self.is(Class::Psionicist) || self.is(Class::Monk);
        let rests = self.is_in(Position::Resting) || self.is_in(Position::Sitting);
        if !can || !self.affected.has(AffectFlags::MEDITATE) || !rests || !self.is_in_the_wild() {
            return 0;
        }
        if i32::from(self.meditation) <= random.number(1, 101) || self.level == 0 {
            return 0;
        }
        let part = if random.number(1, 2) == 2 { 4 } else { 7 };
        i32::from(self.level) / part
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::class::{ClassSet, Levels};

    /// Anybody that a save, a file of the world, and all that they are under can make.
    fn anybody() -> Body {
        Body {
            is_player: kani::any(),
            flags: MonsterFlags(kani::any()),
            affected: AffectFlags(kani::any()),
            position: Coded::from_number(kani::any()),
            classes: Classes {
                set: ClassSet(kani::any()),
                levels: Levels(kani::any()),
            },
            level: kani::any(),
            race: kani::any(),
            age: kani::any(),
            constitution: kani::any(),
            meditation: kani::any(),
            is_hungry: kani::any(),
            is_thirsty: kani::any(),
            sector: Coded::from_number(kani::any()),
            is_outside: kani::any(),
            most_hit_points: kani::any(),
            more_mana: kani::any(),
            more_movement: kani::any(),
        }
    }

    /// Whatever a generator can draw.
    struct Anything;

    impl Random for Anything {
        fn number(&mut self, from: i32, to: i32) -> i32 {
            assert!(from <= to);
            kani::any_where(|drawn| from <= *drawn && *drawn <= to)
        }

        fn dice(&mut self, _: i32, _: i32) -> i32 {
            unreachable!("nothing here throws dice")
        }

        fn number_range(&mut self, _: i32, _: i32) -> i32 {
            unreachable!("nothing here asks the other generator")
        }
    }

    /// What age gives is never less than 0, nor more than anywhere in the server's two tables.
    #[kani::proof]
    fn age_gives_within_the_tables() {
        let age = kani::any();
        let recovers = by_age(age, [2, 5, 10, 18, 6, 4, 2]);
        let can_have = by_age(age, [2, 4, 17, 14, 8, 4, 3]);
        kani::cover!(age == 100, "the last year on the slope");
        assert!((0..=18).contains(&recovers));
        assert!((0..=17).contains(&can_have));
    }

    // Kani shows of each sum and product in these that it does not overflow.

    #[kani::proof]
    fn every_limit_is_a_number() {
        let who = anybody();
        let most = who.most_hit_points();
        kani::cover!(who.most_hit_points == i32::MAX && most == i32::MAX, "all");
        assert!(most >= 1 && most >= who.most_hit_points);
        assert!(most == 1 || i64::from(most) <= i64::from(who.most_hit_points) + 17);
        // The most mana can be more than the 16 bits that the server has for what somebody has.
        assert!(who.most_mana() <= 100 + 10 * 255 + i32::from(i16::MAX));
        let oldest = 100 + i32::from(i16::MAX) + 11 * 255;
        assert!(who.most_movement() <= 2 * oldest + 25 + i32::from(i16::MAX));
    }

    #[kani::proof]
    fn every_gain_of_hit_points_is_a_number() {
        let who = anybody();
        let gain = who.hit_gain(&mut Anything);
        kani::cover!(
            gain.points > 1 << 29,
            "a druid of whom a save says too much"
        );
        assert!(gain.points >= 0);
    }

    /// And it takes nothing from whoever can have 0 or more.
    #[kani::proof]
    fn every_gain_of_mana_is_a_number() {
        let who = anybody();
        let gain = who.mana_gain(&mut Anything);
        kani::cover!(gain > 30_000, "a very old one");
        kani::cover!(gain < 0, "a druid who can have less than none");
        assert!(gain >= 0 || who.most_mana() < 0);
    }

    /// The same.
    #[kani::proof]
    fn every_gain_of_movement_is_a_number() {
        let who = anybody();
        let gain = who.movement_gain(&mut Anything);
        kani::cover!(gain > 200, "a druid");
        kani::cover!(gain < 0, "a druid who can have less than none");
        assert!(gain >= 0 || who.most_movement() < 0);
    }
}
