//! The table of all spells and skills (`spell_list`, which `spelltab.c` fills).
//!
//! A test compares every entry with the one that the C++ server has.

use rules::position::Position;

use crate::class::{Class, Levels};
use crate::effects::change::On;
use crate::world::flags::flags;

/// The least level of a class that does not have the skill: above the highest that a player can
/// reach. A monster can be above it.
pub const NOBODY: u8 = 126;

flags! {
    /// What a spell or a skill can be used on: `TAR_*` in spells.h.
    Targets(u32) {
        /// Nothing: whatever is typed behind it does not count.
        IGNORE = 0,
        CHAR_ROOM = 1,
        CHAR_WORLD = 2,
        /// Whoever uses it, if nobody is named.
        DEFAULT_SELF = 3,
        /// Whom they fight, if nobody is named.
        FIGHT_VICT = 4,
        SELF_ONLY = 5,
        SELF_NONO = 6,
        OBJ_INV = 7,
        OBJ_ROOM = 8,
        OBJ_EQUIP = 10,
        /// Any words, which the spell gets.
        NAME = 11,
        /// Not in a peaceful room.
        VIOLENT = 12,
        /// It is a skill and no spell.
        SKILL = 14,
        AREA = 15,
        /// The guild masters do not teach it.
        NOTEACH = 16,
        /// Only for those with a single class.
        PURE_CLASS = 17,
    }

    /// What makes it easier or harder to succeed: `SPLMOD_*` in spells.h.
    Modifiers(u32) {
        GOOD = 0,
        EVIL = 1,
        STR = 2,
        WIS = 3,
        INT = 4,
        DEX = 5,
        CON = 6,
        CHA = 7,
        FEMALE = 8,
        DWARF = 11,
        ELF = 12,
        GNOME = 14,
        AC = 18,
    }
}

/// What a skill takes, and what it can be used on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Terms {
    /// What a player types, and reads.
    pub name: &'static str,
    /// For how many pulses whoever used it can do nothing else.
    pub wait: u8,
    /// The least position in which it can be used.
    pub position: Position,
    pub mana: u16,
    pub targets: Targets,
    pub modifiers: Modifiers,
    /// Of a thousand uses, how many teach something, about.
    pub learning: u8,
    /// Whether there is a spell of this name to cast. The others are done by commands of their own.
    pub is_cast: bool,
    /// The least level of each class, or [`NOBODY`].
    pub levels: Levels,
}

macro_rules! skills {
    ($($skill:ident $number:literal $name:literal $wait:literal $position:ident $mana:literal
       [$($target:ident)*] [$($modifier:ident)*] $learning:literal $cast:ident
       [$($class:ident $level:literal),*],)*) => {
        /// A spell or a skill. The value is its number in the files.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u16)]
        pub enum Skill {
            $($skill = $number,)*
        }

        impl Skill {
            /// All, by their numbers.
            pub const ALL: &[Skill] = &[$(Skill::$skill),*];
        }

        const TERMS: [Terms; Skill::ALL.len()] = [$(Terms {
            name: $name,
            wait: $wait,
            position: Position::$position,
            mana: $mana,
            targets: Targets(0 $(| Targets::$target.0)*),
            modifiers: Modifiers(0 $(| Modifiers::$modifier.0)*),
            learning: $learning,
            is_cast: skills!(@ $cast),
            levels: levels(&[$((Class::$class, $level)),*]),
        }),*];
    };
    (@ cast) => { true };
    (@ done) => { false };
}

const fn levels(least: &[(Class, u8)]) -> Levels {
    let mut levels = [NOBODY; Class::ALL.len()];
    let mut i = 0;
    while i < least.len() {
        levels[least[i].0 as usize] = least[i].1;
        i += 1;
    }
    Levels(levels)
}

/// For each number the place in the table.
const PLACES: [Option<u8>; Skill::ALL[Skill::ALL.len() - 1] as usize + 1] = {
    let mut places = [None; Skill::ALL[Skill::ALL.len() - 1] as usize + 1];
    let mut i = 0;
    while i < Skill::ALL.len() {
        places[Skill::ALL[i] as usize] = Some(i as u8);
        i += 1;
    }
    places
};

/// No spell looks for somebody both here and anywhere: the server would look here first, and would
/// tell whoever finds nobody of the other place.
const _: () = {
    let mut i = 0;
    while i < TERMS.len() {
        assert!(PLACES[Skill::ALL[i] as usize].is_some());
        let targets = TERMS[i].targets.0;
        assert!(targets & Targets::CHAR_ROOM.0 == 0 || targets & Targets::CHAR_WORLD.0 == 0);
        i += 1;
    }
};

impl Skill {
    pub fn from_number(number: i32) -> Option<Skill> {
        let place = *PLACES.get(usize::try_from(number).ok()?)?;
        Some(Skill::ALL[usize::from(place?)])
    }

    pub const fn number(self) -> u16 {
        self as u16
    }

    /// What an item changes when it helps or hinders this skill.
    pub(crate) const fn effect(self) -> On {
        On::Skill(self.number() as usize)
    }

    /// What has this number, also if nothing has it: `spell_name` in spelltab.c.
    pub fn name_of(number: i32) -> String {
        match Skill::from_number(number) {
            Some(skill) => skill.terms().name.to_owned(),
            None => format!("Illegal Spell #{number}"),
        }
    }

    /// Whether it is for somebody, and never for a thing, a word, or nobody in particular.
    pub(super) const fn is_for_a_person(self) -> bool {
        let Some(place) = PLACES[self as usize] else {
            return false;
        };
        let targets = TERMS[place as usize].targets.0;
        let persons = Targets::CHAR_ROOM.0
            | Targets::CHAR_WORLD.0
            | Targets::FIGHT_VICT.0
            | Targets::SELF_ONLY.0;
        let others = Targets::IGNORE.0
            | Targets::OBJ_INV.0
            | Targets::OBJ_ROOM.0
            | Targets::OBJ_EQUIP.0
            | Targets::NAME.0;
        targets & persons != 0 && targets & others == 0
    }

    pub const fn terms(self) -> &'static Terms {
        static TABLE: [Terms; Skill::ALL.len()] = TERMS;
        let place = match PLACES[self as usize] {
            Some(place) => place as usize,
            None => 0,
        };
        &TABLE[place]
    }

    /// The skill that somebody means: of those whose name begins like this, the one with the
    /// lowest number. No text means none.
    pub fn named(text: &[u8]) -> Option<Skill> {
        let begins = |s: &&Skill| s.terms().name.as_bytes().starts_with(text);
        Skill::ALL
            .iter()
            .find(begins)
            .copied()
            .filter(|_| !text.is_empty())
    }

    /// The most that using it can teach, in percent.
    pub fn most(self) -> u8 {
        if self.terms().targets.has(Targets::SKILL) {
            90
        } else {
            95
        }
    }
}

// Name, number, what a player types, wait, position, mana, targets, modifiers, learning, whether
// it is cast, and the least levels.
#[rustfmt::skip]
skills! {
    Armor                  1 "armor"                  12 Standing   2 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  10 cast [Cleric 2, Paladin 4],
    Teleport               2 "teleport"               12 Fighting  15 [CHAR_ROOM DEFAULT_SELF FIGHT_VICT VIOLENT] [WIS INT]  40 cast [Mage 14],
    Bless                  3 "bless"                  12 Standing   2 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  10 cast [Cleric 13, Paladin 14],
    Blindness              4 "blindness"              12 Fighting  10 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  40 cast [Cleric 4],
    BurningHands           5 "burning hands"          12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Mage 10, Monk 8],
    CallLightning          6 "call lightning"         12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT ELF]  30 cast [Druid 40],
    Charm                  7 "charm"                  12 Standing  15 [CHAR_ROOM SELF_NONO VIOLENT] [INT CHA FEMALE]   5 cast [],
    ChillTouch             8 "chill touch"            12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Mage 1, Monk 14],
    Clone                  9 "clone"                  12 Standing  20 [OBJ_INV OBJ_ROOM] [WIS INT]  50 cast [Mage 35],
    ChainElectrocution    10 "chain electrocution"    24 Fighting  45 [IGNORE VIOLENT AREA] [INT]  50 cast [Mage 31],
    ControlWeather        11 "control weather"        24 Standing  20 [IGNORE] [INT]  50 cast [Druid 25],
    CreateFood            12 "create food"            12 Standing   5 [IGNORE] [INT]  20 cast [Cleric 8, Monk 3],
    CreateWater           13 "create water"           12 Standing   5 [IGNORE] [INT]  20 cast [Cleric 7, Monk 4],
    CureBlind             14 "cure blind"             12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  20 cast [Cleric 4],
    CureCritic            15 "cure critic"            12 Fighting  25 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  10 cast [Cleric 20, Paladin 25, Monk 27],
    CureLight             16 "cure light"             12 Fighting   5 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  50 cast [Cleric 1, Paladin 10, Monk 5],
    Curse                 17 "curse"                  12 Fighting  10 [CHAR_ROOM FIGHT_VICT SELF_NONO OBJ_INV OBJ_ROOM VIOLENT] [EVIL INT]  40 cast [Cleric 14],
    FireWind              18 "fire wind"              12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Mage 20],
    DetectInvisibility    19 "detect invisibility"    12 Standing   3 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 6, Shifter 6],
    FrostCloud            20 "frost cloud"            12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Mage 9],
    DetectPoison          21 "detect poison"          12 Standing  10 [CHAR_ROOM DEFAULT_SELF OBJ_INV OBJ_ROOM] [INT]  20 cast [Cleric 9, Monk 7],
    HarmfulTouch          22 "harmful touch"          12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Cleric 5],
    Earthquake            23 "earthquake"             24 Fighting  30 [IGNORE VIOLENT AREA] [INT DWARF GNOME]  50 cast [Druid 30],
    EnchantWeapon         24 "enchant weapon"         12 Standing 100 [OBJ_INV OBJ_ROOM] [GOOD INT]  20 cast [Mage 16],
    EnergyDrain           25 "energy drain"           12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  30 cast [Mage 15],
    Fireball              26 "fireball"               12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  10 cast [Mage 40],
    Rupture               27 "rupture"                12 Fighting  30 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  10 cast [Cleric 25],
    Heal                  28 "heal"                   12 Fighting  50 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  10 cast [Cleric 30, Monk 37],
    Invisibility          29 "invisibility"           12 Standing   3 [CHAR_ROOM DEFAULT_SELF OBJ_INV OBJ_ROOM OBJ_EQUIP] [INT]  20 cast [Mage 6],
    Implode               30 "implode"                12 Fighting  40 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Cleric 35],
    LocateObject          31 "locate object"          12 Standing  20 [NAME] [INT]  20 cast [Cleric 36],
    AcidRain              32 "acid rain"              24 Fighting  30 [IGNORE VIOLENT AREA] [EVIL INT]  20 cast [Mage 41],
    Poison                33 "poison"                 12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO OBJ_INV VIOLENT] [EVIL INT]  20 cast [Cleric 40],
    PoisonGas             34 "poison gas"             24 Fighting  30 [IGNORE VIOLENT AREA] [EVIL INT]  20 cast [Cleric 50],
    RemoveCurse           35 "remove curse"           12 Standing  10 [CHAR_ROOM DEFAULT_SELF OBJ_INV OBJ_ROOM] [GOOD INT]  20 cast [Cleric 14, Paladin 47],
    Sanctuary             36 "sanctuary"              12 Standing  30 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  20 cast [Cleric 41],
    ShockingGrasp         37 "shocking grasp"         12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Mage 2],
    Sleep                 38 "sleep"                  12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Mage 4, Psionicist 4],
    Strength              39 "strength"               12 Standing   2 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Cleric 18],
    Summon                40 "summon"                 12 Standing  20 [CHAR_WORLD] [INT]  20 cast [Mage 60],
    Electrocute           41 "electrocute"            12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Mage 13],
    WordOfRecall          42 "word of recall"         12 Standing  20 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Cleric 17, Paladin 34],
    RemovePoison          43 "remove poison"          12 Standing  10 [CHAR_ROOM DEFAULT_SELF OBJ_INV OBJ_ROOM] [GOOD INT]  20 cast [Cleric 9, Paladin 19, Monk 22],
    SenseLife             44 "sense life"             12 Standing   3 [CHAR_ROOM DEFAULT_SELF SELF_ONLY] [GOOD INT DWARF]  20 cast [Cleric 12],
    Sneak                 45 "sneak"                   5 Standing   0 [SKILL] [INT DEX]  20 done [Thief 12, Monk 70],
    Hide                  46 "hide"                    5 Standing   0 [SKILL] [INT DEX]  20 done [Thief 1, Monk 40],
    Steal                 47 "steal"                   5 Standing   0 [CHAR_ROOM SELF_NONO VIOLENT SKILL] [INT DEX]  20 done [Thief 2],
    Backstab              48 "backstab"                5 Standing   0 [CHAR_ROOM SELF_NONO VIOLENT SKILL] [STR DEX]  20 done [Thief 5],
    PickLock              49 "pick lock"               5 Standing  10 [SKILL] [INT DEX]  20 done [Thief 3],
    Kick                  50 "kick"                    5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [STR DEX]  20 done [Warrior 1, Paladin 2, Monk 2, Bard 6],
    Bash                  51 "bash"                    5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [STR DEX]  20 done [Warrior 2, Paladin 3],
    Rescue                52 "rescue"                  5 Standing   0 [CHAR_ROOM SELF_NONO SKILL] [STR DEX]  20 done [Warrior 8],
    Identify              53 "identify"               12 Standing  20 [OBJ_INV OBJ_ROOM] [INT]  20 cast [],
    Infravision           54 "infravision"            12 Standing   3 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 1, Druid 1, Ranger 1, Shifter 1],
    Geyser                55 "geyser"                 24 Fighting  25 [IGNORE VIOLENT AREA] [INT]  20 cast [Druid 20],
    Regenerate            56 "regenerate"             12 Standing   5 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  20 cast [Cleric 25, Paladin 32],
    Flamestrike           57 "flamestrike"            12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Mage 30],
    ElectricFire          58 "electric fire"          12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Mage 21],
    Weakness              59 "weakness"               12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Cleric 18],
    DispelMagic           60 "dispel magic"            3 Fighting  20 [CHAR_ROOM DEFAULT_SELF FIGHT_VICT VIOLENT] [INT]  40 cast [Mage 26],
    Knock                 61 "knock"                  12 Standing  10 [IGNORE] [INT DEX]  20 cast [Mage 22],
    SenseAura             62 "sense aura"             12 Standing   3 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Cleric 1, Paladin 18, Psionicist 3],
    AnimateDead           63 "animate dead"           12 Standing  10 [OBJ_ROOM] [EVIL INT]  20 cast [Cleric 11],
    Paralyze              64 "paralyze"               12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Cleric 16],
    RemoveParalysis       65 "remove paralysis"       12 Fighting  10 [CHAR_ROOM] [GOOD INT]  20 cast [Cleric 16, Paladin 22],
    Fear                  66 "fear"                   12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Mage 5, Psionicist 2],
    AcidBlast             67 "acid blast"             12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Mage 11],
    WaterBreath           68 "waterbreath"            12 Standing   3 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  20 cast [Mage 23, Druid 23],
    Fly                   69 "fly"                    12 Standing   3 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 7, Bard 10],
    Wither                70 "wither"                 12 Fighting  20 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  20 cast [Cleric 15],
    WindStorm             71 "wind storm"             24 Fighting  15 [IGNORE VIOLENT AREA] [INT]  20 cast [Druid 10],
    IceStorm              72 "ice storm"              24 Fighting  30 [IGNORE VIOLENT AREA] [INT] 200 cast [Mage 19],
    Shield                73 "shield"                 12 Standing   3 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 3],
    VampyricTouch         74 "vampyric touch"         12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [EVIL INT]  15 cast [Mage 45],
    EmpathicHeal          75 "empathic heal"          12 Standing  50 [CHAR_ROOM SELF_NONO] [GOOD INT]  15 cast [Cleric 40],
    MonsterSummoning      76 "monsum"                 12 Fighting  20 [IGNORE] [INT]  40 cast [Mage 5],
    Petrify               79 "petrify"                12 Standing  10 [SELF_ONLY] [INT]  20 cast [Druid 26, Ranger 31],
    Camouflage            80 "camouflage"             12 Fighting  10 [SELF_ONLY] [INT]  20 cast [Druid 15, Ranger 18],
    FireShield            81 "fireshield"             12 Standing  20 [CHAR_ROOM SELF_ONLY] [GOOD INT]  20 cast [Mage 35, Bard 95],
    CureSerious           83 "cure serious"           12 Fighting  13 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  20 cast [Cleric 10, Paladin 20, Monk 17],
    FireWard              84 "fire ward"              12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 50],
    Refresh               85 "refresh"                12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  20 cast [Cleric 19],
    ColdWard              86 "cold ward"              12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 19],
    Turn                  87 "turn"                   12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [GOOD INT]  20 cast [Cleric 11],
    Succor                88 "succor"                 12 Standing  20 [IGNORE] [GOOD INT]  20 cast [Cleric 29],
    CreateLight           89 "create light"           12 Standing   5 [IGNORE] [INT]  20 cast [Mage 6, Cleric 6, Bard 4],
    GroupSight            90 "group sight"            12 Standing  50 [IGNORE] [INT]  20 cast [Cleric 48],
    Calm                  91 "calm"                   12 Fighting  15 [CHAR_ROOM SELF_NONO] [GOOD INT]  20 cast [Druid 1, Ranger 3],
    StoneSkin             92 "stone skin"             12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 25, Monk 52],
    ConjureElemental      93 "conjure elemental"      12 Standing  20 [IGNORE] [INT]  20 cast [Mage 12, Druid 24],
    TrueSight             94 "true sight"             12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  20 cast [Cleric 24, Paladin 27, Druid 24],
    MinorCreation         95 "minor creation"         12 Standing  20 [IGNORE] [GOOD WIS INT]  20 cast [Mage 18],
    FaerieFire            96 "faerie fire"            12 Fighting  10 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Druid 14, Ranger 19],
    FaerieFog             97 "faerie fog"             12 Standing  30 [IGNORE AREA] [INT]  20 cast [Druid 16, Ranger 21],
    Possession            98 "possession"             12 Standing  40 [OBJ_ROOM] [EVIL WIS INT]  20 cast [Cleric 31],
    PolymorphSelf         99 "polymorph self"         12 Standing  30 [IGNORE] [INT]  20 cast [Mage 8],
    Mana                 100 "mana"                   12 Fighting  75 [CHAR_ROOM SELF_NONO] [INT]  20 cast [Cleric 20, Druid 30],
    AstralWalk           101 "astral walk"            12 Standing 100 [DEFAULT_SELF] [INT]  20 cast [Mage 28],
    Resurrection         102 "resurrection"           12 Standing  30 [OBJ_ROOM] [GOOD INT]  20 cast [Cleric 21],
    HeroesFeast          103 "heroes feast"           12 Standing  40 [IGNORE] [INT]  20 cast [Cleric 39],
    GroupFly             104 "group fly"              12 Standing  50 [IGNORE] [INT]  20 cast [Mage 47],
    ElectricWard         105 "electric ward"          12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 31],
    Web                  106 "web"                    12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Druid 11, Ranger 16],
    MinorTrack           107 "minor track"            12 Standing   2 [CHAR_ROOM DEFAULT_SELF] [WIS INT]  50 cast [Mage 17, Druid 18, Monk 42],
    MajorTrack           108 "major track"            12 Standing   4 [CHAR_ROOM DEFAULT_SELF] [WIS INT]  20 cast [Mage 37, Druid 38],
    Disintegrate         109 "disintegrate"           12 Fighting  50 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Cleric 45],
    LavaStorm            110 "lava storm"             24 Fighting  30 [IGNORE VIOLENT AREA] [INT]  15 cast [Mage 50],
    Knowledge            111 "knowledge"              12 Standing  40 [IGNORE] [WIS INT]  20 cast [Mage 38],
    GroupArmor           112 "group armor"            12 Standing  50 [IGNORE] [INT]  20 cast [Cleric 47],
    GroupDetectInvisible 113 "group detect invisible" 12 Standing  50 [IGNORE] [INT]  20 cast [Mage 48],
    GroupInvisible       114 "group invisible"        12 Standing  50 [IGNORE] [INT]  20 cast [Mage 48],
    GroupCureLight       115 "group cure light"       12 Standing  30 [IGNORE] [INT]  20 cast [Cleric 46],
    Golem                116 "golem"                  12 Standing  30 [IGNORE] [INT]  20 cast [Druid 17],
    Mount                117 "mount"                  12 Standing  25 [IGNORE] [INT]  20 cast [Druid 9, Ranger 14],
    GroupWaterBreath     118 "group waterbreath"      12 Standing  50 [IGNORE] [INT]  20 cast [Mage 49, Druid 37],
    GroupRecall          119 "group recall"           12 Standing  50 [IGNORE] [INT]  20 cast [Cleric 49, Paladin 55],
    Sunray               120 "sunray"                 12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Druid 4],
    WindWalk             121 "windwalk"               12 Standing  10 [SELF_ONLY] [INT]  20 cast [Druid 7],
    Moonbeam             122 "moonbeam"               12 Standing   5 [IGNORE] [INT]  20 cast [Druid 6],
    Goodberry            123 "goodberry"              12 Standing   5 [IGNORE] [INT]  20 cast [Druid 5],
    Tree                 124 "tree"                   12 Standing  30 [IGNORE] [INT]  20 cast [Druid 8],
    AnimalSummoning      125 "ansum"                  12 Fighting  25 [IGNORE] [INT]  20 cast [Druid 5],
    Thorn                126 "thorn"                  12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Druid 1],
    CreepingDoom         127 "creeping doom"          24 Fighting  40 [IGNORE VIOLENT AREA] [INT]  20 cast [Druid 50],
    Vine                 128 "vine"                   12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Druid 10],
    NatureWalk           129 "nature walk"            12 Standing 100 [CHAR_WORLD] [WIS INT ELF]  20 cast [Druid 28],
    Hypnosis             130 "hypnosis"                5 Standing  25 [CHAR_ROOM SELF_NONO VIOLENT SKILL] [INT CHA]  20 done [Psionicist 5],
    Meditate             131 "meditate"                5 Standing   0 [SKILL] [WIS INT]  20 done [Psionicist 9],
    Scry                 132 "scry"                    5 Standing  20 [SKILL] [WIS INT]  20 done [Psionicist 7],
    Adrenalize           133 "adrenalize"              5 Standing   5 [CHAR_ROOM DEFAULT_SELF SKILL] [INT]  20 done [Psionicist 22],
    GreaterGate          134 "greater gate"            5 Standing 120 [SKILL] [WIS INT]  20 done [Psionicist 28],
    Throw                135 "throw"                   5 Standing   0 [SELF_NONO VIOLENT SKILL] [STR DEX]  20 done [Warrior 50, Thief 9, Monk 35],
    Vanish               136 "vanish"                  5 Standing   5 [SELF_ONLY SKILL] [INT]  20 done [Psionicist 1],
    LesserGate           137 "lesser gate"             5 Standing 100 [SKILL] [INT]  20 done [Psionicist 8],
    Cannibalize          138 "canibalize"              5 Standing   0 [SKILL] [INT]  20 done [Psionicist 17],
    IllusionaryShroud    139 "illusionary shroud"      5 Standing   5 [SKILL] [INT]  20 done [Psionicist 15],
    PhantasmalKiller     140 "phantasmal killer"       5 Standing  25 [SKILL] [INT]  20 done [Psionicist 13],
    EnergyWard           141 "energy ward"            12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 11],
    GreatSight           142 "great sight"             5 Standing  10 [SKILL PURE_CLASS] [INT]  20 done [Psionicist 12],
    SpellShield          143 "spell shield"            5 Standing  50 [SKILL] [INT]  20 done [Psionicist 18],
    Brew                 144 "brew"                    5 Standing  15 [SKILL] [INT]  20 done [Druid 12],
    Tan                  145 "tan"                     5 Standing  15 [SKILL] [INT]  20 done [Druid 21, Ranger 5],
    Blast                146 "blast"                   5 Standing  25 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [INT]  20 done [Psionicist 30],
    LayHands             147 "layhands"                5 Standing  35 [CHAR_ROOM DEFAULT_SELF SKILL] [INT]  20 done [Paladin 40],
    WarCry               148 "warcry"                  5 Standing   5 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [INT]  20 done [Paladin 5],
    Blessing             149 "potionblessing"          5 Standing   0 [CHAR_ROOM DEFAULT_SELF SKILL] [INT]  20 cast [Paladin 30],
    HeroicRescue         150 "hrescue"                 5 Standing   0 [SKILL] [DEX CHA]  30 done [Paladin 9],
    Thrust               151 "thrust"                  5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [DEX]  30 done [Ranger 1],
    Ration               152 "ration"                  5 Standing  10 [SKILL] [INT DEX]  30 done [Ranger 2],
    Befriend             153 "befriend"                5 Standing  15 [CHAR_ROOM SELF_NONO VIOLENT SKILL] [INT]  20 done [Druid 2, Ranger 10],
    Stun                 154 "stun"                    5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [DEX]  20 done [Ranger 40],
    Ride                 155 "ride"                    5 Standing   0 [SKILL] [INT]  20 done [Mage 22, Cleric 22, Warrior 17, Thief 17, Paladin 17, Druid 7, Psionicist 22, Ranger 12, Shifter 22],
    DoorBash             156 "doorbash"                5 Standing   0 [SKILL NOTEACH] [STR]  20 done [Warrior 8, Paladin 12],
    DrainMana            157 "drain mana"              5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [INT]  20 done [Psionicist 23],
    Levitate             158 "levitate"                5 Standing   5 [CHAR_ROOM DEFAULT_SELF SKILL] [INT]  20 done [Psionicist 6],
    Combustion           159 "combustion"              5 Standing  20 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [INT]  20 done [Psionicist 20],
    ThoughtThrow         160 "thought throw"           5 Standing  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [INT]  20 done [Psionicist 10],
    Constrict            161 "constrict"               5 Standing  10 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [STR]  20 done [Psionicist 1],
    Retreat              162 "retreat"                 5 Standing   0 [SKILL] [DEX]  20 done [Warrior 3, Monk 20],
    AcidWard             163 "acid ward"              12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 41],
    StoneFist            164 "stone fist"             12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Mage 20, Druid 35, Shifter 35, Monk 32],
    Form                 165 "form"                    5 Fighting   5 [SKILL] [INT]  30 done [Shifter 3],
    ChameleonSkin        166 "chameleon skin"          5 Standing   5 [SKILL] [INT]  30 done [Shifter 10],
    Melt                 167 "melt"                    5 Resting   10 [SKILL] [INT]  20 done [Shifter 1],
    Cocoon               168 "cocoon"                  5 Standing   0 [SKILL] [INT]  20 done [Shifter 15],
    Shift                169 "shift"                   5 Standing  20 [SKILL] [INT]  30 done [Shifter 8],
    Bind                 170 "bind"                    5 Fighting   5 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [STR DEX]  20 done [Shifter 20],
    Contract             171 "contract"                5 Fighting   5 [FIGHT_VICT VIOLENT SKILL] [STR]  20 done [Shifter 25],
    Plate                172 "plate"                   5 Standing   5 [SKILL] [INT]  30 done [Shifter 5],
    Brainstorm           173 "brainstorm"              5 Standing  50 [IGNORE VIOLENT SKILL AREA] [INT]  20 done [Psionicist 40],
    Appraise             174 "appraise"                5 Standing  10 [OBJ_INV OBJ_ROOM SKILL] [INT]  20 done [Mage 1, Cleric 1, Warrior 1, Thief 1, Paladin 1, Druid 1, Psionicist 1, Ranger 1, Shifter 1, Monk 1, Bard 1],
    Feint                175 "feint"                   5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [DEX]  30 done [Thief 10, Ranger 25],
    Limb                 176 "limb"                   10 Standing  30 [SKILL] [INT]  30 done [Shifter 35],
    Palm                 177 "palm"                    5 Standing   0 [SELF_NONO OBJ_ROOM SKILL] [DEX]  30 done [Thief 10],
    Sample               178 "sample"                  5 Standing 100 [SKILL] [INT DEX]  20 done [Shifter 30],
    Archery              179 "archery"                 5 Standing   0 [SELF_NONO VIOLENT SKILL] [STR]  20 done [Ranger 10],
    Track                180 "track"                   5 Standing   0 [SKILL] [INT]  20 done [Ranger 5, Bard 7],
    Disarm               183 "disarm"                  5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [STR INT]  20 done [Warrior 10, Thief 15, Paladin 11, Ranger 15],
    Push                 185 "push"                    5 Standing   0 [CHAR_ROOM SELF_NONO VIOLENT SKILL] [STR]  20 done [Warrior 5, Paladin 7, Monk 10],
    Dodge                186 "dodge"                   5 Standing   0 [SKILL] [DEX]  30 done [Warrior 4, Thief 7, Paladin 8, Ranger 8, Shifter 35, Monk 12],
    Berserk              187 "berserk"                 5 Standing  10 [SKILL] [STR]  20 done [Warrior 6, Monk 50],
    DualWield            188 "dual wield"              5 Standing   0 [SKILL] [DEX]   5 done [Warrior 10, Thief 15],
    QuickDraw            189 "quick draw"              5 Standing   0 [SKILL] [DEX]  50 done [Thief 18],
    Trip                 190 "trip"                    5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [STR]  20 done [Thief 9, Monk 25, Bard 19],
    Circle               191 "circle"                  5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [DEX]  30 done [Thief 26],
    Search               192 "search"                  5 Standing  10 [SKILL] [INT DEX]  30 done [Thief 22],
    Melee1               193 "melee1"                  5 Standing   0 [SKILL] [DEX]  30 done [Mage 25, Cleric 25, Warrior 11, Thief 15, Paladin 15, Druid 25, Psionicist 25, Ranger 15, Shifter 23, Monk 15, Bard 16],
    Melee2               194 "melee2"                  5 Standing   0 [SKILL] [DEX]  30 done [Cleric 50, Warrior 22, Thief 30, Paladin 30, Druid 40, Psionicist 50, Ranger 30, Shifter 45, Monk 30, Bard 31],
    Melee3               195 "melee3"                  5 Standing   0 [SKILL] [DEX]  30 done [Cleric 75, Warrior 34, Thief 45, Paladin 45, Druid 75, Psionicist 75, Ranger 45, Shifter 75, Monk 45, Bard 46],
    ContinualLight       196 "continual light"        12 Standing 100 [OBJ_INV OBJ_ROOM] [INT]  20 cast [Mage 20],
    ContinualDark        197 "continual dark"         12 Standing 100 [OBJ_INV OBJ_ROOM] [INT]  20 cast [Mage 20],
    Melee4               198 "melee4"                  5 Standing   0 [SKILL] [DEX]  30 done [Cleric 100, Warrior 45, Thief 66, Paladin 65, Druid 100, Psionicist 100, Ranger 66, Shifter 100, Monk 60, Bard 66],
    GroupAstral          199 "group astral"           12 Standing  50 [IGNORE] [INT]  20 cast [Mage 50],
    RayOfPurification    200 "ray of purification"    12 Standing  10 [CHAR_ROOM DEFAULT_SELF] [GOOD INT]  20 cast [Cleric 50],
    Wings                201 "wings"                   5 Fighting   5 [SKILL] [INT]  30 done [Shifter 25],
    Gills                202 "gills"                   5 Fighting   5 [SKILL] [INT]  30 done [Shifter 30],
    Trace                203 "trace"                   5 Fighting   5 [SKILL] [INT]  30 done [],
    Lullabye             204 "lullabye"               12 Standing  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Bard 12],
    Silence              205 "silence"                12 Standing  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Bard 45],
    Terror               206 "terror"                 12 Standing  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Bard 30],
    Blur                 208 "blur"                    5 Standing   5 [CHAR_ROOM DEFAULT_SELF FIGHT_VICT] [INT]  20 cast [Bard 7],
    Friends              209 "friends"                12 Standing  15 [CHAR_ROOM SELF_NONO VIOLENT] [INT CHA FEMALE]   5 cast [Bard 18],
    Suggestion           210 "suggestion"             12 Standing   5 [CHAR_ROOM VIOLENT] [CHA]  20 done [Bard 40],
    Inspire              211 "inspire"                12 Fighting  15 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Bard 25],
    Slow                 212 "slow"                   12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Bard 38],
    Despair              213 "despair"                12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Bard 33],
    Haste                214 "haste"                  12 Fighting  25 [CHAR_ROOM DEFAULT_SELF] [INT]  20 cast [Bard 52],
    Melee5               215 "melee5"                  5 Standing   0 [SKILL] [DEX]  30 done [Cleric 125, Warrior 63, Thief 82, Paladin 82, Druid 125, Psionicist 125, Ranger 82, Shifter 125, Monk 75, Bard 82],
    Melee6               216 "melee6"                  5 Standing   0 [SKILL] [DEX]  30 done [Warrior 76, Thief 100, Paladin 100, Ranger 100, Monk 90, Bard 100],
    Melee7               217 "melee7"                  5 Standing   0 [SKILL] [DEX]  30 done [Warrior 89, Thief 116, Paladin 116, Ranger 116, Monk 125, Bard 116],
    Melee8               218 "melee8"                  5 Standing   0 [SKILL] [DEX]  30 done [Warrior 102, Thief 125, Paladin 125, Ranger 125, Bard 125],
    Melee9               219 "melee9"                  5 Standing   0 [SKILL] [DEX]  30 done [Warrior 115],
    Melee10              220 "melee10"                 5 Standing   0 [SKILL] [DEX]  30 done [Warrior 125],
    Melee11              221 "melee11"                 5 Standing   0 [SKILL] [DEX]  30 done [],
    ElectricShield       222 "elecshield"             12 Standing  20 [CHAR_ROOM SELF_ONLY] [GOOD INT]  20 cast [Mage 63, Cleric 93],
    ColdShield           223 "coldshield"             12 Standing  20 [CHAR_ROOM SELF_ONLY] [GOOD INT]  20 cast [Mage 87, Druid 58, Bard 75],
    PoisonShield         224 "poisonshield"           12 Standing  20 [CHAR_ROOM SELF_ONLY] [GOOD INT]  20 cast [Cleric 63, Druid 91, Ranger 105, Monk 115, Bard 108],
    EnergyShield         225 "energyshield"           12 Standing  20 [CHAR_ROOM SELF_ONLY] [GOOD INT]  20 cast [Paladin 93],
    VampireShield        226 "vampshield"             12 Standing  20 [CHAR_ROOM SELF_ONLY] [GOOD INT]  20 cast [Mage 107, Psionicist 106],
    ManaShield           227 "manashield"             12 Standing  20 [CHAR_ROOM SELF_ONLY] [GOOD INT]  20 cast [Psionicist 92],
    AcidShield           231 "acidshield"             12 Standing  20 [CHAR_ROOM SELF_ONLY] [GOOD INT]  20 cast [Druid 109, Ranger 90],
    Flail                325 "flail"                   5 Standing   0 [IGNORE VIOLENT SKILL AREA] [STR DEX]  20 done [Warrior 75],
    Divert               326 "divert"                  5 Standing   0 [CHAR_ROOM SELF_NONO SKILL] [STR DEX]  20 done [Thief 73],
    Gouge                327 "gouge"                   5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [STR DEX]  20 done [Thief 70],
    BlindFighting        328 "blind fighting"          5 Standing   0 [SKILL] [DEX]  30 done [Warrior 75, Thief 75, Paladin 80, Ranger 80, Bard 85],
    Tolerance            329 "tolerance"               5 Standing   5 [SKILL] [INT]  20 done [Psionicist 55],
    Ego                  330 "ego"                     5 Standing   5 [CHAR_ROOM SELF_NONO VIOLENT SKILL] [INT]  20 done [Psionicist 60],
    Awe                  331 "awe"                     5 Standing   5 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [WIS INT CON]  20 done [Psionicist 80],
    ShieldPunch          332 "spunch"                  5 Standing   5 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [STR DEX AC]  20 done [Warrior 40, Paladin 50],
    ShieldBlock          333 "sblock"                  5 Fighting   5 [SKILL] [DEX]  20 done [Warrior 40, Paladin 50, Ranger 50],
    Unweave              334 "unweave"                12 Standing  50 [IGNORE VIOLENT SKILL AREA] [INT DEX]  20 cast [Bard 90],
    Explode              335 "explode"                 5 Standing  20 [IGNORE VIOLENT SKILL AREA] [STR DEX]  20 done [Shifter 65],
    MoveShield           336 "moveshield"             12 Standing  20 [CHAR_ROOM SELF_ONLY] [GOOD INT]  20 cast [Paladin 110, Monk 100],
    Pulse                337 "pulse"                   5 Fighting 120 [VIOLENT SKILL AREA] [DEX]  20 done [Psionicist 75],
    Aura                 338 "aura"                    5 Fighting  20 [SKILL] []  20 done [Paladin 20],
    Enforest             343 "enforest"               30 Standing  20 [IGNORE] [INT DEX]  20 cast [Druid 32],
    Probe                345 "probe"                   5 Standing  30 [SKILL] []  20 done [Psionicist 15],
    Pinch                346 "pinch"                   5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL] [DEX]  20 done [Monk 56],
    GroupHeal            347 "group heal"             12 Standing  75 [IGNORE PURE_CLASS] [INT]  20 cast [Cleric 69, Monk 80],
    HardenWeapon         349 "harden weapon"          12 Standing 100 [OBJ_INV OBJ_ROOM] [GOOD INT]  20 cast [Ranger 40],
    Gust                 350 "gust"                   12 Fighting  15 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT] [INT]  20 cast [Monk 5],
    GroupAttack          351 "gattack"                 5 Standing   5 [VIOLENT SKILL] []  10 done [Monk 10],
    ChargeElements       352 "charge elements"         5 Standing   5 [SKILL] []   5 done [Monk 31],
    MonkKick             353 "mkick"                   5 Fighting   5 [CHAR_ROOM FIGHT_VICT VIOLENT SKILL] []   5 done [Monk 20],
    Inferno              354 "inferno"                30 Standing  70 [IGNORE AREA] [WIS INT]  20 cast [],
    Balance              355 "balance"                 5 Dead       5 [SKILL PURE_CLASS] []   5 done [Thief 17],
    Taunt                356 "taunt"                   5 Standing   0 [CHAR_ROOM SELF_NONO SKILL] [STR DEX]  20 done [Monk 18],
    Fury                 361 "fury"                    5 Standing   0 [CHAR_ROOM FIGHT_VICT SELF_NONO VIOLENT SKILL PURE_CLASS] [WIS DEX]  30 done [Monk 44],
    PoisonGasBreath      362 "poison gas breath"      24 Standing  30 [CHAR_ROOM SELF_ONLY] [INT]  20 cast [],
    FrostBreath          363 "frost breath"           24 Standing  30 [CHAR_ROOM SELF_ONLY] [INT]  20 cast [],
    AcidBreath           364 "acid breath"            24 Standing  30 [CHAR_ROOM SELF_ONLY] [INT]  20 cast [],
    LightningBreath      365 "lightning breath"       24 Standing  30 [CHAR_ROOM SELF_ONLY] [INT]  20 cast [],
}

/// `SKILL_FIRE_AURA` to `SKILL_NOVA_AURA`. None of them is a skill of its own: whoever knows
/// [`Skill::Aura`] can have each for which they have the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Aura {
    Fire,
    Ice,
    Acid,
    Decompose,
    Protection,
    Lightning,
    Reflection,
    Nova,
}

impl Aura {
    /// In the order of the list.
    pub const ALL: [Aura; 8] = [
        Aura::Fire,
        Aura::Ice,
        Aura::Acid,
        Aura::Decompose,
        Aura::Protection,
        Aura::Lightning,
        Aura::Reflection,
        Aura::Nova,
    ];

    /// In spells.h.
    pub fn number(self) -> i32 {
        match self {
            Aura::Fire => 339,
            Aura::Ice => 340,
            Aura::Acid => 341,
            Aura::Decompose => 348,
            Aura::Protection => 357,
            Aura::Lightning => 358,
            Aura::Reflection => 359,
            Aura::Nova => 360,
        }
    }
}
