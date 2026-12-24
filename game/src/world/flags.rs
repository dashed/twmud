//! Sets of flags, each kept as the number that the files, the saves and a god's `stat` have. A bit
//! without a name stays set.
//!
//! The names are those of `structs.h`, without the prefix that some of them have there.

pub(crate) use rules::flags;

pub use rules::flags::{AffectFlags, Immunities, MoreAffectFlags};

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
