//! What something is worth by the numbers of both sides: the conditions and the sums of englogic.c, without
//! the world. [`judging`](super::judging) looks the numbers up.
//!
//! Each is [proved](proofs) to be what the lines of the server give, whatever the numbers are.

#[cfg(kani)]
mod proofs;

/// From here on somebody is good enough for what a paladin does.
const GOOD: i32 = 350;

/// The kinds of blows of the weapons that a monster takes for something to put into a back, when it
/// is one of the things that it can do.
const STABS: std::ops::RangeInclusive<i32> = 5..=9;

/// One of the two in a fight.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Fighter {
    /// The highest that they have in any class.
    pub level: u8,
    /// How quickly they act, by their dexterity.
    pub reaction: i8,
    /// So many fight them.
    pub attackers: usize,
    pub rides: bool,
    pub is_armed: bool,
}

/// How somebody takes a kind of harm.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Takes {
    pub is_immune: bool,
    pub resists: bool,
    pub is_susceptible: bool,
}

/// What else counts for a stab in the back.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Stab {
    pub stands: bool,
    pub fights: bool,
    /// The kind of blows of the weapon in the hand, if there is one.
    pub weapon: Option<i32>,
    pub they_are_huge: bool,
    /// Nothing that pierces hurts them.
    pub they_are_immune: bool,
}

pub(super) fn when(is_so: bool, worth: i32) -> i32 {
    if is_so { worth } else { 0 }
}

pub(super) fn is_good(alignment: i32) -> bool {
    alignment >= GOOD
}

/// How much it hurts: `logic_damage`.
pub(super) fn harm(takes: Takes) -> i32 {
    match takes {
        Takes {
            is_immune: true, ..
        } => 1,
        Takes { resists: true, .. } => 2,
        Takes {
            is_susceptible: true,
            ..
        } => 4,
        _ => 3,
    }
}

/// How seldom somebody with this saving throw saves themselves: `logic_saves`.
pub(super) fn falls_for(takes: Takes, throws: i32) -> i32 {
    if takes.is_immune {
        return 1;
    }
    match throws.max(1) {
        _ if takes.is_susceptible => 3,
        20.. => 3,
        throws => throws / 5 - i32::from(takes.resists),
    }
}

/// Whether they have lost more hit points than a cure gives at least: `logic_cure_light` and the others.
pub(super) fn has_lost(hit_points: i32, most: i32, more_than: i32) -> bool {
    most.saturating_sub(hit_points) > more_than
}

/// `logic_lay_on_hands`, for a paladin of this level who has lost so many hit points.
pub(super) fn lay_hands(alignment: i32, level: u8, missing: i32) -> i32 {
    when(is_good(alignment) && missing >= i32::from(level) * 3, 3)
}

/// Whether they are afraid of who is better than they, unless they are dead already: `logic_fear`.
pub(super) fn fears(level: u8, their_level: u8, they_are_undead: bool) -> bool {
    level > their_level && !they_are_undead
}

/// What it is worth to take a ward from somebody who is not better: `logic_dispel_magic`.
pub(super) fn dispel(level: u8, their_level: u8, has_ward: bool) -> i32 {
    when(level >= their_level && has_ward, 4)
}

/// Whether there is mana and movement for it: `logic_berserk`.
pub(super) fn can_rage(mana: i16, movement: i16) -> bool {
    mana >= 17 && movement >= 17
}

/// Whether they are quick enough to be worth a web: `logic_web`.
pub(super) fn is_quick(movement: i16, most: i16) -> bool {
    movement > most / 4
}

/// `logic_kick`
pub(super) fn kick(one: &Fighter, other: &Fighter, armor: i16) -> i32 {
    let dodges = (10 - i32::from(armor) / 10) * 2 + 50;
    when(has_room(one, 2, other, 2), (100 - dodges).min(75) / 25 + 1)
}

/// `logic_trip`, and `logic_bash` for whoever has a shield.
pub(super) fn topple(one: &Fighter, other: &Fighter) -> i32 {
    let level = i32::from(other.level);
    let stronger = when(level > 12, (level - 10) * 5);
    let likely = 100 - is_eluded(one, other) - stronger;
    when(has_room(one, 3, other, 5), likely.min(75) / 25)
}

/// `logic_backstab`
pub(super) fn stab(one: &Fighter, other: &Fighter, is: Stab) -> i32 {
    let has_weapon = is.weapon.is_some_and(|kind| STABS.contains(&kind));
    let can = is.stands && !is.fights && has_weapon && has_room(one, 0, other, 2);
    when(can && !is.they_are_huge && !is.they_are_immune, 3)
}

/// Whether there is a weapon in the hand of the enemy, and room to strike it away.
pub(super) fn can_disarm(one: &Fighter, other: &Fighter) -> bool {
    one.attackers <= 3 && other.is_armed
}

/// `logic_disarm`. With bare hands it seems easier.
pub(super) fn disarm(one: &Fighter, other: &Fighter) -> i32 {
    let level = i32::from(other.level);
    let stronger = when(level > 20, (level - 18) * 5);
    let bare_hands = when(!one.is_armed, 50);
    let likely = 100 - is_eluded(one, other) - stronger + bare_hands;
    when(can_disarm(one, other), likely.min(75) / 25)
}

/// How likely it is to stun them, by the levels alone: `logic_stun` and `logic_new_skill_saves`.
pub(super) fn stun(one: &Fighter, other: &Fighter, takes: Takes, movement: i16) -> i32 {
    let likely = if takes.is_immune {
        1
    } else if takes.is_susceptible {
        3
    } else {
        stuns_by_level(i32::from(one.level) - i32::from(other.level))
    };
    when(movement >= 30, likely)
}

/// The server reckons it with a power of e, of which no prover here knows anything: 35 times that of 0.055
/// for each level. So this is asked of all that two levels can be apart, whenever it is compiled.
const fn stuns_by_level(higher: i32) -> i32 {
    match higher {
        ..-6 => 0,
        -6..7 => 1,
        7..14 => 2,
        14.. => 3,
    }
}

const _: () = {
    // e to the power of 0.055, by its series.
    let (mut step, mut part, mut n) = (1.0, 1.0, 1.0);
    while n < 15.0 {
        part *= 0.055 / n;
        step += part;
        n += 1.0;
    }
    let (mut above, mut below, mut apart) = (35.0, 35.0, 0);
    while apart <= 255 {
        assert!(stuns_by_level(apart) == quarters(above));
        assert!(stuns_by_level(-apart) == quarters(below));
        (above, below, apart) = (above * step, below / step, apart + 1);
    }

    /// The end of `logic_new_skill_saves`.
    const fn quarters(likely: f64) -> i32 {
        match likely as i32 {
            ..6 => 6 / 25,
            96.. => 95 / 25,
            likely => likely / 25,
        }
    }
};

/// How likely somebody is to get the better of who has so much dexterity, by how likely that is
/// before their feet count (`upper_hand`): `logic_skill_saves`.
pub(super) fn outwit(upper_hand: i32, their_dexterity: u8) -> i32 {
    let by_feet = match their_dexterity {
        0..10 => 5,
        10 => 0,
        11.. => -5,
    };
    (upper_hand + by_feet - 1) / 25
}

/// `logic_holy_warcry`, for a paladin of this level who is so likely to [outwit] them.
pub(super) fn frighten(alignment: i32, level: u8, their_level: u8, outwits: i32) -> i32 {
    let by_level = match i32::from(level) - i32::from(their_level) {
        _ if !is_good(alignment) => return 0,
        20.. => return 3,
        11..20 => 1,
        -5..11 => 0,
        -10..-5 => -1,
        ..-10 => return 0,
    };
    (by_level + outwits).clamp(0, 3)
}

/// Whether there is room for it: so many fight the one at most, and so many the other, who rides nobody.
fn has_room(one: &Fighter, around: usize, other: &Fighter, around_them: usize) -> bool {
    one.attackers <= around && other.attackers <= around_them && !other.rides
}

/// How much quicker the other one is, in percent.
fn is_eluded(one: &Fighter, other: &Fighter) -> i32 {
    50 - i32::from(one.reaction) * 10 + i32::from(other.reaction) * 10
}
