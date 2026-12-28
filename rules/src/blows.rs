//! The numbers of a blow: how likely it hits, how much it hurts, and how many somebody has in a
//! round. They are what `HitOrMiss`, `DamageTrivia`, `PreProcDam`, `WeaponCheck`, `DamApplyProt`,
//! `CriticalDamage` and `get_attack_count` in `src/fight.c` count, without what those draw and say.
//!
//! Where a number would not fit any more it stays at the end, and the server has what C++ leaves
//! open. No blow of the game comes near that.

use crate::flags::{Immunities, Immunity};

/// The last level of a mortal: `MAX_MORT`. What is above does not help to hit.
pub const LAST_OF_MORTALS: u8 = 125;

// ---- Whether it hits -----------------------------------------------------------------------

/// What counts of whoever strikes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Striker {
    pub level: u8,
    /// Of their own, their items and effects: `GET_HITROLL`.
    pub hit_bonus: i16,
    /// As it counts: [`dexterity`](crate::abilities::CutAbilities::dexterity).
    pub dexterity: u8,
    pub sight: Sight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sight {
    Sees,
    /// They are blind, and nothing helps.
    Blind,
    /// They are blind, and their skill to fight so helps them this time.
    Feels,
}

/// What counts of whoever is struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Struck {
    pub level: u8,
    /// Less is better.
    pub armor: i16,
    /// As it counts.
    pub dexterity: u8,
    /// How many fight them.
    pub attackers: u32,
}

/// Below which number of a hundred a blow hits. It is 2 at least, so that everybody hits at times,
/// and can be more than a hundred.
///
/// The more fight somebody, the less room each has.
#[must_use]
pub fn chance_to_hit(striker: Striker, struck: Struck) -> i32 {
    let mine = striker.level.min(LAST_OF_MORTALS) as i32;
    let theirs = struck.level.min(LAST_OF_MORTALS) as i32;
    let levels = (mine - theirs) * 80 / 100;
    let skill = i32::from(striker.hit_bonus) / 5;
    let quickness = striker.dexterity as i32 - struck.dexterity as i32;
    let armor = (i32::from(struck.armor) / 10).clamp(-20, 20);
    let crowd = 4 + struck.attackers.min(1_000_000) as i32;
    let chance = (60 + levels + skill + quickness + armor) * 5 / crowd;
    let chance = match striker.sight {
        Sight::Sees | Sight::Feels => chance,
        Sight::Blind => chance / 2,
    };
    chance.max(2)
}

// ---- How much it hurts ---------------------------------------------------------------------

/// So many parts of a damage, where `of` are the whole.
fn times(damage: i32, parts: i64, of: i64) -> i32 {
    let product = i64::from(damage) * parts / of;
    if product > i32::MAX as i64 {
        i32::MAX
    } else if product < i32::MIN as i64 {
        i32::MIN
    } else {
        product as i32
    }
}

/// What does the harm. Somebody can be [immune](Immunity) to each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harm {
    Fire,
    Cold,
    Electricity,
    Energy,
    Blunt,
    Pierce,
    Slash,
    Acid,
    Poison,
    Drain,
}

impl Harm {
    /// What a weapon, a spell or a skill does, by its number in `src/spells.h`. Of the others no
    /// kind is known, and nothing helps against them.
    #[must_use]
    pub fn of(number: i32) -> Option<Harm> {
        Some(match number {
            // The spells and then the skills, and what weapons, claws and teeth do.
            5 | 18 | 26 | 57 | 81 | 110 | 491 => Harm::Fire,
            159 | 339 => Harm::Fire,
            8 | 20 | 72 | 223 | 493 => Harm::Cold,
            340 => Harm::Cold,
            6 | 10 | 37 | 41 | 58 | 222 | 495 => Harm::Electricity,
            358 => Harm::Electricity,
            22 | 27 | 30 | 70 | 109 | 225 => Harm::Energy,
            146 | 337 => Harm::Energy,
            25 | 74 => Harm::Drain,
            226 | 227 => Harm::Drain,
            32 | 67 | 231 | 494 => Harm::Acid,
            341 => Harm::Acid,
            33 | 34 | 224 => Harm::Poison,
            // A backstab, and thorns; what pierces, stings, stabs, and what is shot.
            48 | 126 | 499 | 504 | 507 | 510 => Harm::Pierce,
            // What slashes, whips, claws and cleaves.
            500 | 501 | 502 | 506 => Harm::Slash,
            // A kick; what hits, pounds, bites, crushes, smashes and smites.
            50 | 497 | 498 | 503 | 505 | 508 | 509 => Harm::Blunt,
            _ => return None,
        })
    }

    #[must_use]
    pub fn immunity(self) -> Immunities {
        match self {
            Harm::Fire => Immunities::FIRE,
            Harm::Cold => Immunities::COLD,
            Harm::Electricity => Immunities::ELEC,
            Harm::Energy => Immunities::ENERGY,
            Harm::Blunt => Immunities::BLUNT,
            Harm::Pierce => Immunities::PIERCE,
            Harm::Slash => Immunities::SLASH,
            Harm::Acid => Immunities::ACID,
            Harm::Poison => Immunities::POISON,
            Harm::Drain => Immunities::DRAIN,
        }
    }

    /// Water conducts, chills, puts out and thins.
    #[must_use]
    pub fn under_water(self, damage: i32) -> i32 {
        match self {
            Harm::Fire | Harm::Acid => damage / 2,
            Harm::Cold | Harm::Electricity => times(damage, 2, 1),
            _ => damage,
        }
    }
}

/// Damage of a kind to somebody: a twentieth for the immune, half for those who resist, and
/// double for the susceptible. Whoever is more than one of them is the first.
#[must_use]
pub fn resisted(damage: i32, harm: Immunities, to: &Immunity) -> i32 {
    if to.immune.has(harm) {
        damage / 20
    } else if to.resistant.has(harm) {
        damage / 2
    } else if to.susceptible.has(harm) {
        times(damage, 2, 1)
    } else {
        damage
    }
}

/// What is left of damage by such a harm.
#[must_use]
pub fn arrives(damage: i32, harm: Option<Harm>, under_water: bool, to: &Immunity) -> i32 {
    let Some(harm) = harm else {
        return damage;
    };
    let damage = if under_water {
        harm.under_water(damage)
    } else {
        damage
    };
    resisted(damage, harm.immunity(), to)
}

/// What keeps harm off somebody, of whatever kind it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wards {
    pub sanctuary: bool,
    pub tolerance: bool,
}

impl Wards {
    /// Of a blow or a spell. Both wards count, one after the other. A monster has more of them.
    #[must_use]
    pub fn soften(self, damage: i32, is_player: bool) -> i32 {
        let damage = if self.sanctuary {
            of_the_warded(damage, is_player)
        } else {
            damage
        };
        if self.tolerance {
            of_the_warded(damage, is_player)
        } else {
            damage
        }
    }

    /// Of what comes from a shield of fire and the like, which hurts by 1 at least.
    #[must_use]
    pub fn soften_shield(self, damage: i32) -> i32 {
        let damage = if self.sanctuary {
            (damage / 2).max(1)
        } else {
            damage
        };
        if self.tolerance {
            (damage / 2).max(1)
        } else {
            damage
        }
    }
}

/// Of a blow, for whoever has one ward.
fn of_the_warded(damage: i32, is_player: bool) -> i32 {
    let less = if is_player {
        times(damage, 2, 3)
    } else {
        damage / 2
    };
    less.max(0)
}

/// How whoever strikes feels. They can be both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Feels {
    /// Whoever has less than 15% of their movement does not hit as hard.
    pub exhausted: bool,
    /// Whoever has less than 15% of their hit points, and 100 at most, fights harder.
    pub desperate: bool,
}

impl Feels {
    #[must_use]
    pub fn of(movement: i16, most_movement: i32, hit_points: i32, most_hit_points: i32) -> Feels {
        Feels {
            exhausted: i64::from(movement) < i64::from(most_movement) * 15 / 100,
            desperate: hit_points < 101
                && i64::from(hit_points) < i64::from(most_hit_points) * 15 / 100,
        }
    }

    fn strike(self, damage: i32) -> i32 {
        let damage = if self.exhausted {
            times(damage, 2, 3)
        } else {
            damage
        };
        if self.desperate {
            times(damage, 3, 2)
        } else {
            damage
        }
    }
}

/// With what somebody strikes, as far as a [skin](Skin) asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum With {
    /// A spell or a skill: it does not have to get through a skin.
    Magic,
    /// A monster, or whoever is in the shape of one, whatever they hold.
    Nature { level: u8 },
    /// The bare hands of a player.
    Hands,
    /// A weapon of a player that makes them hit better by so much, or less if it is below 0.
    Weapon { hit_bonus: i32 },
}

/// The skin of a monster that only a good weapon gets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skin(u8);

impl Skin {
    /// The best of those that somebody has: `IMM_NONMAG` and `IMM_PLUS1` to `IMM_PLUS4`.
    #[must_use]
    pub fn of(immune: Immunities) -> Option<Skin> {
        if immune.has(Immunities::PLUS4) {
            Some(Skin(4))
        } else if immune.has(Immunities::PLUS3) {
            Some(Skin(3))
        } else if immune.has(Immunities::PLUS2) {
            Some(Skin(2))
        } else if immune.has(Immunities::PLUS1) {
            Some(Skin(1))
        } else if immune.has(Immunities::NONMAG) {
            Some(Skin(0))
        } else {
            None
        }
    }

    /// What gets through. A weapon that is not good enough does a twentieth.
    #[must_use]
    pub fn let_through(self, damage: i32, with: With) -> i32 {
        match with {
            With::Magic => damage,
            With::Nature { level } if level > 3 * self.0 + 1 => damage,
            With::Weapon { hit_bonus } if hit_bonus > self.0 as i32 => damage,
            With::Weapon { .. } => damage / 20,
            With::Nature { .. } | With::Hands => 0,
        }
    }
}

/// Whom a blow, a spell or a skill gets to, as far as it counts for the damage.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub wards: Wards,
    pub is_player: bool,
    pub under_water: bool,
    pub immunity: Immunity,
}

/// What is left of a damage when it gets to somebody: `DamageTrivia`. First count their wards, then how
/// whoever strikes feels, then what they are immune to, and then their skin.
///
/// Below 0 it is nothing, but what they wear is still asked how much it takes of it.
#[must_use]
pub fn left_of(damage: i32, by: Feels, number: i32, with: With, to: &Target) -> i32 {
    let damage = by.strike(to.wards.soften(damage, to.is_player));
    let damage = arrives(damage, Harm::of(number), to.under_water, &to.immunity);
    match Skin::of(to.immunity.immune) {
        Some(skin) => skin.let_through(damage, with),
        None => damage,
    }
}

/// How well a blow lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    Plain,
    /// Half as much again.
    Critical,
    /// Double.
    Severe,
}

impl Landing {
    /// By a number from 1 to 60. What does no damage lands plainly.
    #[must_use]
    pub fn drawn(number: i32, damage: i32) -> Landing {
        match number {
            50 if damage > 0 => Landing::Critical,
            55 if damage > 0 => Landing::Severe,
            _ => Landing::Plain,
        }
    }

    #[must_use]
    pub fn damage(self, damage: i32) -> i32 {
        match self {
            Landing::Plain => damage,
            Landing::Critical => times(damage, 3, 2),
            Landing::Severe => times(damage, 2, 1),
        }
    }
}

// ---- How many ------------------------------------------------------------------------------

/// What makes the blows of a round more or less.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// For this round only.
    pub bonus: i32,
    pub hasty: bool,
    pub slow: bool,
}

/// The blows of a monster in a round. How hasty or slow it is does not count.
#[must_use]
pub fn blows_of_a_monster(own: i16, bonus: i16) -> i32 {
    i32::from(own).max(1) + i32::from(bonus)
}

/// The blows of a player in a round, who has so many of their own.
#[must_use]
pub fn blows_of_a_player(own: i32, pace: Pace) -> i32 {
    let hasty = if pace.hasty {
        own.saturating_add((own >> 1).clamp(1, 2))
    } else {
        own
    };
    let all = hasty.saturating_add(pace.bonus);
    if pace.slow {
        all / 2 + i32::from(all % 2 != 0)
    } else {
        all
    }
}

/// With what somebody strikes who can strike with both hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TwoHands {
    /// How well they have learned it, in percent.
    pub learned: u8,
    pub dexterity: u8,
    /// They are of one class only.
    pub is_pure: bool,
    /// There is no weapon in the off hand.
    pub is_empty: bool,
}

/// The off hand in one round. It strikes after a blow of the main hand, if it is ready and the draw
/// goes well.
///
/// Whoever misses is to lose the next blow, too. But the server counts below 0 if it was the last
/// one, and then the off hand is ready after each blow for the rest of the round. This is so here,
/// too: it is for the owner of the game to say how strong two weapons are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OffHand {
    /// So many blows are left, or [`OffHand::WITHOUT_END`].
    left: i32,
    chance: i32,
}

impl OffHand {
    const WITHOUT_END: i32 = -1;

    /// Of somebody who cannot do it.
    pub const NONE: OffHand = OffHand { left: 0, chance: 0 };

    /// With so many blows of the main hand in the round.
    #[must_use]
    pub fn of(first: i32, hands: TwoHands) -> OffHand {
        if first <= 0 {
            return OffHand::NONE;
        }
        let left = if hands.is_pure {
            first / 2
        } else if first > 2 {
            2
        } else {
            1
        };
        let nimble = (hands.dexterity as i32 - 12) * 3;
        let mut chance = (nimble + hands.learned as i32).clamp(0, 95);
        if first == 1 || first == 3 {
            chance /= 2;
        }
        if hands.is_empty {
            chance /= 2;
        }
        OffHand { left, chance }
    }

    /// Whether there is a draw for it after this blow of the main hand.
    #[must_use]
    pub fn is_ready(self) -> bool {
        self.left != 0
    }

    /// It strikes if a draw from 1 to 100 is below this.
    #[must_use]
    pub fn chance(self) -> i32 {
        self.chance
    }

    /// What is left of it after such a draw.
    #[must_use]
    pub fn after(self, strikes: bool) -> OffHand {
        let left = if self.left <= 0 {
            self.left
        } else if strikes {
            self.left - 1
        } else if self.left == 1 {
            OffHand::WITHOUT_END
        } else {
            self.left - 2
        };
        OffHand {
            left,
            chance: self.chance,
        }
    }
}

/// For every number that the fields hold.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// No blow is sure to miss, and nothing overflows on the way.
    #[kani::proof]
    fn everybody_hits_at_times() {
        let sights = [Sight::Sees, Sight::Blind, Sight::Feels];
        let which: usize = kani::any();
        kani::assume(which < sights.len());
        let striker = Striker {
            level: kani::any(),
            hit_bonus: kani::any(),
            dexterity: kani::any(),
            sight: sights[which],
        };
        let struck = Struck {
            level: kani::any(),
            armor: kani::any(),
            dexterity: kani::any(),
            attackers: kani::any(),
        };
        // More than a hundred and twenty-seven do not find room.
        kani::assume(struck.attackers < 128);
        let chance = chance_to_hit(striker, struck);
        assert!(chance >= 2);
        kani::cover!(chance == 2);
        kani::cover!(chance > 100);
    }

    /// The roll determines the words even when rounding or the upper
    /// bound makes two amounts equal. Check both decisions separately.
    fn landed(amount: impl FnOnce(Landing, i32) -> i32) {
        let roll: i32 = kani::any();
        let hit: i32 = kani::any();
        let landing = Landing::drawn(roll, hit);
        let half = hit > 0 && roll == 50;
        let twice = hit > 0 && roll == 55;
        kani::cover!(half && hit == 1, "a critical hit for one");
        kani::cover!(twice && hit == i32::MAX, "no room for more");
        kani::cover!(roll == 55 && hit == 0, "no wound");
        kani::cover!(roll == 1 && hit > 0, "plain");

        assert!((landing == Landing::Critical) == half);
        assert!((landing == Landing::Severe) == twice);
        let extra = if half {
            hit / 2
        } else if twice {
            hit
        } else {
            0
        };
        assert!(amount(landing, hit) == hit.saturating_add(extra));
    }

    #[kani::proof]
    fn only_two_rolls_add_to_a_blow() {
        landed(Landing::damage);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn rounding_a_critical_hit_up_is_noticed() {
        landed(|how, hit| {
            let up = how == Landing::Critical && hit % 2 != 0;
            how.damage(hit).saturating_add(i32::from(up))
        });
    }

    fn any_immunity() -> Immunity {
        Immunity {
            resistant: Immunities(kani::any()),
            immune: Immunities(kani::any()),
            susceptible: Immunities(kani::any()),
        }
    }

    /// Whatever somebody is, no harm turns into good, and nothing more than doubles it.
    #[kani::proof]
    fn harm_stays_harm() {
        let damage: i32 = kani::any();
        kani::assume(damage >= 0);
        let harm = Immunities(kani::any());
        let left = resisted(damage, harm, &any_immunity());
        assert!(0 <= left && left as i64 <= 2 * damage as i64);
        kani::cover!(left > damage);
        kani::cover!(left == 0 && damage > 0);
    }

    /// Both wards together never add to it, and a shield hurts by 1 at least.
    #[kani::proof]
    fn wards_only_help() {
        let wards = Wards {
            sanctuary: kani::any(),
            tolerance: kani::any(),
        };
        let damage: i32 = kani::any();
        kani::assume(0 <= damage && damage <= i32::MAX / 2);
        let left = wards.soften(damage, kani::any());
        assert!(0 <= left && left <= damage);
        kani::cover!(left < damage);
        if damage > 0 {
            let left = wards.soften_shield(damage);
            assert!(1 <= left && left <= damage);
            kani::cover!(left < damage);
        }
    }

    /// A better weapon does as much at least, and no skin stops magic.
    #[kani::proof]
    fn a_better_weapon_is_better() {
        let Some(skin) = Skin::of(Immunities(kani::any())) else {
            return;
        };
        let damage: i32 = kani::any();
        kani::assume(damage >= 0);
        let (worse, better): (i32, i32) = (kani::any(), kani::any());
        kani::assume(worse <= better);
        let with = |hit_bonus| skin.let_through(damage, With::Weapon { hit_bonus });
        assert!(with(worse) <= with(better));
        assert!(skin.let_through(damage, With::Magic) == damage);
        kani::cover!(with(worse) < with(better));
    }

    /// Whoever has a blow and loses none by a bonus below 0 has one, however slow they are.
    #[kani::proof]
    fn nobody_is_too_slow_to_strike() {
        let own: i32 = kani::any();
        let pace = Pace {
            bonus: kani::any(),
            hasty: kani::any(),
            slow: kani::any(),
        };
        kani::assume(own >= 1 && pace.bonus >= 0);
        let blows = blows_of_a_player(own, pace);
        assert!(blows >= 1);
        let quick = Pace {
            slow: false,
            ..pace
        };
        assert!(blows <= blows_of_a_player(own, quick));
        kani::cover!(pace.slow && blows == 1);
    }

    /// The other hand has no more blows than the first at the beginning, and fewer after each draw,
    /// unless its last one misses.
    #[kani::proof]
    fn the_other_hand_ends_unless_its_last_blow_misses() {
        let blows: i32 = kani::any();
        let hands = TwoHands {
            learned: kani::any(),
            dexterity: kani::any(),
            is_pure: kani::any(),
            is_empty: kani::any(),
        };
        let hand = OffHand::of(blows, hands);
        assert!(hand.left >= 0 && hand.left <= blows.max(0));
        assert!(hand.chance >= 0 && hand.chance <= 95);
        let left: i32 = kani::any();
        kani::assume(left >= 1);
        let strikes = kani::any();
        let after = OffHand { left, ..hand }.after(strikes);
        let is_endless = !strikes && left == 1;
        assert!(after.is_ready() || after.left == 0);
        assert!(is_endless == (after.left == OffHand::WITHOUT_END));
        assert!(is_endless || (after.left >= 0 && after.left < left));
        kani::cover!(is_endless);
        kani::cover!(!after.is_ready());
        kani::cover!(hands.is_pure && hand.is_ready());
    }
}
