//! What a player has by race: `race_affects` in db.player.c.

use crate::world::flags::{AffectFlags, MoreAffectFlags};

use super::change::Flags;

/// The flags of a race, by its number in race.h. A monster has those of its record instead,
/// whatever its race is.
pub fn flags(race: i16) -> Flags {
    let flags = match race {
        // Elf, half elf, forest elf.
        1 | 49 | 50 => AffectFlags::SENSE_AURA,
        // Dwarf, gnome, goblin, drow.
        2 | 4 | 23 | 29 => AffectFlags::INFRAVISION,
        // Avian, skexie, cloud giant, pixie.
        10 | 36 | 56 | 58 => AffectFlags::FLYING,
        // Canis, minotaur.
        7 | 32 => AffectFlags::SENSE_LIFE,
        // Felis.
        6 => AffectFlags::DETECT_INVISIBLE,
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
