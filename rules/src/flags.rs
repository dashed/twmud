//! Sets of flags, each kept as the number that the files, the saves and a god's `stat` have. A bit
//! without a name stays set.
//!
//! The names are those of `structs.h`, without the prefix that some of them have there.

/// Types for sets of flags, each with the bits that have a name.
#[macro_export]
macro_rules! flags {
    ($($(#[$doc:meta])* $set:ident($number:ty) {
        $($(#[$meaning:meta])* $flag:ident = $bit:literal,)*
    })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $set(pub $number);

        impl $set {
            $($(#[$meaning])* pub const $flag: $set = $set(1 << $bit);)*

            /// Every flag that has a name.
            pub const NAMES: &[(&str, $set)] = &[$((stringify!($flag), $set::$flag)),*];

            /// Whether any of `others` is set.
            pub fn has(self, others: $set) -> bool {
                self.0 & others.0 != 0
            }

            #[must_use]
            pub fn with(self, others: $set) -> $set {
                $set(self.0 | others.0)
            }

            #[must_use]
            pub fn without(self, others: $set) -> $set {
                $set(self.0 & !others.0)
            }
        }
    )*};
}

flags! {
    /// What a character is under, by spells or by nature: the first of the two words of
    /// `affected_by`.
    AffectFlags(u64) {
        BLIND = 0,
        INVISIBLE = 1,
        REGENERATE = 2,
        DETECT_INVISIBLE = 3,
        SENSE_AURA = 4,
        SENSE_LIFE = 5,
        LIFE_PROT = 6,
        SANCTUARY = 7,
        GROUP = 8,
        BERSERK = 9,
        CURSE = 10,
        FLYING = 11,
        POISON = 12,
        ILLUSION = 13,
        PARALYSIS = 14,
        INFRAVISION = 15,
        WATERBREATH = 16,
        SLEEP = 17,
        DODGE = 18,
        SNEAK = 19,
        HIDE = 20,
        SILENCE = 21,
        CHARM = 22,
        FOLLOW = 23,
        UNDEF_1 = 24,
        TRUE_SIGHT = 25,
        SCRYING = 26,
        FIRESHIELD = 27,
        CONTINUAL_DARK = 28,
        MEDITATE = 29,
        GREAT_SIGHT = 30,
        CONTINUAL_LIGHT = 31,
    }

    /// The second word of `affected_by`: the names that begin with `AFF2_`.
    MoreAffectFlags(u64) {
        HASTE = 0,
        SLOW = 1,
        DESPAIR = 2,
        TOLERANCE = 3,
        RAGE = 4,
        ROUGHNESS = 5,
        RESISTANCE = 6,
        ELECSHIELD = 7,
        POISONSHIELD = 8,
        ENERGYSHIELD = 9,
        VAMPSHIELD = 10,
        MANASHIELD = 11,
        ACIDSHIELD = 12,
        COLDSHIELD = 13,
        MINDPROTECT = 14,
        ABSORB = 15,
        ROUGH = 16,
        MOVESHIELD = 17,
        NOSUMMON = 18,
        FLIGHT = 19,
        FIRE_BREATH = 20,
        FROST_BREATH = 21,
        ACID_BREATH = 22,
        POISONGAS_BREATH = 23,
        LIGHTNING_BREATH = 24,
    }

    /// Kinds of damage and spells: which ones a character is safe from, resists or suffers more
    /// from.
    Immunities(u32) {
        FIRE = 0,
        COLD = 1,
        ELEC = 2,
        ENERGY = 3,
        BLUNT = 4,
        PIERCE = 5,
        SLASH = 6,
        ACID = 7,
        POISON = 8,
        DRAIN = 9,
        SLEEP = 10,
        CHARM = 11,
        HOLD = 12,
        NONMAG = 13,
        PLUS1 = 14,
        PLUS2 = 15,
        PLUS3 = 16,
        PLUS4 = 17,
        BARD = 18,
    }
}

/// What a character resists, what does nothing to it, and what it suffers more from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Immunity {
    pub resistant: Immunities,
    pub immune: Immunities,
    pub susceptible: Immunities,
}
