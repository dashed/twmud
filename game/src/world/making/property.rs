//! What one new item in 25 gets on top, such as "a long sword of Frost": `add_random_obj` in
//! db.random.c.
//!
//! The server also knows seven that no item ever gets like this, and that a god can ask for by
//! name. They are not here.

use super::super::code::ItemKind;
use super::super::flags::{AffectFlags, Immunities, ItemFlags};
use super::super::live::ItemTraits;
use super::super::template::Effect;
use super::super::text::Text;
use crate::random::Random;

use Of::{Groups, Properties};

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
    Properties(&'static [Property]),
}

struct Property {
    weight: i32,
    level: i64,
    name: &'static str,
    /// What it changes: [`Effect::on`].
    on: i16,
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
        Properties(all) => {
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

/// Gives the item a property, if it is of a kind that can have one.
pub fn add_property(item: &mut ItemTraits, random: &mut impl Random) {
    let Some(weapon) = is_weapon(item) else {
        return;
    };
    let mut groups = ALL;
    let property = loop {
        match pick(groups, weapon, item.level, random).map(|group| &group.of) {
            Some(Groups(inner)) => groups = inner,
            Some(Properties(all)) => break pick(all, weapon, item.level, random),
            None => break None,
        }
    };
    let Some(property) = property else {
        return;
    };
    // It is drawn also for an item that has no place left for it.
    let Some(slot) = item.effects.iter_mut().find(|effect| effect.on == 0) else {
        return;
    };
    *slot = Effect {
        on: property.on,
        by: match property.by {
            By::Always(by) => by,
            By::Between(from, to) => random.number(from, to).into(),
        },
    };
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
}

// ---- What there is ----

// `APPLY_` in structs.h.
const STRENGTH: i16 = 1;
pub(crate) const DEXTERITY: i16 = 2;
const INTELLIGENCE: i16 = 3;
const WISDOM: i16 = 4;
const CONSTITUTION: i16 = 5;
const AGE: i16 = 9;
const MANA: i16 = 12;
const HIT_POINTS: i16 = 13;
const MOVEMENT: i16 = 14;
const ARMOR: i16 = 17;
const HITTING: i16 = 18;
const DAMAGE: i16 = 19;
const RESISTANCE: i16 = 26;
const SUSCEPTIBILITY: i16 = 27;
const IMMUNITY: i16 = 28;
const SPELL: i16 = 29;
/// What a weapon does when it hits.
pub(crate) const WEAPON_SPELL: i16 = 30;
const BACKSTAB: i16 = 32;
const SNEAK: i16 = 34;
const HIDE: i16 = 35;
const BASH: i16 = 36;
const PICK: i16 = 37;
const STEAL: i16 = 38;
const TRACK: i16 = 39;
const HITTING_AND_DAMAGE: i16 = 40;
const DICE_AND_SIDES: i16 = 41;
const DICE: i16 = 42;
const SIDES: i16 = 43;
const RIDE: i16 = 47;
const SPELL_OF_THE_SECOND_WORD: i16 = 48;
const CHARISMA: i16 = 50;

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

const fn same(weight: i32, name: &'static str, on: i16, by: i64) -> Property {
    Property {
        weight,
        level: 0,
        name,
        on,
        by: By::Always(by),
    }
}

const fn changes(weight: i32, name: &'static str, on: i16, from: i32, to: i32) -> Property {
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
    same(weight, name, SPELL, flags as i64)
}

const fn more_flags(weight: i32, name: &'static str, flags: i64) -> Property {
    same(weight, name, SPELL_OF_THE_SECOND_WORD, flags)
}

/// By the number of a spell or a skill.
const fn casts(weight: i32, name: &'static str, spell: i64) -> Property {
    same(weight, name, WEAPON_SPELL, spell)
}

const fn chaos(weight: i32, on: i16, kind: Immunities) -> Property {
    same(weight, "Chaos", on, kind.0 as i64)
}

const fn suffers(weight: i32, kind: Immunities) -> Property {
    chaos(weight, SUSCEPTIBILITY, kind)
}

const fn is_immune(weight: i32, kind: Immunities) -> Property {
    chaos(weight, IMMUNITY, kind)
}

const fn resists(weight: i32, level: i64, kind: Immunities) -> Property {
    Property {
        level,
        ..chaos(weight, RESISTANCE, kind)
    }
}

const fn resists_all(weight: i32, name: &'static str, kinds: i64) -> Property {
    same(weight, name, RESISTANCE, kinds)
}

/// The groups and what is in them, in the order of `setup_random_tree`.
const ALL: &[Group] = &[
    // Spells.
    any(
        75,
        Properties(&[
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
        Properties(&[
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
                Properties(&[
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
                Properties(&[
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
                Properties(&[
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
                Properties(&[
                    resists_all(10, "Rainbows", 0x38f),
                    flags(20, "Allsight", 0x4600_8038),
                    flags(40, "Hiding", 0x18_2002),
                    flags(60, "the Protector", 0x4_0080),
                    changes(40, "Eternal Health", HIT_POINTS, 150, 200),
                    changes(40, "Eternal Magic", MANA, 150, 200),
                    changes(40, "Eternal Life", AGE, 100, 150),
                    changes(60, "Flawlessness", HITTING, 10, 20),
                    changes(30, "Slaughter", HITTING_AND_DAMAGE, 7, 10),
                    changes(20, "Rage", DICE_AND_SIDES, 3, 5),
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
                Properties(&[
                    changes(150, "Weakness", STRENGTH, -5, -1),
                    changes(100, "Might", STRENGTH, 1, 2),
                    changes(50, "Strength", STRENGTH, 2, 3),
                    changes(25, "Power", STRENGTH, 3, 4),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(150, "Fools", INTELLIGENCE, -5, -1),
                    changes(100, "Learning", INTELLIGENCE, 1, 2),
                    changes(50, "Intelligence", INTELLIGENCE, 2, 3),
                    changes(25, "Knowledge", INTELLIGENCE, 3, 4),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(150, "Ignorance", WISDOM, -5, -1),
                    changes(100, "Discretion", WISDOM, 1, 2),
                    changes(50, "Wisdom", WISDOM, 2, 3),
                    changes(25, "Judgement", WISDOM, 3, 4),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(150, "Fumbling", DEXTERITY, -5, -1),
                    changes(100, "Skill", DEXTERITY, 1, 2),
                    changes(50, "Dexterity", DEXTERITY, 2, 3),
                    changes(25, "Agility", DEXTERITY, 3, 4),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(150, "Illness", CONSTITUTION, -5, -1),
                    changes(100, "Stamina", CONSTITUTION, 1, 2),
                    changes(50, "Constitution", CONSTITUTION, 2, 3),
                    changes(25, "Endurance", CONSTITUTION, 3, 4),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(150, "Monstrosity", CHARISMA, -5, -1),
                    changes(100, "Attraction", CHARISMA, 1, 2),
                    changes(50, "Charisma", CHARISMA, 2, 3),
                    changes(25, "Beauty", CHARISMA, 3, 4),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(25, "Eternity", AGE, -40, -20),
                    changes(50, "Longevity", AGE, -30, -10),
                    changes(100, "Youth", AGE, -20, -1),
                    changes(150, "Days", AGE, 1, 20),
                    changes(100, "Years", AGE, 10, 30),
                    changes(50, "Centuries", AGE, 20, 40),
                    changes(25, "Millenia", AGE, 30, 50),
                    changes(10, "Eons", AGE, 40, 75),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(125, "Pity", DAMAGE, -5, -1),
                    changes(100, "Harm", DAMAGE, 1, 2),
                    changes(50, "Damage", DAMAGE, 2, 3),
                    changes(25, "Pain", DAMAGE, 3, 4),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(125, "Mercy", HITTING, -5, -1),
                    changes(100, "Aim", HITTING, 1, 2),
                    changes(50, "Precision", HITTING, 2, 3),
                    changes(25, "Accuracy", HITTING, 3, 4),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(150, "Guilt", HITTING_AND_DAMAGE, -5, -1),
                    changes(125, "Death", HITTING_AND_DAMAGE, 1, 2),
                    changes(100, "Blood", HITTING_AND_DAMAGE, 2, 3),
                    changes(75, "Trauma", HITTING_AND_DAMAGE, 3, 4),
                    changes(50, "Gore", HITTING_AND_DAMAGE, 4, 5),
                    changes(25, "Carnage", HITTING_AND_DAMAGE, 5, 6),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(125, "Vulnerability", ARMOR, 1, 40),
                    changes(100, "Fortification", ARMOR, -20, -1),
                    changes(75, "Protection", ARMOR, -30, -10),
                    changes(50, "Defence", ARMOR, -40, -20),
                    changes(150, "Frailty", ARMOR, -20, -1),
                    changes(100, "Tolerance", ARMOR, 1, 20),
                    changes(50, "Resistance", ARMOR, 10, 30),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(150, "Slaves", HIT_POINTS, -50, -20),
                    changes(125, "Vassals", HIT_POINTS, -30, -1),
                    changes(100, "Fighters", HIT_POINTS, 1, 25),
                    changes(75, "Warriors", HIT_POINTS, 20, 50),
                    changes(50, "Heroes", HIT_POINTS, 45, 75),
                    changes(25, "Kings", HIT_POINTS, 70, 100),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(150, "Idiots", MANA, -50, -20),
                    changes(125, "Cretins", MANA, -30, -1),
                    changes(100, "Sages", MANA, 1, 25),
                    changes(75, "Mages", MANA, 20, 50),
                    changes(50, "Sorcerers", MANA, 45, 75),
                    changes(25, "Wizards", MANA, 70, 100),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(150, "Sloths", MOVEMENT, -50, -20),
                    changes(125, "Loiterers", MOVEMENT, -30, -1),
                    changes(100, "Pilgrims", MOVEMENT, 1, 25),
                    changes(75, "Nomads", MOVEMENT, 20, 50),
                    changes(50, "Travelers", MOVEMENT, 45, 75),
                    changes(25, "Explorers", MOVEMENT, 70, 100),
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
                Properties(&[
                    changes(150, "Bashing", BASH, 1, 20),
                    changes(100, "Ram", BASH, 10, 30),
                    changes(50, "Rhino", BASH, 20, 40),
                ]),
            ),
            any(
                100,
                Properties(&[
                    changes(100, "Deceit", HIDE, 1, 20),
                    changes(50, "Shades", HIDE, 10, 30),
                    changes(100, "Bandits", PICK, 1, 20),
                    changes(50, "Robbers", PICK, 10, 30),
                    changes(100, "Filchers", STEAL, 1, 20),
                    changes(50, "Outlaws", STEAL, 10, 30),
                    changes(100, "Brigands", SNEAK, 1, 20),
                    changes(50, "Stealth", SNEAK, 10, 30),
                    changes(100, "Piercing", BACKSTAB, 1, 20),
                    changes(50, "Thieves", BACKSTAB, 10, 30),
                ]),
            ),
            any(
                25,
                Properties(&[
                    changes(125, "Lost", TRACK, -30, -1),
                    changes(100, "Scouts", TRACK, 1, 20),
                    changes(75, "Pursuit", TRACK, 10, 30),
                    changes(50, "Predators", TRACK, 20, 40),
                ]),
            ),
            any(
                20,
                Properties(&[
                    changes(150, "GlassGrip", DICE_AND_SIDES, -3, -1),
                    changes(130, "Gout", DICE, -3, -1),
                    changes(110, "Arthritis", SIDES, -3, -1),
                    changes(90, "Grip", DICE, 1, 2),
                    changes(70, "Vise", SIDES, 1, 3),
                    changes(50, "IronFist", DICE_AND_SIDES, 1, 2),
                    changes(30, "BrassClaw", DICE_AND_SIDES, 2, 3),
                ]),
            ),
            any(
                10,
                Properties(&[
                    changes(100, "Riding", RIDE, 1, 20),
                    changes(50, "Jousting", RIDE, 10, 30),
                ]),
            ),
        ]),
    ),
    // Two spells at once.
    any(
        75,
        Properties(&[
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
        Properties(&[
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
        Properties(&[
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
                Properties(&[
                    casts(100, "FireStar", 67), // acid blast
                    casts(50, "Cthulhu", 32),   // acid rain
                ]),
            ),
            weapons(
                30,
                Properties(&[
                    casts(150, "Cold", 8),      // chill touch
                    casts(100, "Frost", 20),    // frost cloud
                    casts(50, "Blizzards", 72), // ice storm
                ]),
            ),
            weapons(
                40,
                Properties(&[
                    casts(100, "Ghouls", 59),  // weakness
                    casts(150, "Ghosts", 25),  // energy drain
                    casts(66, "Ghasts", 157),  // drain mana
                    casts(33, "Vampires", 74), // vampyric touch
                ]),
            ),
            weapons(
                50,
                Properties(&[
                    casts(150, "Shock", 37),   // shocking grasp
                    casts(120, "Thunder", 41), // electrocute
                    casts(90, "Static", 58),   // electric fire
                    casts(60, "Storms", 10),   // chain electrocution
                    casts(30, "Zeus", 6),      // call lightning
                ]),
            ),
            weapons(
                50,
                Properties(&[
                    casts(150, "Suffering", 22), // harmful touch
                    casts(120, "Anguish", 70),   // wither
                    casts(90, "Agony", 27),      // rupture
                    casts(60, "Torment", 30),    // implode
                    casts(30, "Torture", 109),   // disintegrate
                ]),
            ),
            weapons(
                50,
                Properties(&[
                    casts(150, "Heat", 5),       // burning hands
                    casts(120, "Fire", 18),      // fire wind
                    casts(90, "Immolation", 57), // flamestrike
                    casts(60, "Inferno", 26),    // fireball
                    casts(30, "Volcanoes", 110), // lava storm
                ]),
            ),
            weapons(
                90,
                Properties(&[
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
                Properties(&[
                    casts(100, "Serpents", 33), // poison
                    casts(50, "Asps", 34),      // poison gas
                ]),
            ),
            weapons(
                80,
                Properties(&[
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
