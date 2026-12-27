//! With what somebody is hurt, and how the server numbers it.

use crate::skills::{Aura, Skill};

/// How somebody strikes, with a weapon or without: `attack_hit_text`, and the numbers `TYPE_HIT` to
/// `TYPE_RANGEWEAPON` in spells.h.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Strike {
    /// With bare hands.
    Hit,
    Pound,
    Pierce,
    Slash,
    Whip,
    Claw,
    Bite,
    Sting,
    Crush,
    Cleave,
    Stab,
    Smash,
    Smite,
    /// With something that is shot or thrown.
    Impale,
}

impl Strike {
    pub const ALL: [Strike; 14] = [
        Strike::Hit,
        Strike::Pound,
        Strike::Pierce,
        Strike::Slash,
        Strike::Whip,
        Strike::Claw,
        Strike::Bite,
        Strike::Sting,
        Strike::Crush,
        Strike::Cleave,
        Strike::Stab,
        Strike::Smash,
        Strike::Smite,
        Strike::Impale,
    ];

    /// By the last of the four values of a weapon: `Getw_type`. One that is on no list hits.
    pub fn of_weapon(value: i32) -> Strike {
        match value {
            0 => Strike::Pound,
            1 => Strike::Crush,
            2 => Strike::Smash,
            3 => Strike::Smite,
            4 => Strike::Whip,
            5 => Strike::Stab,
            6 => Strike::Pierce,
            7 => Strike::Claw,
            8 => Strike::Bite,
            9 => Strike::Sting,
            10 => Strike::Slash,
            11 => Strike::Cleave,
            12 => Strike::Impale,
            _ => Strike::Hit,
        }
    }

    /// The word for what I do, and for what somebody else does.
    pub fn words(self) -> (&'static str, &'static str) {
        match self {
            Strike::Hit => ("hit", "hits"),
            Strike::Pound => ("pound", "pounds"),
            Strike::Pierce => ("pierce", "pierces"),
            Strike::Slash => ("slash", "slashes"),
            Strike::Whip => ("whip", "whips"),
            Strike::Claw => ("claw", "claws"),
            Strike::Bite => ("bite", "bites"),
            Strike::Sting => ("sting", "stings"),
            Strike::Crush => ("crush", "crushes"),
            Strike::Cleave => ("cleave", "cleaves"),
            Strike::Stab => ("stab", "stabs"),
            Strike::Smash => ("smash", "smashes"),
            Strike::Smite => ("smite", "smites"),
            Strike::Impale => ("impale", "impales"),
        }
    }
}

/// What a dragon breathes: `SPELL_FIRE_BREATH` to `SPELL_LIGHTNING_BREATH`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Breath {
    Fire,
    PoisonGas,
    Frost,
    Acid,
    Lightning,
}

/// With what somebody is hurt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Means {
    Strike(Strike),
    /// A spell, or a skill that is no plain blow.
    Skill(Skill),
    Breath(Breath),
    Aura(Aura),
    /// Hunger, thirst and open wounds: `TYPE_SUFFERING`.
    Suffering,
    /// To get out of a grip: `TYPE_UNDEFINED`. Nothing protects from it, and it has no text.
    Struggle,
}

impl Means {
    /// What a saved damage number means for the things somebody has on.
    /// No known kind of damage to them comes from any other number.
    pub(crate) fn recorded(number: i32) -> Means {
        if let Some(skill) = Skill::from_number(number) {
            return Means::Skill(skill);
        }
        let breaths = [
            Breath::Fire,
            Breath::PoisonGas,
            Breath::Frost,
            Breath::Acid,
            Breath::Lightning,
        ];
        Strike::ALL
            .into_iter()
            .map(Means::Strike)
            .chain(breaths.into_iter().map(Means::Breath))
            .chain(Aura::ALL.into_iter().map(Means::Aura))
            .chain([Means::Suffering])
            .find(|with| with.number() == number)
            .unwrap_or(Means::Struggle)
    }

    /// The number in spells.h, by which [`rules::blows::Harm`] and the texts of the files know it.
    pub fn number(self) -> i32 {
        const FIRST_BREATH: i32 = 491;
        const FIRST_STRIKE: i32 = 497;
        match self {
            Means::Strike(strike) => FIRST_STRIKE + strike as i32,
            Means::Skill(skill) => i32::from(skill.number()),
            Means::Breath(breath) => FIRST_BREATH + breath as i32,
            Means::Aura(aura) => aura.number(),
            Means::Suffering => 511,
            Means::Struggle => -1,
        }
    }
}

/// What strength adds to a blow: `str_app` in constants.c, by
/// [`strength_step`](rules::abilities::CutAbilities::strength_step).
pub fn damage_of_strength(step: u8) -> i32 {
    match step {
        0 | 1 => -4,
        2 | 3 => -2,
        4 | 5 => -1,
        6..=15 => 0,
        16 => 1,
        17 => 2,
        18 => 3,
        19 => 4,
        20 => 6,
        21..=25 => i32::from(step) - 13,
        // 18 and something
        26 => 2,
        27 | 28 => 3,
        _ => 4,
    }
}

/// How many times a backstab counts, by the level as a thief: `backstab_mult`.
pub fn backstabs(level: u8) -> i32 {
    match level {
        0..10 => 1,
        10..54 => i32::from(level) / 5,
        54..60 => 11,
        60..66 => 12,
        66..72 => 13,
        72..80 => 14,
        80..92 => 15,
        92..122 => (i32::from(level) - 92) / 5 + 16,
        122..128 => 22,
        // The server's table ends here, and no mortal gets there.
        128.. => 0,
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Every number understood by the game survives being read, including
    /// the aura and breath numbers that have no entry in the skill table.
    #[kani::proof]
    #[kani::unwind(32)]
    fn a_saved_damage_number_keeps_its_meaning() {
        let n: i32 = kani::any();
        let kind = Means::recorded(n);
        let aura = matches!(n, 339..=341 | 348 | 357..=360);
        let breath = (491..=495).contains(&n);
        let blow = (497..=511).contains(&n);
        let known = Skill::from_number(n).is_some() || aura || breath || blow;
        assert!(kind.number() == if known { n } else { -1 });
        assert!(matches!(kind, Means::Aura(_)) == aura);
        assert!(matches!(kind, Means::Breath(_)) == breath);
        kani::cover!(kind == Means::Aura(Aura::Acid));
        kani::cover!(kind == Means::Breath(Breath::Frost));
        kani::cover!(kind == Means::Strike(Strike::Pound));
        kani::cover!(kind == Means::Skill(Skill::Fireball));
        kani::cover!(n < -1 && kind == Means::Struggle);
    }
}
