//! Sets of flags, each kept as the number that the files, the saves and a god's `stat` have. A bit
//! without a name stays set.
//!
//! The names are those of `structs.h`, without the prefix that some of them have there.

pub(crate) use rules::flags;

pub use rules::flags::{AffectFlags, Immunities, MoreAffectFlags};

use crate::class::ClassSet;

use super::code::UNDEFINED;

flags! {
    /// What is special about a room: `room_flags`.
    RoomFlags(i64) {
        DARK = 0,
        DEATH = 1,
        NO_MOB = 2,
        INDOORS = 3,
        PEACEFUL = 4,
        NOSTEAL = 5,
        NO_TRAVEL_OUT = 6,
        NO_MAGIC = 7,
        TUNNEL = 8,
        NO_TRAVEL_IN = 9,
        SILENCE = 10,
        NO_PUSH = 11,
        IMMORT_RM = 12,
        GOD_RM = 13,
        NO_RECALL = 14,
        ARENA = 15,
        NO_SNEAK = 16,
        TEMPLE = 17,
        BRUJAH_RM = 18,
    }

    /// The state of an exit: `exit_info`. Doors open and close, so this changes in the game.
    DoorFlags(i16) {
        ISDOOR = 0,
        CLOSED = 1,
        LOCKED = 2,
        SECRET = 3,
        RSLOCKED = 4,
        PICKPROOF = 5,
    }

    /// What a container is like: `CONT_*`, the second of its `value`s.
    ContainerFlags(i32) {
        CLOSEABLE = 0,
        PICKPROOF = 1,
        CLOSED = 2,
        LOCKED = 3,
    }

    /// How a room sends on who stays in it: `tele_mask`.
    TeleportFlags(i8) {
        LOOK = 0,
        COUNT = 1,
        RANDOM = 2,
        SPIN = 3,
    }

    /// What a monster does: `mob_act`.
    MonsterFlags(u64) {
        SPEC = 0,
        SENTINEL = 1,
        SCAVENGER = 2,
        ISNPC = 3,
        NICE_THIEF = 4,
        AGGRESSIVE = 5,
        STAY_ZONE = 6,
        WIMPY = 7,
        ANNOYING = 8,
        HATEFUL = 9,
        AFRAID = 10,
        IMMORTAL = 11,
        ROAM = 12,
        DEADLY = 13,
        POLYSELF = 14,
        META_AGG = 15,
        GUARDIAN = 16,
        IT = 17,
        PATTACK = 18,
        LIQUID = 19,
        SHIFTER = 20,
        STEED = 21,
        HUGE = 22,
        NOTRACK = 23,
        HUNTER = 24,
    }

    /// What players have chosen, or a god for them: `PLR_*`.
    PlayerFlags(u64) {
        BRIEF = 0,
        CONTINUOUS = 1,
        COMPACT = 2,
        PKILLER = 3,
        LOSER = 4,
        NOHASSLE = 5,
        STEALTH = 6,
        WIMPY = 7,
        THIEF = 8,
        ECHO = 9,
        DISPLAY = 10,
        AGGR = 11,
        COLOR = 12,
        MASK = 13,
        NOSHOUT = 14,
        BUILDER = 15,
        NOTELL = 16,
        AUTOEXIT = 17,
        AFK = 18,
        LOGALL = 19,
        SITE_OK = 20,
        AUTOLOOT = 21,
        AUTOSPLIT = 22,
        AUTOGOLD = 23,
        NOWIZ = 24,
        DENY = 25,
        SHOW_DAM = 26,
        BRUJAH = 27,
        SUMMON = 28,
        AUTOASST = 29,
    }

    /// What is special about an item: `extra_flags`.
    ItemFlags(u64) {
        GLOW = 0,
        HUM = 1,
        METAL = 2,
        MINERAL = 3,
        ORGANIC = 4,
        INVISIBLE = 5,
        MAGIC = 6,
        NODROP = 7,
        BLESS = 8,
        ANTI_GOOD = 9,
        ANTI_EVIL = 10,
        ANTI_NEUTRAL = 11,
        ANTI_CLERIC = 12,
        ANTI_MAGE = 13,
        ANTI_THIEF = 14,
        ANTI_FIGHTER = 15,
        BRITTLE = 16,
        ANTI_PALADIN = 17,
        ANTI_DRUID = 18,
        ANTI_PSI = 19,
        ANTI_RANGER = 20,
        UNUSED0 = 21,
        UNUSED1 = 22,
        UNUSED2 = 23,
        NO_LOCATE = 24,
        RARE = 25,
        ANTI_BARD = 26,
        ANTI_MONK = 27,
        PURE_CLASS = 28,
        TWO_HANDED = 29,
        ANTI_SHIFTER = 30,
        HARDEN = 31,
    }

    /// Where an item can be worn, and whether it can be taken: `wear_flags`.
    WearFlags(i32) {
        TAKE = 0,
        WEAR_FINGER = 1,
        WEAR_NECK = 2,
        WEAR_BODY = 3,
        WEAR_HEAD = 4,
        WEAR_LEGS = 5,
        WEAR_FEET = 6,
        WEAR_HANDS = 7,
        WEAR_ARMS = 8,
        WEAR_SHIELD = 9,
        WEAR_ABOUT = 10,
        WEAR_WAISTE = 11,
        WEAR_WRIST = 12,
        WIELD = 13,
        HOLD = 14,
        THROW = 15,
        WEAR_LIGHT = 16,
    }
}

/// A set of flags that the server has words for. `identify` and a god's `stat` show them.
pub trait Worded: Copy {
    /// The number of the set, as the server hands it over: one that can be negative has all bits
    /// in front of it set then.
    fn bits(self) -> u64;

    /// The word for each bit of a set with this number, from the lowest bit on. The bits behind
    /// the last word have none.
    fn words(bits: u64) -> &'static [&'static str];

    fn names(self) -> String {
        names::<Self>(self.bits())
    }
}

/// The words for these bits, each with a space behind it, or `NONE`: `sprintbit` in util_str.c.
///
/// What an item gives is a wider number than some of the sets: [`Effect::by`]. The server has a
/// word for those bits too.
///
/// [`Effect::by`]: super::template::Effect::by
pub fn names<S: Worded>(bits: u64) -> String {
    let words = S::words(bits);
    let set = (0..u64::BITS as usize).filter(|bit| bits >> bit & 1 != 0);
    let names: String = set
        .flat_map(|bit| [words.get(bit).copied().unwrap_or(UNDEFINED), " "])
        .collect();
    match names.is_empty() {
        true => "NONE".to_owned(),
        false => names,
    }
}

/// The words of a set that has the same ones whatever is in it.
macro_rules! worded {
    ($($(#[$doc:meta])* $set:ident [$($word:literal),* $(,)?])*) => {$(
        $(#[$doc])*
        impl Worded for $set {
            fn bits(self) -> u64 {
                self.0 as u64
            }

            fn words(_: u64) -> &'static [&'static str] {
                &[$($word),*]
            }
        }
    )*};
}

worded! {
    /// `room_bits` in constants.c.
    RoomFlags [
        "DARK",
        "DEATH",
        "NO_MOB",
        "INDOORS",
        "PEACEFUL",
        "NOSTEAL",
        "NO_TRAVEL_OUT",
        "NO_MAGIC",
        "TUNNEL",
        "NO_TRAVEL_IN",
        "SILENCE",
        "NO_PUSH",
        "IMMORT_RM",
        "GOD_RM",
        "NO_RECALL",
        "ARENA",
        "NO_SNEAK",
        "TEMPLE",
        "BRUJAH_RM",
    ]

    /// `exit_bits` in constants.c.
    DoorFlags [
        "IS-DOOR",
        "CLOSED",
        "LOCKED",
        "SECRET",
        "RSLOCKED",
        "PICKPROOF",
    ]

    /// `action_bits` in constants.c.
    MonsterFlags [
        "SPEC",
        "SENTINEL",
        "SCAVENGER",
        "ISNPC",
        "NICE-THIEF",
        "AGGRESSIVE",
        "STAY-ZONE",
        "WIMPY",
        "ANNOYING",
        "HATEFUL",
        "AFRAID",
        "IMMORTAL",
        "ROAMING",
        "DEADLY",
        "POLYMORPHED",
        "META_AGG",
        "GUARDING",
        "IT",
        "P-ATTACK",
        "LIQUID",
        "SHIFTER",
        "STEED",
        "HUGE",
        "NO_TRACK",
    ]

    /// `player_bits` in constants.c.
    PlayerFlags [
        "BRIEF",
        "CONTINUOUS",
        "COMPACT",
        "P-KILLER",
        "LOSER",
        "NOHASSLE",
        "STEALTH",
        "WIMPY",
        "THIEF",
        "ECHO",
        "DISPLAY",
        "AGGR",
        "COLOR",
        "MASK",
        "NOSHOUT",
        "BUILDER",
        "NOTELL",
        "AUTOEXIT",
        "AFK",
        "UNIMP",
        "SITEOK",
        "AUTOLOOT",
        "AUTOSPLIT",
        "AUTOGOLD",
        "NOWIZ",
        "DENIED",
        "SHOWDAM",
        "BRUJAH",
        "SUMMON",
        "AUTOASSIST",
    ]

    /// `wear_bits` in constants.c.
    WearFlags [
        "TAKE",
        "FINGER",
        "NECK",
        "BODY",
        "HEAD",
        "LEGS",
        "FEET",
        "HANDS",
        "ARMS",
        "SHIELD",
        "ABOUT",
        "WAIST",
        "WRIST",
        "WIELD",
        "HOLD",
        "THROW",
        "LIGHT-SOURCE",
    ]

    /// `pc_class_types` in constants.c.
    ClassSet [
        "Mage",
        "Cleric",
        "Warrior",
        "Thief",
        "Knight",
        "Druid",
        "Psionist",
        "Ranger",
        "Shifter",
        "Monk",
        "Bard",
    ]

    /// `affected_bits` in constants.c.
    AffectFlags [
        "BLIND",
        "INVISIBLE",
        "REGENERATION",
        "DETECT-INVISIBLE",
        "SENSE-AURA",
        "SENSE-LIFE",
        "LIFE-PROTECTION",
        "SANCTUARY",
        "GROUP",
        "BERSERK",
        "CURSE",
        "FLYING",
        "POISON",
        "ILLUSION",
        "PARALYSIS",
        "INFRAVISION",
        "WATER-BREATH",
        "SLEEP",
        "DODGE",
        "SNEAK",
        "HIDE",
        "FEAR",
        "CHARM",
        "FOLLOW",
        "UNDEF1",
        "TRUESIGHT",
        "SCRYING",
        "FIRESHIELD",
        "CONTINUAL-DARK",
        "MEDITATE",
        "GREAT-SIGHT",
        "CONTINUAL-LIGHT",
    ]

    /// `affected2_bits` in constants.c.
    MoreAffectFlags [
        "HASTE",
        "SLOW",
        "DESPAIR",
        "TOLERANCE",
        "RAGE",
        "ROUGHNESS",
        "RESISTANCE",
        "ELECSHIELD",
        "POISONSHIELD",
        "ENERGYSHIELD",
        "VAMPSHIELD",
        "MANASHIELD",
        "ACIDSHIELD",
        "COLDSHIELD",
        "MINDPROTECT",
        "ABSORB",
        "ROUGH",
        "MOVESHIELD",
        "SUMMON",
        "FLIGHT",
        "FIRE-BREATH",
        "FROST-BREATH",
        "ACID-BREATH",
        "POISONGAS-BREATH",
        "LIGHTNING-BREATH",
    ]

    /// `immunity_names` in constants.c.
    Immunities [
        "FIRE",
        "COLD",
        "ELECTRICITY",
        "ENERGY",
        "BLUNT",
        "PIERCE",
        "SLASH",
        "ACID",
        "POISON",
        "DRAIN",
        "SLEEP",
        "CHARM",
        "HOLD",
        "NON-MAGIC",
        "+1",
        "+2",
        "+3",
        "+4",
        "BARD",
    ]
}

/// `extra_bits` and `extra_bits_pure` in constants.c: an item for those with a single class has
/// words of its own. The one for the flag that says so is empty, so two spaces stand there.
impl Worded for ItemFlags {
    fn bits(self) -> u64 {
        self.0
    }

    fn words(bits: u64) -> &'static [&'static str] {
        const ALL: &[&str] = &[
            "GLOW",
            "HUM",
            "METAL",
            "MINERAL",
            "ORGANIC",
            "INVISIBLE",
            "MAGIC",
            "NODROP",
            "BLESS",
            "ANTI-GOOD",
            "ANTI-EVIL",
            "ANTI-NEUTRAL",
            "ANTI-CLERIC",
            "ANTI-MAGE",
            "ANTI-THIEF",
            "ANTI-WARRIOR",
            "BRITTLE",
            "ANTI-PALADIN",
            "ANTI-DRUID",
            "ANTI-PSIONIST",
            "ANTI-RANGER",
            "UNUSED0",
            "UNUSED1",
            "UNUSED2",
            "NO-LOCATE",
            "RARE",
            "ANTI-BARD",
            "ANTI-MONK",
            "PURE-CLASS-ERROR",
            "TWO-HANDED",
            "ANTI-SHIFTER",
            "HARDENED",
        ];
        const PURE: &[&str] = &[
            "GLOW",
            "HUM",
            "METAL",
            "MINERAL",
            "ORGANIC",
            "INVISIBLE",
            "MAGIC",
            "NODROP",
            "BLESS",
            "ANTI-GOOD",
            "ANTI-EVIL",
            "ANTI-NEUTRAL",
            "PURE-CLERIC",
            "PURE-MAGE",
            "PURE-THIEF",
            "PURE-WARRIOR",
            "BRITTLE",
            "PURE-PALADIN",
            "PURE-DRUID",
            "PURE-PSIONIST",
            "PURE-RANGER",
            "UNUSED0",
            "UNUSED1",
            "UNUSED2",
            "UNUSED3",
            "RARE",
            "PURE-BARD",
            "PURE-MONK",
            "",
            "TWO-HANDED",
            "ANTI-SHIFTER",
            "UNUSED4",
        ];
        match ItemFlags(bits).has(ItemFlags::PURE_CLASS) {
            true => PURE,
            false => ALL,
        }
    }
}
