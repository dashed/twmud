//! What magic makes of somebody.

use crate::calendar::SECONDS_IN_A_YEAR;
use crate::find::best_named;
use crate::world::number::MonsterNumber;

/// Another shape that somebody can get by a spell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Polymorph {
    kind: MonsterNumber,
    /// How old they are in it.
    years: i64,
    is_a_tree: bool,
}

impl Polymorph {
    /// What a druid becomes. It is stronger than its kind, by their level.
    pub const TREE: Polymorph = Polymorph {
        kind: MonsterNumber(29606),
        // What is in no list is so old: `GetPolyAge`.
        years: 25,
        is_a_tree: true,
    };

    /// By its name, or without one the best that somebody of this level can be.
    pub fn named(word: &[u8], level: u8) -> Option<Polymorph> {
        let (kind, years) = best_named(&KINDS, word, level)?;
        Some(Polymorph {
            kind: MonsterNumber(*kind),
            years: *years,
            is_a_tree: false,
        })
    }

    /// Whoever gets the shape has a new monster of this kind made for it.
    pub fn kind(self) -> MonsterNumber {
        self.kind
    }

    pub(super) fn is_a_tree(self) -> bool {
        self.is_a_tree
    }

    /// In seconds.
    pub(super) fn age(self) -> i64 {
        self.years * SECONDS_IN_A_YEAR
    }
}

/// What it is called, from which level on, and which monster it is, so many years old: `PolyList` in
/// poly.h.
const KINDS: [(&str, u8, (i32, i64)); 66] = [
    ("giant-rat", 1, (50, 25)),
    ("kobold-peon", 2, (51, 25)),
    ("rock-toad", 3, (52, 15)),
    ("pixie-guard", 4, (53, 50)),
    ("beetle", 5, (54, 100)),
    ("goblin", 6, (55, 66)),
    ("snake", 7, (56, 7)),
    ("brownie", 8, (57, 15)),
    ("cougar", 9, (58, 10)),
    ("orc", 10, (59, 17)),
    ("wolf", 11, (60, 20)),
    ("ogre", 12, (61, 25)),
    ("lion", 13, (62, 15)),
    ("lizardman", 14, (63, 35)),
    ("warg", 15, (64, 37)),
    ("troll", 16, (65, 44)),
    ("spider", 17, (66, 19)),
    ("hill", 18, (67, 44)),
    ("beast", 19, (68, 120)),
    ("quickling", 20, (69, 111)),
    ("gorgon", 21, (70, 67)),
    ("githyanki", 22, (71, 143)),
    ("otyugh", 23, (72, 122)),
    ("shadow-warrior", 24, (73, 145)),
    ("green", 25, (74, 255)),
    ("troglodyte", 26, (75, 77)),
    ("xorn", 27, (76, 99)),
    ("cyclops", 28, (77, 144)),
    ("salamander", 29, (78, 25)),
    ("draconian", 30, (79, 25)),
    ("slatherer", 32, (80, 33)),
    ("storm", 34, (81, 78)),
    ("shark", 36, (82, 17)),
    ("minotaur", 38, (83, 44)),
    ("centaur", 40, (84, 99)),
    ("tytan", 42, (85, 99)),
    ("black", 44, (86, 350)),
    ("vampire", 46, (87, 257)),
    ("roc", 48, (88, 23)),
    ("shadowen", 50, (89, 166)),
    ("phoenix", 52, (90, 109)),
    ("mindflayer", 54, (91, 74)),
    ("beholder", 56, (92, 222)),
    ("githezai-healer", 58, (93, 79)),
    ("elfeater", 60, (94, 98)),
    ("orc-hero", 62, (95, 75)),
    ("towering-treant", 64, (96, 177)),
    ("beysib-fighter", 66, (97, 33)),
    ("efreet-lord", 68, (98, 45)),
    ("ethereal-knight", 70, (99, 115)),
    ("wyvern", 72, (100, 201)),
    ("drow-spellsword", 74, (101, 45)),
    ("kraken", 76, (102, 225)),
    ("demon-magi", 78, (103, 166)),
    ("tangle-tree", 80, (104, 100)),
    ("skaven-general", 82, (105, 45)),
    ("gorgimera", 84, (106, 89)),
    ("succubus", 86, (107, 66)),
    ("hydra", 88, (108, 27)),
    ("planetar-defender", 90, (132, 37)),
    ("silver-unicorn", 92, (133, 199)),
    ("sahuagin-unicorn", 94, (134, 67)),
    ("behemoth", 96, (135, 23)),
    ("solar-lawgiver", 98, (136, 208)),
    ("leviathan", 100, (137, 299)),
    ("avatar", 225, (138, 500)),
];
