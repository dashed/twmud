//! The abilities of somebody as they count: `GET_STR` and its sisters in utils.h.
//!
//! What changes an ability changes the number, however far it goes. What counts is cut: at least 1,
//! and at most what the race can have. So a potion of strength gives nothing to somebody who is as
//! strong as their race can be, and yet takes nothing away when it ends.

use crate::effects::numbers::{Numbers, Strength};

/// The most that any ability counts.
const MOST: u8 = 25;

/// What the abilities of somebody are cut to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Limit {
    /// By the number of the race in race.h. One that no player can choose counts as human.
    Mortal {
        race: i16,
    },
    GodOrMonster,
}

/// Abilities that are cut already. Only [`CutAbilities::of`] makes them, so whoever asks for these
/// cannot be given the numbers before the cut:
///
/// ```compile_fail,E0308
/// use rules::{abilities::CutAbilities, effects::numbers::Numbers};
/// fn armor(who: &CutAbilities) -> u8 {
///     who.dexterity()
/// }
/// armor(&Numbers::default());
/// ```
/// ```compile_fail,E0451
/// use rules::abilities::{CutAbilities, Limit};
/// let weak = CutAbilities::of(&Default::default(), Limit::GodOrMonster);
/// let strong = CutAbilities { strength: 30, ..weak };
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutAbilities {
    strength: u8,
    strength_percent: u8,
    dexterity: u8,
    constitution: u8,
    intelligence: u8,
    wisdom: u8,
    charisma: u8,
}

impl CutAbilities {
    /// The `numbers` with all that changes them.
    #[must_use]
    pub fn of(numbers: &Numbers, limit: Limit) -> CutAbilities {
        let [
            strength,
            dexterity,
            constitution,
            intelligence,
            wisdom,
            charisma,
        ] = match limit {
            Limit::Mortal { race } => most(race),
            Limit::GodOrMonster => [MOST; 6],
        };
        CutAbilities {
            strength: cut(numbers.strength.points, strength),
            strength_percent: cut_percent(numbers.strength.percent),
            dexterity: cut(numbers.dexterity, dexterity),
            constitution: cut(numbers.constitution, constitution),
            intelligence: cut(numbers.intelligence, intelligence),
            wisdom: cut(numbers.wisdom, wisdom),
            charisma: cut(numbers.charisma, charisma),
        }
    }

    /// From 1 to 25, as all of them.
    pub fn strength(&self) -> u8 {
        self.strength
    }

    /// From 0 to 100: how far those with a strength of 18 are above it. `GET_ADD`.
    pub fn strength_percent(&self) -> u8 {
        self.strength_percent
    }

    pub fn dexterity(&self) -> u8 {
        self.dexterity
    }

    pub fn constitution(&self) -> u8 {
        self.constitution
    }

    pub fn intelligence(&self) -> u8 {
        self.intelligence
    }

    pub fn wisdom(&self) -> u8 {
        self.wisdom
    }

    pub fn charisma(&self) -> u8 {
        self.charisma
    }

    /// The row of what strength is good for, from 1 to 30: 26 to 30 are for a strength of 18 and
    /// something. `STRENGTH_APPLY_INDEX`.
    pub fn strength_step(&self) -> u8 {
        step(self.strength, self.strength_percent)
    }
}

/// The heaviest weapon that a monster with this strength can wield: `wield_w` of `str_app` in
/// constants.c.
pub fn heaviest_weapon(strength: Strength) -> i32 {
    let step = step(cut(strength.points, MOST), cut_percent(strength.percent));
    // The five that are for 18 and something come behind 25, and go on from 18.
    let weight = if step > MOST { step - 7 } else { step };
    weight as i32
}

fn step(strength: u8, percent: u8) -> u8 {
    match (strength, percent) {
        (18, 1..=50) => 26,
        (18, 51..=75) => 27,
        (18, 76..=90) => 28,
        (18, 91..=99) => 29,
        (18, 100..) => 30,
        (strength, _) => strength,
    }
}

fn cut_percent(percent: i16) -> u8 {
    match percent {
        ..=0 => 0,
        percent @ 1..=99 => percent as u8,
        _ => 100,
    }
}

fn cut(ability: i8, most: u8) -> u8 {
    if ability < 1 {
        1
    } else if ability as u8 > most {
        most
    } else {
        ability as u8
    }
}

/// The most that a race can have of strength, dexterity, constitution, intelligence, wisdom and
/// charisma: `plyr_race_stats` with `plyr_race_mods`, in char_create.c.
fn most(race: i16) -> [u8; 6] {
    match race {
        // Elf, forest elf, drow.
        1 => [18, 19, 17, 18, 18, 18],
        50 => [18, 19, 15, 18, 18, 19],
        29 => [18, 20, 16, 19, 18, 17],
        // Dwarf, hobbit, gnome.
        2 => [18, 17, 20, 18, 18, 16],
        3 => [17, 19, 18, 18, 17, 18],
        4 => [18, 18, 18, 19, 17, 18],
        // Doppleganger.
        5 => [17, 18, 17, 19, 19, 18],
        // Half orc, orc.
        51 => [19, 18, 17, 16, 18, 16],
        22 => [20, 18, 17, 17, 17, 15],
        // Pixie.
        58 => [14, 21, 16, 19, 18, 17],
        // Avian, canis, felis, reptile.
        10 => [15, 20, 17, 19, 19, 17],
        7 => [19, 19, 18, 16, 16, 18],
        6 => [16, 17, 18, 19, 19, 17],
        8 => [19, 20, 17, 16, 16, 16],
        // Goblin, minotaur, cyclops, skexie.
        23 => [14, 20, 16, 20, 20, 14],
        32 => [20, 18, 19, 15, 15, 15],
        33 => [20, 15, 20, 15, 15, 15],
        36 => [14, 20, 17, 19, 19, 17],
        // Hill giant, and those of stone, frost, fire, clouds and storm.
        52 => [21, 16, 18, 16, 16, 16],
        53..=57 => [21, 14, 19, 15, 15, 18],
        // Human, half elf, and those that no player can choose.
        _ => [18; 6],
    }
}

#[cfg(kani)]
mod proofs {
    use super::{CutAbilities, Limit};
    use crate::effects::numbers::{Numbers, Strength};

    /// Whatever the numbers are, a table with a row for each ability from 0 to 25, or for each step of
    /// strength from 0 to 30, has the row that is asked for.
    #[kani::proof]
    fn each_has_its_row() {
        let numbers = Numbers {
            strength: Strength {
                points: kani::any(),
                percent: kani::any(),
            },
            dexterity: kani::any(),
            constitution: kani::any(),
            intelligence: kani::any(),
            wisdom: kani::any(),
            charisma: kani::any(),
            ..Numbers::default()
        };
        let who = CutAbilities::of(&numbers, kani::any::<Limit>());
        let row = |ability: u8| 1 <= ability && ability <= 25;
        assert!(row(who.strength()) && row(who.dexterity()) && row(who.constitution()));
        assert!(row(who.intelligence()) && row(who.wisdom()) && row(who.charisma()));
        assert!(who.strength_percent() <= 100);
        assert!(1 <= who.strength_step() && who.strength_step() <= 30);
        kani::cover!(who.strength_step() == 30);
        kani::cover!(who.dexterity() == 1);
        kani::cover!(who.wisdom() == 25);
    }
}
