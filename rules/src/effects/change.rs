//! What an effect or a worn item changes, by the numbers that the files, the saves and the
//! server have for it: `affect_modify` in handler.c.

use crate::flags::{AffectFlags, Immunities, Immunity, MoreAffectFlags};

/// All flags of a character that something can give for a while.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub affected: AffectFlags,
    /// The second word of `affected_by`.
    pub more: MoreAffectFlags,
    pub immunity: Immunity,
}

impl Flags {
    pub const NONE: Flags = Flags {
        affected: AffectFlags(0),
        more: MoreAffectFlags(0),
        immunity: Immunity {
            resistant: Immunities(0),
            immune: Immunities(0),
            susceptible: Immunities(0),
        },
    };

    #[must_use]
    pub fn with(self, other: Flags) -> Flags {
        let (mine, its) = (self.immunity, other.immunity);
        Flags {
            affected: AffectFlags(self.affected.0 | other.affected.0),
            more: MoreAffectFlags(self.more.0 | other.more.0),
            immunity: Immunity {
                resistant: Immunities(mine.resistant.0 | its.resistant.0),
                immune: Immunities(mine.immune.0 | its.immune.0),
                susceptible: Immunities(mine.susceptible.0 | its.susceptible.0),
            },
        }
    }

    #[must_use]
    pub fn without(self, other: Flags) -> Flags {
        let (mine, its) = (self.immunity, other.immunity);
        Flags {
            affected: AffectFlags(self.affected.0 & !other.affected.0),
            more: MoreAffectFlags(self.more.0 & !other.more.0),
            immunity: Immunity {
                resistant: Immunities(mine.resistant.0 & !its.resistant.0),
                immune: Immunities(mine.immune.0 & !its.immune.0),
                susceptible: Immunities(mine.susceptible.0 & !its.susceptible.0),
            },
        }
    }

    /// These and all that the changes give, in any order.
    #[must_use]
    pub fn with_all(self, changes: &[Change]) -> Flags {
        let mut flags = self;
        let mut at = 0;
        while at < changes.len() {
            flags = flags.with(changes[at].flags());
            at += 1;
        }
        flags
    }

    /// Those of the first word, and no other.
    pub const fn affected(flags: AffectFlags) -> Flags {
        Flags {
            affected: flags,
            ..Flags::NONE
        }
    }

    /// Those of the second word, and no other.
    pub const fn more(flags: MoreAffectFlags) -> Flags {
        Flags {
            more: flags,
            ..Flags::NONE
        }
    }
}

/// One thing that an effect or an item changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// See [`On::number`].
    pub on: i8,
    /// By how much, or a set of flags.
    pub by: i64,
    /// Flags that an effect gives besides: `bitvector`. An item has none.
    pub flags: i64,
}

/// What a [`Change`] is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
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
    /// Nothing but the flags that come besides, as with all that follow. This one is a spell that a
    /// weapon lets out when it strikes, or [`Food`](On::Food) when somebody eats it, or that is on a
    /// [`Page`](On::Page) of a book.
    Weapon,
    Food,
    Page,
    /// So much life a poison takes.
    Poison,
    /// Either there is nothing, or the server knows no such number and says so in its log.
    Nothing,
}

impl On {
    /// By its number in the files, the saves and the server: `APPLY_*` in structs.h.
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
            30 => On::Weapon,
            31 => On::Food,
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
            51 => On::Page,
            52 => On::Poison,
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

    /// The number that [`On::of`] knows it by. 0 is nothing, and also a skill or a saving throw that
    /// nothing can change.
    pub const fn number(self) -> i8 {
        match self {
            On::Nothing => 0,
            On::Strength => 1,
            On::Dexterity => 2,
            On::Intelligence => 3,
            On::Wisdom => 4,
            On::Constitution => 5,
            On::Sex => 6,
            On::Age => 9,
            On::Weight => 10,
            On::Height => 11,
            On::MostMana => 12,
            On::MostHitPoints => 13,
            On::MostMovement => 14,
            On::Armor => 17,
            On::HitBonus => 18,
            On::DamageBonus => 19,
            On::SavingThrow(which) if which < 5 => 20 + which as i8,
            On::SavingThrow(_) => 0,
            On::SavingThrows => 25,
            On::Resistant => 26,
            On::Susceptible => 27,
            On::Immune => 28,
            On::Affected => 29,
            On::Weapon => 30,
            On::Food => 31,
            On::HitAndDamage => 40,
            On::DiceAndSides => 41,
            On::Dice => 42,
            On::Sides => 43,
            On::Guild => 44,
            On::More => 48,
            On::FlagsOfMore => 49,
            On::Charisma => 50,
            On::Page => 51,
            On::Poison => 52,
            On::Skill(skill) => match skill {
                48 => 32,  // backstab
                50 => 33,  // kick
                45 => 34,  // sneak
                46 => 35,  // hide
                51 => 36,  // bash
                49 => 37,  // pick
                47 => 38,  // steal
                180 => 39, // hunt
                155 => 47, // ride
                135 => 53, // throw
                190 => 54, // trip
                183 => 55, // disarm
                333 => 56, // shield block
                192 => 57, // search
                148 => 58, // holy war cry
                131 => 59, // meditate
                154 => 60, // stun
                179 => 61, // archery
                346 => 62, // pinch
                147 => 63, // lay on hands
                332 => 64, // shield punch
                325 => 65, // flail
                327 => 67, // gouge
                326 => 68, // divert
                185 => 69, // push
                149 => 70, // blessing
                150 => 71, // heroic rescue
                151 => 72, // thrust
                156 => 73, // doorbash
                130 => 74, // hypnosis
                160 => 75, // telekinetic thought
                159 => 76, // combustion
                161 => 77, // constrict
                146 => 78, // blast
                _ => 0,
            },
        }
    }
}

impl Change {
    /// The flags that it gives.
    pub fn flags(self) -> Flags {
        let mut immunity = Flags::NONE.immunity;
        match On::of(self.on) {
            On::Affected => return Flags::affected(AffectFlags(self.by as u64)),
            On::More => return Flags::more(MoreAffectFlags(self.by as u64)),
            On::FlagsOfMore => return Flags::more(MoreAffectFlags(self.flags as u64)),
            On::Sex => return Flags::NONE,
            On::Resistant => immunity.resistant = Immunities(self.by as u32),
            On::Immune => immunity.immune = Immunities(self.by as u32),
            On::Susceptible => immunity.susceptible = Immunities(self.by as u32),
            _ => return Flags::affected(AffectFlags(self.flags as u64)),
        }
        Flags {
            immunity,
            ..Flags::NONE
        }
    }
}
