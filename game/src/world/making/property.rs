//! What one new item in 25 gets on top, such as "a long sword of Frost": `add_random_obj` in
//! db.random.c.
//!
//! A god can also ask for one by name or by its position in `random_nodes`. Seven of those
//! never come by chance. The order used for a draw and the order used to load are different.

use super::super::code::ItemKind;
use super::super::flags::{AffectFlags, Immunities, ItemFlags};
use super::super::live::ItemTraits;
use super::super::template::Effect;
use super::super::text::Text;
use crate::effects::change::On;
use crate::random::Random;
use crate::skills::Skill;

use Of::{Groups, Properties};
use Order::{First, Listed};

/// What an item may get, and how that is found: a group is picked, then one in it, and so on.
struct Group {
    /// How often it comes, beside the others in the same group.
    weight: i32,
    /// Whether only a weapon can have it.
    weapons: bool,
    /// The lowest level of an item that can have it.
    level: i64,
    of: Of,
}

enum Of {
    Groups(&'static [Group]),
    Properties(Order, &'static [Property]),
}

/// Where the properties of one group stand in `random_nodes`.
enum Order {
    First(usize),
    Listed(&'static [usize]),
}

impl Order {
    const fn of(self, rows: &'static [Property]) -> Of {
        Properties(self, rows)
    }
}

struct Property {
    weight: i32,
    level: i64,
    name: &'static str,
    /// What it changes: [`Effect::on`].
    on: On,
    by: By,
}

enum By {
    Always(i64),
    /// Drawn for each item, from the first to the last.
    Between(i32, i32),
}

/// What [`Group`] and [`Property`] have in common.
trait Choice {
    fn weight(&self) -> i32;
    fn level(&self) -> i64;
    fn fits(&self, weapon: bool) -> bool;
}

impl Group {
    const fn is_for(&self, weapon: bool) -> bool {
        weapon || !self.weapons
    }
}

impl Choice for Group {
    fn weight(&self) -> i32 {
        self.weight
    }

    fn level(&self) -> i64 {
        self.level
    }

    fn fits(&self, weapon: bool) -> bool {
        self.is_for(weapon)
    }
}

impl Choice for Property {
    fn weight(&self) -> i32 {
        self.weight
    }

    fn level(&self) -> i64 {
        self.level
    }

    fn fits(&self, _: bool) -> bool {
        true
    }
}

/// Whether the item is one that can have a property, and if so, whether it is a weapon.
fn is_weapon(item: &ItemTraits) -> Option<bool> {
    use ItemKind::*;
    match item.kind.known()? {
        Weapon | FireWeapon => Some(true),
        Light | Wand | Staff | Missile | Armor | Worn => Some(false),
        _ => None,
    }
}

/// A picked one comes if a number from 0 to this one is less than its [`share`].
const MOST: i32 = 100_000;

const MOST_PICKS: u32 = 1_000_000;

/// For one of so many with this weight.
const fn share(count: usize, weight: i32) -> i32 {
    let count = count as i32;
    MOST / (count * count) * weight / 100
}

/// Picks any, and throws whether that one comes, until one does: `get_random`. In each group is
/// something for every item ([`one_comes`]). The server picks for ever, and this gives up after a number
/// of picks that chance does not reach.
fn pick<'a, T: Choice>(
    all: &'a [T],
    weapon: bool,
    level: i64,
    random: &mut impl Random,
) -> Option<&'a T> {
    for _ in 0..MOST_PICKS {
        let one = &all[random.number(0, all.len() as i32 - 1) as usize];
        if one.fits(weapon)
            && random.number(0, MOST) < share(all.len(), one.weight())
            && one.level() <= level
        {
            return Some(one);
        }
    }
    None
}

/// Whether [`pick`] can be expected to find something 500 times over, here and in every group that is in
/// this one, for an item of this level or of the lowest that gets there. That it finds nothing has a
/// chance below e to the power of -500 then.
const fn one_comes(of: &Of, weapon: bool, level: i64) -> bool {
    let (mut shares, mut at) = (0, 0);
    let count = match of {
        Properties(_, all) => {
            while at < all.len() {
                if all[at].level <= level {
                    shares += share(all.len(), all[at].weight) as i64;
                }
                at += 1;
            }
            all.len()
        }
        Groups(all) => {
            while at < all.len() {
                let group = &all[at];
                if group.is_for(weapon) {
                    if group.level <= level {
                        shares += share(all.len(), group.weight) as i64;
                    }
                    let level = if group.level > level {
                        group.level
                    } else {
                        level
                    };
                    if !one_comes(&group.of, weapon, level) {
                        return false;
                    }
                }
                at += 1;
            }
            all.len()
        }
    };
    shares * MOST_PICKS as i64 >= 500 * (MOST as i64 + 1) * count as i64
}

const _: () = assert!(one_comes(&Groups(ALL), true, 0) && one_comes(&Groups(ALL), false, 0));

/// Whether the item got a property, even if its name was too long to say so.
pub fn add_property(item: &mut ItemTraits, random: &mut impl Random) -> bool {
    let Some(weapon) = is_weapon(item) else {
        return false;
    };
    let mut groups = ALL;
    let property = loop {
        match pick(groups, weapon, item.level, random).map(|group| &group.of) {
            Some(Groups(inner)) => groups = inner,
            Some(Properties(_, all)) => break pick(all, weapon, item.level, random),
            None => break None,
        }
    };
    let Some(property) = property else {
        return false;
    };
    give(property, item, random)
}

/// The choice has already been made, even when there is no place for its effect.
fn give(property: &Property, item: &mut ItemTraits, random: &mut impl Random) -> bool {
    let Some(slot) = item
        .effects
        .iter_mut()
        .find(|effect| effect.is_on(On::Nothing))
    else {
        return false;
    };
    let by = match property.by {
        By::Always(by) => by,
        By::Between(from, to) => random.number(from, to).into(),
    };
    *slot = Effect::new(property.on, by);
    item.flags = item.flags.with(ItemFlags::NO_LOCATE);
    // One with a long name does not say what it has.
    if item.short_description.as_bytes().len() + property.name.len() < 44 {
        let with = |text: &Text, between: &str| {
            let parts = [
                text.as_bytes(),
                between.as_bytes(),
                property.name.as_bytes(),
            ];
            Text::from(&parts.concat()[..])
        };
        item.short_description = with(&item.short_description, " of ");
        item.name = with(&item.name, " ");
    }
    true
}

// ---- Those a god can load ----

/// The internal numbers written to the log, in table order. The position in
/// this list is the number a god can type.
const NUMBERS: [u16; 236] = [
    100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 201, 202, 203, 301,
    302, 303, 304, 305, 306, 307, 308, 309, 310, 311, 312, 313, 314, 315, 401, 402, 403, 404, 405,
    406, 407, 408, 409, 410, 411, 412, 413, 414, 415, 450, 452, 460, 451, 457, 456, 500, 501, 502,
    503, 510, 511, 512, 513, 520, 521, 522, 523, 530, 531, 532, 533, 540, 541, 542, 543, 550, 551,
    552, 553, 560, 561, 562, 563, 564, 565, 566, 567, 570, 571, 572, 573, 580, 581, 582, 583, 590,
    591, 592, 593, 594, 595, 600, 601, 602, 603, 604, 605, 606, 610, 611, 612, 613, 614, 615, 620,
    621, 622, 623, 624, 625, 630, 631, 632, 633, 634, 635, 700, 701, 702, 710, 711, 720, 721, 730,
    731, 740, 741, 750, 751, 760, 761, 762, 763, 770, 771, 772, 773, 774, 775, 776, 780, 781, 800,
    801, 802, 803, 804, 805, 806, 807, 808, 816, 817, 812, 818, 813, 900, 901, 902, 903, 904, 905,
    906, 907, 908, 950, 951, 952, 953, 954, 956, 957, 958, 959, 1000, 1001, 1010, 1011, 1012, 1020,
    1021, 1022, 1023, 1030, 1031, 1032, 1033, 1034, 1040, 1041, 1042, 1043, 1044, 1050, 1051, 1052,
    1053, 1054, 1060, 1061, 1062, 1063, 1064, 1065, 1066, 1067, 1068, 1070, 1071, 1080, 1081, 1082,
    1083, 1084, 1085, 1086, 1087, 1500, 1501, 1502, 1503, 1504, 1505, 1506, 1507, 1508, 1509,
];

/// These belong to no group in the draw.
const MANUAL: &[Group] = &[
    any(
        0,
        First(52).of(&[
            is_immune(0, Immunities::SLASH),
            is_immune(0, Immunities::PIERCE),
        ]),
    ),
    any(
        0,
        First(160).of(&[
            flags(0, "Timus", AffectFlags::BERSERK.0),
            changes(0, "Tanga", On::HitAndDamage, -10, -5),
            changes(0, "Novak", On::Charisma, -5, -1),
            flags(0, "Slim", AffectFlags::BLIND.0),
            casts(0, "Solaar", 120), // sunray
        ]),
    ),
];

type Index = [Option<&'static Property>; NUMBERS.len()];

const fn index(all: &'static [Group], rows: &mut Index) -> bool {
    let mut group = 0;
    while group < all.len() {
        match &all[group].of {
            Groups(inside) => {
                if !index(inside, rows) {
                    return false;
                }
            }
            Properties(order, choices) => {
                let mut i = 0;
                while i < choices.len() {
                    let at = match order {
                        First(at) => *at + i,
                        Listed(positions) => positions[i],
                    };
                    if rows[at].is_some() {
                        return false;
                    }
                    rows[at] = Some(&choices[i]);
                    i += 1;
                }
            }
        }
        group += 1;
    }
    true
}

/// Every position has exactly one property, including the seven that only
/// come on request. The compiler checks both the gaps and the overlaps.
const BY_NUMBER: [&Property; NUMBERS.len()] = {
    let mut rows = [None; NUMBERS.len()];
    assert!(index(ALL, &mut rows) && index(MANUAL, &mut rows));
    let mut all = [rows[0].expect("the first property"); NUMBERS.len()];
    let mut i = 0;
    while i < rows.len() {
        all[i] = rows[i].expect("a property in each place");
        i += 1;
    }
    all
};

/// A checked row in `random_nodes`. No caller can pass a raw subscript on
/// to the code that changes an item.
#[derive(Clone, Copy)]
pub struct Chosen(usize);

impl Chosen {
    pub fn numbered(number: i64) -> Option<Self> {
        let at = usize::try_from(number).ok()?;
        (at < BY_NUMBER.len()).then_some(Self(at))
    }

    /// The first match wins. `Fire` is both a shield and a spell.
    pub fn named(name: &[u8]) -> Option<Self> {
        Self::first(|row| row.name.as_bytes().eq_ignore_ascii_case(name))
    }

    fn first(is: impl Fn(&Property) -> bool) -> Option<Self> {
        let at = BY_NUMBER.iter().copied().position(is)?;
        Some(Self(at))
    }

    /// What `slog` records about a property for which there was room.
    pub fn entry(self) -> String {
        let name = BY_NUMBER[self.0].name;
        format!("Rand. Obj: ({}) ({}).", NUMBERS[self.0], name)
    }

    /// Whether there was room for it.
    pub fn apply_property(self, item: &mut ItemTraits, random: &mut impl Random) -> bool {
        give(BY_NUMBER[self.0], item, random)
    }
}

#[cfg(kani)]
mod proofs {
    use super::{Chosen, NUMBERS};

    #[kani::proof]
    fn only_a_position_in_the_table_can_be_chosen() {
        let n: i64 = kani::any();
        kani::cover!(n < 0);
        kani::cover!(n == 0);
        kani::cover!(n == NUMBERS.len() as i64 - 1);
        kani::cover!(n == NUMBERS.len() as i64);
        match Chosen::numbered(n) {
            Some(Chosen(at)) => {
                assert!(at < NUMBERS.len());
                assert_eq!(at as i64, n);
            }
            None => assert!(n < 0 || n >= NUMBERS.len() as i64),
        }
    }
}

// ---- What there is ----

const fn any(weight: i32, of: Of) -> Group {
    from_level(0, weight, of)
}

const fn from_level(level: i64, weight: i32, of: Of) -> Group {
    Group {
        weight,
        weapons: false,
        level,
        of,
    }
}

const fn weapons(weight: i32, of: Of) -> Group {
    Group {
        weight,
        weapons: true,
        level: 0,
        of,
    }
}

const fn same(weight: i32, name: &'static str, on: On, by: i64) -> Property {
    Property {
        weight,
        level: 0,
        name,
        on,
        by: By::Always(by),
    }
}

const fn changes(weight: i32, name: &'static str, on: On, from: i32, to: i32) -> Property {
    Property {
        weight,
        level: 0,
        name,
        on,
        by: By::Between(from, to),
    }
}

/// By [`AffectFlags`].
const fn flags(weight: i32, name: &'static str, flags: u64) -> Property {
    same(weight, name, On::Affected, flags as i64)
}

const fn more_flags(weight: i32, name: &'static str, flags: i64) -> Property {
    same(weight, name, On::More, flags)
}

/// By the number of a spell or a skill.
const fn casts(weight: i32, name: &'static str, spell: i64) -> Property {
    same(weight, name, On::Weapon, spell)
}

const fn chaos(weight: i32, on: On, kind: Immunities) -> Property {
    same(weight, "Chaos", on, kind.0 as i64)
}

const fn suffers(weight: i32, kind: Immunities) -> Property {
    chaos(weight, On::Susceptible, kind)
}

const fn is_immune(weight: i32, kind: Immunities) -> Property {
    chaos(weight, On::Immune, kind)
}

const fn resists(weight: i32, level: i64, kind: Immunities) -> Property {
    Property {
        level,
        ..chaos(weight, On::Resistant, kind)
    }
}

const fn resists_all(weight: i32, name: &'static str, kinds: i64) -> Property {
    same(weight, name, On::Resistant, kinds)
}

/// The groups and what is in them, in the order of `setup_random_tree`.
const ALL: &[Group] = &[
    // Spells.
    any(
        75,
        First(0).of(&[
            flags(100, "Trolls", AffectFlags::REGENERATE.0),
            flags(100, "Prophets", AffectFlags::SANCTUARY.0),
            flags(75, "the Wretched", AffectFlags::CURSE.0),
            flags(100, "Disease", AffectFlags::POISON.0),
            flags(50, "Anger", AffectFlags::BERSERK.0),
            flags(50, "Evasion", AffectFlags::DODGE.0),
            flags(100, "the Lake", AffectFlags::WATERBREATH.0),
            flags(100, "Narcolepsy", AffectFlags::SLEEP.0),
            flags(200, "Levitation", AffectFlags::FLYING.0),
            flags(50, "Shadows", AffectFlags::HIDE.0),
            flags(25, "Mystery", AffectFlags::SNEAK.0),
            flags(150, "Invisibility", AffectFlags::INVISIBLE.0),
            flags(75, "Blur", AffectFlags::ILLUSION.0),
            flags(125, "Harmony", AffectFlags::MEDITATE.0),
            flags(50, "the Gods", AffectFlags::LIFE_PROT.0),
        ]),
    ),
    // More of them, in the second word.
    any(
        25,
        First(15).of(&[
            more_flags(75, "Tephanis", 0x1), // haste
            more_flags(100, "MahnTor", 0x2), // slow
            more_flags(100, "Gloom", 0x4),   // despair
        ]),
    ),
    // Chaos.
    any(
        80,
        Groups(&[
            any(
                100,
                First(18).of(&[
                    suffers(25, Immunities::FIRE),
                    suffers(50, Immunities::COLD),
                    suffers(100, Immunities::ELEC),
                    suffers(100, Immunities::ENERGY),
                    suffers(200, Immunities::BLUNT),
                    suffers(125, Immunities::PIERCE),
                    suffers(75, Immunities::SLASH),
                    suffers(100, Immunities::ACID),
                    suffers(100, Immunities::POISON),
                    suffers(75, Immunities::DRAIN),
                    suffers(100, Immunities::SLEEP),
                    suffers(125, Immunities::CHARM),
                    suffers(100, Immunities::NONMAG),
                    suffers(50, Immunities::HOLD),
                    suffers(100, Immunities::BARD),
                ]),
            ),
            any(
                50,
                First(33).of(&[
                    resists(75, 30, Immunities::FIRE),
                    resists(50, 10, Immunities::COLD),
                    resists(100, 20, Immunities::ELEC),
                    resists(200, 20, Immunities::ENERGY),
                    resists(10, 40, Immunities::BLUNT),
                    resists(10, 10, Immunities::PIERCE),
                    resists(10, 10, Immunities::SLASH),
                    resists(100, 20, Immunities::ACID),
                    resists(100, 10, Immunities::POISON),
                    resists(50, 30, Immunities::DRAIN),
                    resists(100, 0, Immunities::SLEEP),
                    resists(125, 0, Immunities::CHARM),
                    resists(100, 40, Immunities::NONMAG),
                    resists(50, 20, Immunities::HOLD),
                    resists(100, 10, Immunities::BARD),
                ]),
            ),
            from_level(
                40,
                10,
                First(48).of(&[
                    is_immune(100, Immunities::FIRE),
                    is_immune(150, Immunities::ELEC),
                    is_immune(20, Immunities::DRAIN),
                    is_immune(75, Immunities::COLD),
                ]),
            ),
            // The best there is.
            from_level(
                30,
                5,
                First(226).of(&[
                    resists_all(10, "Rainbows", 0x38f),
                    flags(20, "Allsight", 0x4600_8038),
                    flags(40, "Hiding", 0x18_2002),
                    flags(60, "the Protector", 0x4_0080),
                    changes(40, "Eternal Health", On::MostHitPoints, 150, 200),
                    changes(40, "Eternal Magic", On::MostMana, 150, 200),
                    changes(40, "Eternal Life", On::Age, 100, 150),
                    changes(60, "Flawlessness", On::HitBonus, 10, 20),
                    changes(30, "Slaughter", On::HitAndDamage, 7, 10),
                    changes(20, "Rage", On::DiceAndSides, 3, 5),
                ]),
            ),
        ]),
    ),
    // Numbers of who wears it.
    any(
        300,
        Groups(&[
            any(
                100,
                First(54).of(&[
                    changes(150, "Weakness", On::Strength, -5, -1),
                    changes(100, "Might", On::Strength, 1, 2),
                    changes(50, "Strength", On::Strength, 2, 3),
                    changes(25, "Power", On::Strength, 3, 4),
                ]),
            ),
            any(
                100,
                First(58).of(&[
                    changes(150, "Fools", On::Intelligence, -5, -1),
                    changes(100, "Learning", On::Intelligence, 1, 2),
                    changes(50, "Intelligence", On::Intelligence, 2, 3),
                    changes(25, "Knowledge", On::Intelligence, 3, 4),
                ]),
            ),
            any(
                100,
                First(62).of(&[
                    changes(150, "Ignorance", On::Wisdom, -5, -1),
                    changes(100, "Discretion", On::Wisdom, 1, 2),
                    changes(50, "Wisdom", On::Wisdom, 2, 3),
                    changes(25, "Judgement", On::Wisdom, 3, 4),
                ]),
            ),
            any(
                100,
                First(66).of(&[
                    changes(150, "Fumbling", On::Dexterity, -5, -1),
                    changes(100, "Skill", On::Dexterity, 1, 2),
                    changes(50, "Dexterity", On::Dexterity, 2, 3),
                    changes(25, "Agility", On::Dexterity, 3, 4),
                ]),
            ),
            any(
                100,
                First(70).of(&[
                    changes(150, "Illness", On::Constitution, -5, -1),
                    changes(100, "Stamina", On::Constitution, 1, 2),
                    changes(50, "Constitution", On::Constitution, 2, 3),
                    changes(25, "Endurance", On::Constitution, 3, 4),
                ]),
            ),
            any(
                100,
                First(74).of(&[
                    changes(150, "Monstrosity", On::Charisma, -5, -1),
                    changes(100, "Attraction", On::Charisma, 1, 2),
                    changes(50, "Charisma", On::Charisma, 2, 3),
                    changes(25, "Beauty", On::Charisma, 3, 4),
                ]),
            ),
            any(
                100,
                First(78).of(&[
                    changes(25, "Eternity", On::Age, -40, -20),
                    changes(50, "Longevity", On::Age, -30, -10),
                    changes(100, "Youth", On::Age, -20, -1),
                    changes(150, "Days", On::Age, 1, 20),
                    changes(100, "Years", On::Age, 10, 30),
                    changes(50, "Centuries", On::Age, 20, 40),
                    changes(25, "Millenia", On::Age, 30, 50),
                    changes(10, "Eons", On::Age, 40, 75),
                ]),
            ),
            any(
                100,
                First(86).of(&[
                    changes(125, "Pity", On::DamageBonus, -5, -1),
                    changes(100, "Harm", On::DamageBonus, 1, 2),
                    changes(50, "Damage", On::DamageBonus, 2, 3),
                    changes(25, "Pain", On::DamageBonus, 3, 4),
                ]),
            ),
            any(
                100,
                First(90).of(&[
                    changes(125, "Mercy", On::HitBonus, -5, -1),
                    changes(100, "Aim", On::HitBonus, 1, 2),
                    changes(50, "Precision", On::HitBonus, 2, 3),
                    changes(25, "Accuracy", On::HitBonus, 3, 4),
                ]),
            ),
            any(
                100,
                First(94).of(&[
                    changes(150, "Guilt", On::HitAndDamage, -5, -1),
                    changes(125, "Death", On::HitAndDamage, 1, 2),
                    changes(100, "Blood", On::HitAndDamage, 2, 3),
                    changes(75, "Trauma", On::HitAndDamage, 3, 4),
                    changes(50, "Gore", On::HitAndDamage, 4, 5),
                    changes(25, "Carnage", On::HitAndDamage, 5, 6),
                ]),
            ),
            any(
                100,
                First(100).of(&[
                    changes(125, "Vulnerability", On::Armor, 1, 40),
                    changes(100, "Fortification", On::Armor, -20, -1),
                    changes(75, "Protection", On::Armor, -30, -10),
                    changes(50, "Defence", On::Armor, -40, -20),
                    changes(150, "Frailty", On::Armor, -20, -1),
                    changes(100, "Tolerance", On::Armor, 1, 20),
                    changes(50, "Resistance", On::Armor, 10, 30),
                ]),
            ),
            any(
                100,
                First(107).of(&[
                    changes(150, "Slaves", On::MostHitPoints, -50, -20),
                    changes(125, "Vassals", On::MostHitPoints, -30, -1),
                    changes(100, "Fighters", On::MostHitPoints, 1, 25),
                    changes(75, "Warriors", On::MostHitPoints, 20, 50),
                    changes(50, "Heroes", On::MostHitPoints, 45, 75),
                    changes(25, "Kings", On::MostHitPoints, 70, 100),
                ]),
            ),
            any(
                100,
                First(113).of(&[
                    changes(150, "Idiots", On::MostMana, -50, -20),
                    changes(125, "Cretins", On::MostMana, -30, -1),
                    changes(100, "Sages", On::MostMana, 1, 25),
                    changes(75, "Mages", On::MostMana, 20, 50),
                    changes(50, "Sorcerers", On::MostMana, 45, 75),
                    changes(25, "Wizards", On::MostMana, 70, 100),
                ]),
            ),
            any(
                100,
                First(119).of(&[
                    changes(150, "Sloths", On::MostMovement, -50, -20),
                    changes(125, "Loiterers", On::MostMovement, -30, -1),
                    changes(100, "Pilgrims", On::MostMovement, 1, 25),
                    changes(75, "Nomads", On::MostMovement, 20, 50),
                    changes(50, "Travelers", On::MostMovement, 45, 75),
                    changes(25, "Explorers", On::MostMovement, 70, 100),
                ]),
            ),
        ]),
    ),
    // What only some classes can do.
    any(
        200,
        Groups(&[
            any(
                20,
                First(125).of(&[
                    changes(150, "Bashing", Skill::Bash.effect(), 1, 20),
                    changes(100, "Ram", Skill::Bash.effect(), 10, 30),
                    changes(50, "Rhino", Skill::Bash.effect(), 20, 40),
                ]),
            ),
            any(
                100,
                First(128).of(&[
                    changes(100, "Deceit", Skill::Hide.effect(), 1, 20),
                    changes(50, "Shades", Skill::Hide.effect(), 10, 30),
                    changes(100, "Bandits", Skill::PickLock.effect(), 1, 20),
                    changes(50, "Robbers", Skill::PickLock.effect(), 10, 30),
                    changes(100, "Filchers", Skill::Steal.effect(), 1, 20),
                    changes(50, "Outlaws", Skill::Steal.effect(), 10, 30),
                    changes(100, "Brigands", Skill::Sneak.effect(), 1, 20),
                    changes(50, "Stealth", Skill::Sneak.effect(), 10, 30),
                    changes(100, "Piercing", Skill::Backstab.effect(), 1, 20),
                    changes(50, "Thieves", Skill::Backstab.effect(), 10, 30),
                ]),
            ),
            any(
                25,
                First(138).of(&[
                    changes(125, "Lost", Skill::Track.effect(), -30, -1),
                    changes(100, "Scouts", Skill::Track.effect(), 1, 20),
                    changes(75, "Pursuit", Skill::Track.effect(), 10, 30),
                    changes(50, "Predators", Skill::Track.effect(), 20, 40),
                ]),
            ),
            any(
                20,
                Listed(&[142, 143, 144, 147, 148, 145, 146]).of(&[
                    changes(150, "GlassGrip", On::DiceAndSides, -3, -1),
                    changes(130, "Gout", On::Dice, -3, -1),
                    changes(110, "Arthritis", On::Sides, -3, -1),
                    changes(90, "Grip", On::Dice, 1, 2),
                    changes(70, "Vise", On::Sides, 1, 3),
                    changes(50, "IronFist", On::DiceAndSides, 1, 2),
                    changes(30, "BrassClaw", On::DiceAndSides, 2, 3),
                ]),
            ),
            any(
                10,
                First(149).of(&[
                    changes(100, "Riding", Skill::Ride.effect(), 1, 20),
                    changes(50, "Jousting", Skill::Ride.effect(), 10, 30),
                ]),
            ),
        ]),
    ),
    // Two spells at once.
    any(
        75,
        First(151).of(&[
            flags(100, "Avatar", 0x90),
            flags(100, "Balrog", 0x5000_0000),
            flags(100, "ElfEater", 0x1_0002),
            flags(100, "Lich", 0x14_0000),
            flags(100, "Phoenix", 0x800_0040),
            flags(100, "Roc", 0x804),
            flags(100, "DreamMaster", 0xa000),
            flags(100, "Efreeti", 0xa000_0000),
            flags(100, "DemonSpawn", 0x200_0200),
        ]),
    ),
    // Shields.
    from_level(
        25,
        10,
        First(165).of(&[
            flags(100, "Fire", AffectFlags::FIRESHIELD.0),
            more_flags(100, "Lightning", 0x80),     // elecshield
            more_flags(25, "Poison", 0x100),        // poisonshield
            more_flags(100, "Energy", 0x200),       // energyshield
            more_flags(20, "Hate", 0x400),          // vampshield
            more_flags(30, "Magic", 0x800),         // manashield
            more_flags(100, "Acid", 0x1000),        // acidshield
            more_flags(100, "Ice", 0x2000),         // coldshield
            more_flags(100, "Radiation", 0x2_0000), // moveshield
        ]),
    ),
    // Sight.
    any(
        100,
        First(174).of(&[
            flags(150, "Blindness", AffectFlags::BLIND.0),
            flags(100, "Insight", AffectFlags::SENSE_AURA.0),
            flags(100, "Sight", AffectFlags::INFRAVISION.0),
            flags(50, "Vision", AffectFlags::TRUE_SIGHT.0),
            flags(100, "Perception", AffectFlags::SENSE_LIFE.0),
            flags(100, "Clairvoyance", AffectFlags::DETECT_INVISIBLE.0),
            flags(40, "Divination", AffectFlags::SCRYING.0),
            flags(100, "BlackLight", AffectFlags::CONTINUAL_DARK.0),
            flags(100, "Brilliance", AffectFlags::CONTINUAL_LIGHT.0),
        ]),
    ),
    // What a weapon casts.
    weapons(
        100,
        Groups(&[
            weapons(
                20,
                Listed(&[184, 183]).of(&[
                    casts(100, "FireStar", 67), // acid blast
                    casts(50, "Cthulhu", 32),   // acid rain
                ]),
            ),
            weapons(
                30,
                First(185).of(&[
                    casts(150, "Cold", 8),      // chill touch
                    casts(100, "Frost", 20),    // frost cloud
                    casts(50, "Blizzards", 72), // ice storm
                ]),
            ),
            weapons(
                40,
                Listed(&[188, 189, 191, 190]).of(&[
                    casts(100, "Ghouls", 59),  // weakness
                    casts(150, "Ghosts", 25),  // energy drain
                    casts(66, "Ghasts", 157),  // drain mana
                    casts(33, "Vampires", 74), // vampyric touch
                ]),
            ),
            weapons(
                50,
                First(192).of(&[
                    casts(150, "Shock", 37),   // shocking grasp
                    casts(120, "Thunder", 41), // electrocute
                    casts(90, "Static", 58),   // electric fire
                    casts(60, "Storms", 10),   // chain electrocution
                    casts(30, "Zeus", 6),      // call lightning
                ]),
            ),
            weapons(
                50,
                First(197).of(&[
                    casts(150, "Suffering", 22), // harmful touch
                    casts(120, "Anguish", 70),   // wither
                    casts(90, "Agony", 27),      // rupture
                    casts(60, "Torment", 30),    // implode
                    casts(30, "Torture", 109),   // disintegrate
                ]),
            ),
            weapons(
                50,
                First(202).of(&[
                    casts(150, "Heat", 5),       // burning hands
                    casts(120, "Fire", 18),      // fire wind
                    casts(90, "Immolation", 57), // flamestrike
                    casts(60, "Inferno", 26),    // fireball
                    casts(30, "Volcanoes", 110), // lava storm
                ]),
            ),
            weapons(
                90,
                First(207).of(&[
                    casts(150, "Arachnos", 106), // web
                    casts(135, "Paramor", 96),   // faerie fire
                    casts(120, "Exposure", 97),  // faerie fog
                    casts(105, "Thalids", 126),  // thorn
                    casts(90, "Dryads", 128),    // vine
                    casts(75, "Hurricanes", 71), // wind storm
                    casts(60, "Xorn", 23),       // earthquake
                    casts(45, "Geysers", 55),    // geyser
                    casts(30, "Locusts", 127),   // creeping doom
                ]),
            ),
            weapons(
                20,
                First(216).of(&[
                    casts(100, "Serpents", 33), // poison
                    casts(50, "Asps", 34),      // poison gas
                ]),
            ),
            weapons(
                80,
                First(218).of(&[
                    casts(100, "Exile", 2),     // teleport
                    casts(60, "the Bat", 4),    // blindness
                    casts(150, "Empathy", 28),  // heal
                    casts(100, "Slumber", 38),  // sleep
                    casts(30, "Purity", 60),    // dispel magic
                    casts(50, "Basilisks", 64), // paralysis
                    casts(80, "Phobias", 66),   // fear
                    casts(100, "the Holy", 87), // turn
                ]),
            ),
        ]),
    ),
];
