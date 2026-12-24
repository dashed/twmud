//! What an effect or a worn item changes, by the numbers that the files, the saves and the
//! server have for it: `affect_modify` in handler.c.

use crate::world::flags::{AffectFlags, Immunities, MoreAffectFlags};
use crate::world::template::Immunity;

/// All flags of a character that something can give for a while.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub affected: AffectFlags,
    /// The second word of `affected_by`.
    pub more: MoreAffectFlags,
    pub immunity: Immunity,
}

impl Flags {
    fn each(
        self,
        other: Flags,
        words: impl Fn(u64, u64) -> u64,
        kinds: impl Fn(u32, u32) -> u32,
    ) -> Flags {
        let kinds = |a: Immunities, b: Immunities| Immunities(kinds(a.0, b.0));
        let (mine, its) = (self.immunity, other.immunity);
        Flags {
            affected: AffectFlags(words(self.affected.0, other.affected.0)),
            more: MoreAffectFlags(words(self.more.0, other.more.0)),
            immunity: Immunity {
                resistant: kinds(mine.resistant, its.resistant),
                immune: kinds(mine.immune, its.immune),
                susceptible: kinds(mine.susceptible, its.susceptible),
            },
        }
    }

    #[must_use]
    pub fn with(self, other: Flags) -> Flags {
        self.each(other, |a, b| a | b, |a, b| a | b)
    }

    #[must_use]
    pub fn without(self, other: Flags) -> Flags {
        self.each(other, |a, b| a & !b, |a, b| a & !b)
    }

    /// Those of the first word, and no other.
    pub fn affected(flags: AffectFlags) -> Flags {
        Flags {
            affected: flags,
            ..Flags::default()
        }
    }

    /// Those of the second word, and no other.
    pub fn more(flags: MoreAffectFlags) -> Flags {
        Flags {
            more: flags,
            ..Flags::default()
        }
    }
}

/// One thing that an effect or an item changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// `APPLY_*` in structs.h. See [`On::of`].
    pub on: i8,
    /// By how much, or a set of flags.
    pub by: i64,
    /// Flags that an effect gives besides: `bitvector`. An item has none.
    pub flags: i64,
}

/// What a [`Change`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Strength,
    Dexterity,
    Intelligence,
    Wisdom,
    Constitution,
    Charisma,
    /// The other one of male and female, whatever the number says.
    Sex,
    /// In years.
    Age,
    Weight,
    Height,
    MostMana,
    MostHitPoints,
    MostMovement,
    Armor,
    HitBonus,
    DamageBonus,
    /// Of both of them.
    HitAndDamage,
    /// One of the five, in the order of `apply_saving_throw`.
    SavingThrow(usize),
    SavingThrows,
    /// The number of dice of the bare hands, their sides, and both.
    Dice,
    Sides,
    DiceAndSides,
    /// What guild they seem to be in.
    Guild,
    /// How well they can do what has this number in spells.h.
    Skill(usize),
    /// The number is a set of flags: of the first and the second word of `affected_by`, what they
    /// resist, are immune to, or suffer more from.
    Affected,
    More,
    Resistant,
    Immune,
    Susceptible,
    /// Nothing but the flags that come besides, which are then of the second word.
    FlagsOfMore,
    /// Nothing but the flags that come besides. Either the number is meant for something else, such
    /// as what a weapon casts, or the server knows no such place and says so in its log.
    Nothing,
}

impl On {
    pub fn of(number: i8) -> On {
        match number {
            1 => On::Strength,
            2 => On::Dexterity,
            3 => On::Intelligence,
            4 => On::Wisdom,
            5 => On::Constitution,
            6 => On::Sex,
            9 => On::Age,
            10 => On::Weight,
            11 => On::Height,
            12 => On::MostMana,
            13 => On::MostHitPoints,
            14 => On::MostMovement,
            17 => On::Armor,
            18 => On::HitBonus,
            19 => On::DamageBonus,
            20..=24 => On::SavingThrow(number as usize - 20),
            25 => On::SavingThrows,
            26 => On::Resistant,
            27 => On::Susceptible,
            28 => On::Immune,
            29 => On::Affected,
            32 => On::Skill(48),  // backstab
            33 => On::Skill(50),  // kick
            34 => On::Skill(45),  // sneak
            35 => On::Skill(46),  // hide
            36 => On::Skill(51),  // bash
            37 => On::Skill(49),  // pick
            38 => On::Skill(47),  // steal
            39 => On::Skill(180), // hunt
            40 => On::HitAndDamage,
            41 => On::DiceAndSides,
            42 => On::Dice,
            43 => On::Sides,
            44 => On::Guild,
            47 => On::Skill(155), // ride
            48 => On::More,
            49 => On::FlagsOfMore,
            50 => On::Charisma,
            53 => On::Skill(135), // throw
            54 => On::Skill(190), // trip
            55 => On::Skill(183), // disarm
            56 => On::Skill(333), // shield block
            57 => On::Skill(192), // search
            58 => On::Skill(148), // holy war cry
            59 => On::Skill(131), // meditate
            60 => On::Skill(154), // stun
            61 => On::Skill(179), // archery
            62 => On::Skill(346), // pinch
            63 => On::Skill(147), // lay on hands
            64 => On::Skill(332), // shield punch
            65 => On::Skill(325), // flail
            67 => On::Skill(327), // gouge
            68 => On::Skill(326), // divert
            69 => On::Skill(185), // push
            70 => On::Skill(149), // blessing
            71 => On::Skill(150), // heroic rescue
            72 => On::Skill(151), // thrust
            73 => On::Skill(156), // doorbash
            74 => On::Skill(130), // hypnosis
            75 => On::Skill(160), // telekinetic thought
            76 => On::Skill(159), // combustion
            77 => On::Skill(161), // constrict
            78 => On::Skill(146), // blast
            _ => On::Nothing,
        }
    }
}

impl Change {
    /// The flags that it gives.
    pub fn flags(self) -> Flags {
        let kinds = Immunities(self.by as u32);
        let immunity = |immunity| Flags {
            immunity,
            ..Flags::default()
        };
        match On::of(self.on) {
            On::Affected => Flags::affected(AffectFlags(self.by as u64)),
            On::More => Flags::more(MoreAffectFlags(self.by as u64)),
            On::FlagsOfMore => Flags::more(MoreAffectFlags(self.flags as u64)),
            On::Resistant => immunity(Immunity {
                resistant: kinds,
                ..Immunity::default()
            }),
            On::Immune => immunity(Immunity {
                immune: kinds,
                ..Immunity::default()
            }),
            On::Susceptible => immunity(Immunity {
                susceptible: kinds,
                ..Immunity::default()
            }),
            On::Sex => Flags::default(),
            _ => Flags::affected(AffectFlags(self.flags as u64)),
        }
    }
}
