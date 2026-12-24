//! What a new character can be: its six rolls, the races and classes that they allow, and what
//! else is drawn. The tables are those of `char_create.c`, and the order in which numbers are
//! drawn is that of `nanny` in `interpreter.c`: it decides who somebody becomes.

use crate::random::Random;

/// Strength, intelligence, wisdom, dexterity, constitution and charisma, in the order in which
/// they are drawn.
pub type Scores = [i32; 6];

pub(super) const STRENGTH: usize = 0;
const NAMES: [&str; 6] = ["STR", "INT", "WIS", "DEX", "CON", "CHA"];

/// Three dice for each of them.
pub(super) fn roll(random: &mut impl Random) -> Scores {
    std::array::from_fn(|_| random.dice(3, 6))
}

/// `STR=9,  INT=12,` and so on.
pub(super) fn list(scores: &Scores) -> String {
    let parts = NAMES.iter().zip(scores);
    let parts: Vec<_> = parts
        .map(|(name, score)| format!("{name}={score}"))
        .collect();
    parts.join(",  ")
}

/// A set of classes, as `CLASS_` in `structs.h` has them: somebody can have up to three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Classes(pub u16);

const MAGE: u16 = 1;
const CLERIC: u16 = 1 << 1;
const WARRIOR: u16 = 1 << 2;
const THIEF: u16 = 1 << 3;
const PALADIN: u16 = 1 << 4;
const DRUID: u16 = 1 << 5;
const PSIONIST: u16 = 1 << 6;
const RANGER: u16 = 1 << 7;
const SHIFTER: u16 = 1 << 8;
const MONK: u16 = 1 << 9;
const BARD: u16 = 1 << 10;

/// What each class asks for: the least of each score, and the alignments that it allows.
#[derive(Clone, Copy, Debug)]
pub struct Needs(pub u16, pub Scores, pub u8);

pub static CLASSES: [Needs; 11] = [
    Needs(MAGE, [0, 9, 0, 0, 0, 0], ANY),
    Needs(CLERIC, [0, 0, 9, 0, 0, 0], ANY),
    Needs(WARRIOR, [9, 0, 0, 0, 9, 0], ANY),
    Needs(THIEF, [0, 9, 0, 9, 0, 0], ANY),
    Needs(PALADIN, [9, 0, 9, 0, 9, 9], EXTREMELY_GOOD),
    Needs(DRUID, [0, 9, 9, 0, 0, 0], ANY),
    Needs(PSIONIST, [0, 9, 9, 0, 9, 0], ANY),
    Needs(RANGER, [9, 0, 9, 9, 0, 0], ANY),
    Needs(SHIFTER, [0, 0, 9, 9, 0, 0], ANY),
    Needs(MONK, [9, 0, 9, 9, 9, 0], ANY),
    Needs(BARD, [0, 0, 9, 9, 0, 9], ANY),
];

/// Something that a race can be, as the player reads it.
#[derive(Clone, Copy, Debug)]
pub struct Choice(pub &'static str, pub Classes);

/// How somebody behaved as they grew up, a bit for each choice.
const EXTREMELY_EVIL: u8 = 1;
const EVIL: u8 = 1 << 1;
const RATHER_EVIL: u8 = 1 << 2;
const NEUTRAL: u8 = 1 << 3;
const RATHER_GOOD: u8 = 1 << 4;
const GOOD: u8 = 1 << 5;
const EXTREMELY_GOOD: u8 = 1 << 6;
const ANY: u8 = 0x7f;

/// The text for each, in the order of the bits, and the alignment that it gives.
pub(super) const BEHAVIOR: [(&str, i32); 7] = [
    ("Extremely Evil", -1000),
    ("Evil", -600),
    ("Neutral Evil", -350),
    ("Neutral", 0),
    ("Neutral Good", 350),
    ("Good", 600),
    ("Extremely Good", 1000),
];

/// The least, and what each of so many steps adds, of which at least one is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Size(pub i32, pub i32, pub i32);

impl Size {
    pub(super) fn draw(self, random: &mut impl Random) -> i32 {
        self.0 + self.1 * random.number(1, self.2)
    }
}

#[derive(Debug)]
pub struct Race {
    /// `RACE_` in `race.h`.
    pub number: i32,
    pub name: &'static str,
    /// Between which numbers each roll must be, with both of them.
    pub rolls: [(i32, i32); 6],
    /// What is added to each roll.
    pub changes: Scores,
    pub alignments: u8,
    pub classes: &'static [Choice],
    /// The weight and height of a man, those of a woman, and the age in years.
    pub sizes: [Size; 5],
}

/// By number, so that nothing else about a race can differ.
impl PartialEq for Race {
    fn eq(&self, other: &Race) -> bool {
        self.number == other.number
    }
}

impl Race {
    pub(super) fn allows(&self, scores: &Scores) -> bool {
        let mut each = self.rolls.iter().zip(scores);
        each.all(|((least, most), score)| (least..=most).contains(&score))
    }

    /// The choices of a player with these rolls, in order.
    pub(super) fn choices(scores: &Scores) -> Vec<&'static Race> {
        RACES.iter().filter(|race| race.allows(scores)).collect()
    }

    /// What somebody of this race can be with these scores, in which the changes are.
    pub(super) fn careers(&self, scores: &Scores) -> Vec<Choice> {
        let has = |needs: &Needs| {
            needs
                .1
                .iter()
                .zip(scores)
                .all(|(least, score)| score >= least)
        };
        let mut choices = self.classes.to_vec();
        choices.retain(|Choice(_, classes)| classes.each().all(has));
        choices
    }
}

impl Classes {
    fn each(self) -> impl Iterator<Item = &'static Needs> {
        CLASSES.iter().filter(move |needs| self.0 & needs.0 != 0)
    }

    /// The places in [`BEHAVIOR`] of the choices that a race and classes leave. If there are
    /// none, they are neutral.
    pub(super) fn behavior(self, race: &Race) -> Vec<usize> {
        let mut left = self
            .each()
            .fold(race.alignments, |left, needs| left & needs.2);
        if left == 0 {
            left = NEUTRAL;
        }
        (0..BEHAVIOR.len())
            .filter(|n| left & (1 << n) != 0)
            .collect()
    }
}

const fn race(
    number: i32,
    name: &'static str,
    rolls: [(i32, i32); 6],
    changes: Scores,
    alignments: u8,
    classes: &'static [Choice],
    sizes: [Size; 5],
) -> Race {
    Race {
        number,
        name,
        rolls,
        changes,
        alignments,
        classes,
        sizes,
    }
}

/// In the order of the choices.
pub static RACES: [Race; 26] = [
    race(
        0,
        "Human",
        [(3, 18), (3, 18), (3, 18), (3, 18), (3, 18), (3, 18)],
        [0, 0, 0, 0, 0, 0],
        ANY,
        HUMAN,
        [
            Size(140, 6, 10),
            Size(60, 2, 10),
            Size(100, 6, 10),
            Size(59, 2, 10),
            Size(15, 1, 4),
        ],
    ),
    race(
        1,
        "Elf",
        [(3, 18), (8, 18), (3, 18), (6, 18), (7, 18), (8, 18)],
        [0, 0, 0, 1, -1, 0],
        NEUTRAL | RATHER_GOOD | GOOD | EXTREMELY_GOOD,
        ELF,
        [
            Size(90, 3, 10),
            Size(55, 1, 10),
            Size(70, 6, 10),
            Size(50, 1, 10),
            Size(100, 5, 6),
        ],
    ),
    race(
        50,
        "Forest Elf",
        [(4, 18), (8, 18), (3, 18), (6, 18), (6, 18), (8, 18)],
        [0, 0, 0, 1, -3, 1],
        NEUTRAL | RATHER_GOOD | GOOD | EXTREMELY_GOOD,
        FOREST_ELF,
        [
            Size(90, 3, 10),
            Size(55, 1, 10),
            Size(70, 6, 10),
            Size(50, 1, 10),
            Size(100, 5, 6),
        ],
    ),
    race(
        29,
        "Drow",
        [(3, 18), (8, 18), (6, 18), (6, 18), (4, 18), (8, 18)],
        [0, 1, 0, 2, -2, -1],
        EXTREMELY_EVIL | EVIL | RATHER_EVIL,
        DROW,
        [
            Size(90, 3, 10),
            Size(55, 1, 10),
            Size(70, 6, 10),
            Size(50, 1, 10),
            Size(100, 5, 6),
        ],
    ),
    race(
        49,
        "Half Elf",
        [(3, 18), (4, 18), (3, 18), (6, 18), (6, 18), (3, 18)],
        [0, 0, 0, 0, 0, 0],
        ANY,
        HALF_ELF,
        [
            Size(110, 3, 12),
            Size(60, 2, 6),
            Size(85, 3, 12),
            Size(58, 2, 6),
            Size(15, 1, 6),
        ],
    ),
    race(
        2,
        "Dwarf",
        [(8, 18), (3, 18), (3, 18), (3, 17), (11, 18), (3, 17)],
        [0, 0, 0, 0, 2, -1],
        ANY,
        DWARF,
        [
            Size(130, 4, 10),
            Size(43, 1, 10),
            Size(105, 4, 10),
            Size(41, 1, 10),
            Size(40, 5, 6),
        ],
    ),
    race(
        3,
        "Hobbit",
        [(7, 18), (6, 18), (3, 17), (7, 18), (10, 18), (3, 18)],
        [-1, 0, 0, 1, 0, 0],
        ANY,
        HOBBIT,
        [
            Size(52, 5, 4),
            Size(32, 2, 8),
            Size(48, 5, 4),
            Size(30, 2, 8),
            Size(20, 3, 4),
        ],
    ),
    race(
        4,
        "Gnome",
        [(6, 18), (6, 18), (3, 18), (3, 18), (8, 18), (3, 18)],
        [0, 1, -1, 0, 0, 0],
        ANY,
        GNOME_OR_GOBLIN,
        [
            Size(72, 5, 4),
            Size(38, 1, 6),
            Size(68, 5, 4),
            Size(36, 1, 6),
            Size(60, 3, 12),
        ],
    ),
    race(
        5,
        "Doppleganger",
        [(3, 18), (3, 18), (3, 18), (3, 18), (3, 18), (3, 18)],
        [-1, 1, 1, 0, -1, 0],
        ANY,
        DOPPLEGANGER,
        [
            Size(140, 6, 10),
            Size(60, 2, 10),
            Size(100, 6, 10),
            Size(59, 2, 10),
            Size(15, 1, 4),
        ],
    ),
    race(
        52,
        "Hill Giant",
        [(11, 18), (3, 17), (3, 17), (4, 18), (3, 18), (3, 16)],
        [3, -1, -1, -2, 0, 0],
        EXTREMELY_EVIL,
        GIANT_OR_CYCLOPS,
        [
            Size(1800, 4, 100),
            Size(115, 5, 12),
            Size(1500, 5, 100),
            Size(132, 6, 12),
            Size(28, 2, 10),
        ],
    ),
    race(
        51,
        "Half Orc",
        [(5, 18), (3, 17), (3, 17), (3, 18), (5, 18), (3, 16)],
        [1, -1, 1, 0, -1, 0],
        ANY,
        HALF_ORC,
        [
            Size(150, 5, 13),
            Size(60, 2, 10),
            Size(140, 5, 13),
            Size(59, 2, 10),
            Size(10, 1, 4),
        ],
    ),
    race(
        22,
        "Orc",
        [(5, 18), (3, 17), (3, 17), (3, 18), (5, 18), (3, 16)],
        [2, 0, 0, 0, -1, -1],
        EXTREMELY_EVIL | EVIL,
        ORC,
        [
            Size(150, 5, 13),
            Size(60, 2, 10),
            Size(140, 5, 13),
            Size(59, 2, 10),
            Size(10, 1, 4),
        ],
    ),
    race(
        58,
        "Pixie",
        [(6, 18), (3, 18), (3, 18), (3, 18), (4, 18), (3, 18)],
        [-4, 1, 0, 3, -2, -1],
        ANY,
        PIXIE,
        [
            Size(24, 2, 12),
            Size(24, 1, 12),
            Size(22, 2, 10),
            Size(22, 1, 12),
            Size(20, 3, 4),
        ],
    ),
    race(
        10,
        "Avian",
        [(3, 17), (6, 18), (6, 18), (8, 18), (3, 18), (3, 17)],
        [-2, 1, 1, 2, -1, 0],
        ANY,
        AVIAN,
        [
            Size(72, 5, 4),
            Size(38, 1, 6),
            Size(68, 5, 4),
            Size(36, 1, 6),
            Size(60, 3, 12),
        ],
    ),
    race(
        7,
        "Canis",
        [(5, 18), (3, 17), (3, 17), (6, 18), (4, 18), (3, 18)],
        [1, -1, -1, 1, 0, 0],
        ANY,
        CANIS,
        [
            Size(72, 5, 4),
            Size(38, 1, 6),
            Size(68, 5, 4),
            Size(36, 1, 6),
            Size(60, 3, 12),
        ],
    ),
    race(
        6,
        "Felis",
        [(3, 17), (5, 18), (5, 18), (7, 18), (3, 18), (3, 17)],
        [-1, 1, 1, -1, 0, 0],
        ANY,
        FELIS,
        [
            Size(72, 5, 4),
            Size(38, 1, 6),
            Size(68, 5, 4),
            Size(36, 1, 6),
            Size(60, 3, 12),
        ],
    ),
    race(
        8,
        "Reptile",
        [(3, 18), (3, 17), (3, 17), (6, 18), (3, 18), (3, 17)],
        [1, -1, -1, 2, -1, -1],
        EXTREMELY_EVIL | EVIL | RATHER_EVIL | NEUTRAL,
        REPTILE,
        [
            Size(140, 6, 10),
            Size(60, 2, 10),
            Size(100, 6, 10),
            Size(59, 2, 10),
            Size(15, 1, 4),
        ],
    ),
    race(
        23,
        "Goblin",
        [(3, 16), (5, 18), (5, 18), (9, 18), (3, 18), (3, 17)],
        [-2, 2, 2, 2, -2, -3],
        EXTREMELY_EVIL | EVIL | RATHER_EVIL | NEUTRAL,
        GNOME_OR_GOBLIN,
        [
            Size(72, 5, 4),
            Size(38, 1, 6),
            Size(68, 5, 4),
            Size(36, 1, 6),
            Size(60, 3, 12),
        ],
    ),
    race(
        32,
        "Minotaur",
        [(9, 18), (3, 17), (3, 17), (3, 17), (5, 18), (3, 17)],
        [2, -2, -2, 1, 1, -2],
        EXTREMELY_EVIL | EVIL | RATHER_EVIL | NEUTRAL,
        MINOTAUR,
        [
            Size(150, 5, 13),
            Size(60, 2, 10),
            Size(140, 5, 13),
            Size(59, 2, 10),
            Size(10, 1, 4),
        ],
    ),
    race(
        33,
        "Cyclops",
        [(9, 18), (3, 17), (3, 17), (3, 17), (5, 18), (3, 17)],
        [2, -2, -2, -2, 2, -2],
        EXTREMELY_EVIL | EVIL,
        GIANT_OR_CYCLOPS,
        [
            Size(150, 5, 13),
            Size(60, 2, 10),
            Size(140, 5, 13),
            Size(59, 2, 10),
            Size(10, 1, 4),
        ],
    ),
    race(
        36,
        "Skexie",
        [(3, 16), (5, 18), (5, 18), (5, 18), (3, 18), (3, 17)],
        [-2, 1, 1, 2, -1, 0],
        ANY,
        SKEXIE,
        [
            Size(24, 2, 12),
            Size(24, 1, 12),
            Size(22, 2, 10),
            Size(22, 1, 12),
            Size(20, 3, 4),
        ],
    ),
    race(
        53,
        "Stone Giant",
        [(9, 18), (3, 17), (3, 17), (3, 16), (6, 18), (3, 18)],
        [3, -2, -2, -2, 1, 0],
        EXTREMELY_EVIL,
        GIANT_OR_CYCLOPS,
        [
            Size(1800, 4, 100),
            Size(115, 5, 12),
            Size(1500, 5, 100),
            Size(132, 6, 12),
            Size(28, 2, 10),
        ],
    ),
    race(
        54,
        "Frost Giant",
        [(9, 18), (3, 17), (3, 17), (3, 16), (6, 18), (3, 18)],
        [3, -2, -2, -2, 1, 0],
        EXTREMELY_EVIL,
        GIANT_OR_CYCLOPS,
        [
            Size(1800, 4, 100),
            Size(115, 5, 12),
            Size(1500, 5, 100),
            Size(132, 6, 12),
            Size(28, 2, 10),
        ],
    ),
    race(
        55,
        "Fire Giant",
        [(9, 18), (3, 17), (3, 17), (3, 16), (6, 18), (3, 18)],
        [3, -2, -2, -2, 1, 0],
        EXTREMELY_EVIL,
        GIANT_OR_CYCLOPS,
        [
            Size(1800, 4, 100),
            Size(115, 5, 12),
            Size(1500, 5, 100),
            Size(132, 6, 12),
            Size(28, 2, 10),
        ],
    ),
    race(
        56,
        "Cloud Giant",
        [(9, 18), (3, 17), (3, 17), (3, 16), (6, 18), (3, 18)],
        [3, -2, -2, -2, 1, 0],
        EXTREMELY_EVIL,
        GIANT_OR_CYCLOPS,
        [
            Size(1800, 4, 100),
            Size(115, 5, 12),
            Size(1500, 5, 100),
            Size(132, 6, 12),
            Size(28, 2, 10),
        ],
    ),
    race(
        57,
        "Storm Giant",
        [(9, 18), (3, 17), (3, 17), (3, 16), (6, 18), (3, 18)],
        [3, -2, -2, -2, 1, 0],
        EXTREMELY_EVIL,
        GIANT_OR_CYCLOPS,
        [
            Size(1800, 4, 100),
            Size(115, 5, 12),
            Size(1500, 5, 100),
            Size(132, 6, 12),
            Size(28, 2, 10),
        ],
    ),
];

const HUMAN: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Paladin", Classes(PALADIN)),
    Choice("Ranger", Classes(RANGER)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Druid", Classes(DRUID)),
    Choice("Thief", Classes(THIEF)),
    Choice("Bard", Classes(BARD)),
    Choice("Psionist", Classes(PSIONIST)),
    Choice("Monk", Classes(MONK)),
];
const ELF: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Ranger", Classes(RANGER)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Psionist", Classes(PSIONIST)),
    Choice("Monk", Classes(MONK)),
    Choice("Warrior/Mage", Classes(MAGE | WARRIOR)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Warrior/Thief/Mage", Classes(MAGE | WARRIOR | THIEF)),
    Choice("Mage/Thief", Classes(MAGE | THIEF)),
];
const FOREST_ELF: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Ranger", Classes(RANGER)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Psionist", Classes(PSIONIST)),
    Choice("Monk", Classes(MONK)),
    Choice("Ranger/Cleric", Classes(CLERIC | RANGER)),
    Choice("Warrior/Mage", Classes(MAGE | WARRIOR)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Warrior/Thief/Mage", Classes(MAGE | WARRIOR | THIEF)),
    Choice("Mage/Thief", Classes(MAGE | THIEF)),
];
const DROW: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Psionist", Classes(PSIONIST)),
    Choice("Warrior/Mage", Classes(MAGE | WARRIOR)),
    Choice("Warrior/Thief/Mage", Classes(MAGE | WARRIOR | THIEF)),
    Choice("Mage/Thief", Classes(MAGE | THIEF)),
];
const HALF_ELF: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Ranger", Classes(RANGER)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Druid", Classes(DRUID)),
    Choice("Thief", Classes(THIEF)),
    Choice("Bard", Classes(BARD)),
    Choice("Psionist", Classes(PSIONIST)),
    Choice("Monk", Classes(MONK)),
    Choice("Warrior/Cleric", Classes(CLERIC | WARRIOR)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Warrior/Mage", Classes(MAGE | WARRIOR)),
    Choice("Cleric/Mage", Classes(MAGE | CLERIC)),
    Choice("Thief/Mage", Classes(MAGE | THIEF)),
    Choice("Warrior/Mage/Cleric", Classes(MAGE | CLERIC | WARRIOR)),
    Choice("Warrior/Mage/Thief", Classes(MAGE | WARRIOR | THIEF)),
];
const DWARF: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Warrior/Cleric", Classes(CLERIC | WARRIOR)),
];
const HOBBIT: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
];
const GNOME_OR_GOBLIN: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Warrior/Cleric", Classes(CLERIC | WARRIOR)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Cleric/Thief", Classes(CLERIC | THIEF)),
];
const DOPPLEGANGER: &[Choice] = &[Choice("Shapeshifter", Classes(SHIFTER))];
const GIANT_OR_CYCLOPS: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
];
const HALF_ORC: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Bard", Classes(BARD)),
    Choice("Psionist", Classes(PSIONIST)),
    Choice("Monk", Classes(MONK)),
    Choice("Thief/Cleric", Classes(CLERIC | THIEF)),
    Choice("Thief/Mage", Classes(MAGE | THIEF)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Warrior/Mage", Classes(MAGE | WARRIOR)),
    Choice("Warrior/Cleric", Classes(CLERIC | WARRIOR)),
];
const ORC: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Psionist", Classes(PSIONIST)),
    Choice("Cleric/Thief", Classes(CLERIC | THIEF)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Warrior/Mage", Classes(MAGE | WARRIOR)),
];
const PIXIE: &[Choice] = &[
    Choice("Cleric", Classes(CLERIC)),
    Choice("Druid", Classes(DRUID)),
    Choice("Mage", Classes(MAGE)),
    Choice("Thief", Classes(THIEF)),
    Choice("Cleric/Thief", Classes(CLERIC | THIEF)),
    Choice("Thief/Mage", Classes(MAGE | THIEF)),
    Choice("Cleric/Mage", Classes(MAGE | CLERIC)),
];
const AVIAN: &[Choice] = &[
    Choice("Cleric", Classes(CLERIC)),
    Choice("Druid", Classes(DRUID)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric/Mage", Classes(MAGE | CLERIC)),
    Choice("Bard", Classes(BARD)),
    Choice("Thief", Classes(THIEF)),
    Choice("Bard/Thief", Classes(THIEF | BARD)),
    Choice("Ranger", Classes(RANGER)),
    Choice("Psionist", Classes(PSIONIST)),
];
const CANIS: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Ranger", Classes(RANGER)),
    Choice("Thief", Classes(THIEF)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Monk", Classes(MONK)),
    Choice("Bard", Classes(BARD)),
];
const FELIS: &[Choice] = &[
    Choice("Cleric", Classes(CLERIC)),
    Choice("Druid", Classes(DRUID)),
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric/Mage", Classes(MAGE | CLERIC)),
    Choice("Bard", Classes(BARD)),
    Choice("Psionist", Classes(PSIONIST)),
    Choice("Monk", Classes(MONK)),
];
const REPTILE: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Ranger", Classes(RANGER)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Thief", Classes(THIEF)),
    Choice("Druid", Classes(DRUID)),
];
const MINOTAUR: &[Choice] = &[
    Choice("Warrior", Classes(WARRIOR)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Mage", Classes(MAGE)),
    Choice("Warrior/Cleric", Classes(CLERIC | WARRIOR)),
    Choice("Warrior/Thief", Classes(WARRIOR | THIEF)),
    Choice("Cleric/Thief", Classes(CLERIC | THIEF)),
    Choice("Warrior/Mage", Classes(MAGE | WARRIOR)),
    Choice("Mage/Thief", Classes(MAGE | THIEF)),
    Choice("Cleric/Mage", Classes(MAGE | CLERIC)),
    Choice("Warrior/Thief/Mage", Classes(MAGE | WARRIOR | THIEF)),
    Choice("Warrior/Mage/Cleric", Classes(MAGE | CLERIC | WARRIOR)),
    Choice("Mage/Cleric/Thief", Classes(MAGE | CLERIC | THIEF)),
];
const SKEXIE: &[Choice] = &[
    Choice("Mage", Classes(MAGE)),
    Choice("Cleric", Classes(CLERIC)),
    Choice("Thief", Classes(THIEF)),
    Choice("Cleric/Thief", Classes(CLERIC | THIEF)),
    Choice("Mage/Thief", Classes(MAGE | THIEF)),
    Choice("Cleric/Mage", Classes(MAGE | CLERIC)),
    Choice("Ranger", Classes(RANGER)),
    Choice("Druid", Classes(DRUID)),
];
