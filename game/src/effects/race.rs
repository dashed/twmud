//! What a player has by race: `race_affects` in db.player.c, and what the races are called.

use crate::world::code::UNDEFINED;
use crate::world::flags::{AffectFlags, MoreAffectFlags};

use super::change::Flags;

/// `RaceName` in constants.c.
const NAMES: [&str; 60] = [
    "Human",
    "Elf",
    "Dwarf",
    "Hobbit",
    "Gnome",
    "Doppleganger",
    "Felis",
    "Canis",
    "Reptile",
    "Insect",
    "Avian",
    "Marine",
    "Amphibian",
    "Carnivore",
    "Herbivore",
    "Omnivore",
    "Flora",
    "Elemental",
    "Planar",
    "Ogre",
    "Giant",
    "Troll",
    "Orc",
    "Goblin",
    "Dragon",
    "Undead",
    "Underworld",
    "Heaven",
    "Demi",
    "Drow",
    "Golem",
    "Enfan",
    "Minotaur",
    "Cyclops",
    "Mindflayer",
    "Gargoyle",
    "Skexie",
    "Troglodyte",
    "Gnoll",
    "Bugbear",
    "Quickling",
    "Patryn",
    "Sartan",
    "Tytan",
    "Halfbreed",
    "Kobold",
    "Rodent",
    "Githyanki",
    "Treant",
    "Half Elf",
    "Forest Elf",
    "Half Orc",
    "Hill Giant",
    "Stone Giant",
    "Frost Giant",
    "Fire Giant",
    "Cloud Giant",
    "Storm Giant",
    "Pixie",
    "Sherrinpip",
];

/// Some of the numbers in race.h, for those of whom the game asks by race.
pub const ELF: i16 = 1;
pub const DWARF: i16 = 2;
pub const GNOME: i16 = 4;
pub const FELIS: i16 = 6;
pub const CANIS: i16 = 7;
pub const ELEMENTAL: i16 = 17;
pub const DRAGON: i16 = 24;
pub const UNDEAD: i16 = 25;
pub const UNDERWORLD: i16 = 26;
pub const HEAVEN: i16 = 27;
pub const GOLEM: i16 = 30;
pub const TROGLODYTE: i16 = 37;
pub const SHERRINPIP: i16 = 59;

/// The last one that has a name.
pub const LAST: i16 = NAMES.len() as i16 - 1;

/// IsAnimal in utility.c counts reptiles, marine creatures and herbivores.
pub fn is_animal(race: i16) -> bool {
    matches!(race, 8 | 11 | 14)
}

/// What a race is called, by its number in race.h.
pub fn name(race: i16) -> &'static str {
    let name = usize::try_from(race).ok().and_then(|race| NAMES.get(race));
    name.copied().unwrap_or(UNDEFINED)
}

/// The flags of a race, by its number in race.h. A monster has those of its record instead,
/// whatever its race is.
pub fn flags(race: i16) -> Flags {
    let flags = match race {
        // Elf, half elf, forest elf.
        ELF | 49 | 50 => AffectFlags::SENSE_AURA,
        // Dwarf, gnome, goblin, drow.
        2 | 4 | 23 | 29 => AffectFlags::INFRAVISION,
        // Avian, skexie, cloud giant, pixie.
        10 | 36 | 56 | 58 => AffectFlags::FLYING,
        // Canis, minotaur.
        CANIS | 32 => AffectFlags::SENSE_LIFE,
        // Felis.
        FELIS => AffectFlags::DETECT_INVISIBLE,
        // Reptile.
        8 => AffectFlags::REGENERATE,
        // Cyclops.
        33 => AffectFlags::TRUE_SIGHT,
        // Fire giant.
        55 => AffectFlags::FIRESHIELD,
        // Frost giant, storm giant.
        54 => return Flags::more(MoreAffectFlags::COLDSHIELD),
        57 => return Flags::more(MoreAffectFlags::ENERGYSHIELD),
        _ => AffectFlags::default(),
    };
    Flags::affected(flags)
}
