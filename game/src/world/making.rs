//! Makes monsters and items from their templates. This is the only place that knows both, and the
//! only one that draws numbers for it.

use super::code::ItemKind;
use super::live::{Abilities, Character, Conditions, Item, Kind, Points};
use super::template::{HitPoints, ItemTemplate, MOST_EFFECTS, MonsterTemplate};
use crate::random::Random;

/// `MOB_MAX_DIVISOR` in structs.h.
const BEATS: i32 = 200;

fn beat(random: &mut impl Random) -> u8 {
    random.number(0, BEATS - 1) as u8
}

/// What the server draws once for a kind of monster, when it makes the first of them. All of the
/// kind have it in common until the server is started again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rolled {
    pub hit_points: i32,
    pub experience: i64,
}

impl Rolled {
    /// The draws of `parse_mobile` in db.mobile.c.
    pub fn new(template: &MonsterTemplate, random: &mut impl Random) -> Rolled {
        let hit_points = match template.hit_points {
            HitPoints::Fixed(hit_points) => hit_points,
            HitPoints::Dice { dice, most } => {
                let thrown = random.dice(dice.count, dice.sides);
                let thrown = thrown.wrapping_add(dice.bonus);
                most.map_or(thrown, |most| thrown.min(most))
            }
        };
        // The server gives the template abilities too, which nobody ever has.
        abilities(template.level, random);
        Rolled {
            hit_points,
            experience: experience(template, hit_points),
        }
    }
}

/// What a monster is worth to who kills it: `balance_exp`.
fn experience(template: &MonsterTemplate, hit_points: i32) -> i64 {
    let level = i64::from(template.level);
    let damage = i64::from(template.damage.count) * i64::from(template.damage.sides);
    let sum = i64::from(template.attacks) * 10 + i64::from(hit_points / 2) + damage * 10
        - i64::from(template.armor / 10)
        + level * 10;
    let factor = match level {
        ..10 => 1.0,
        10..30 => 1.5,
        30..55 => 2.0,
        55..75 => 2.33,
        75..130 => 2.66,
        130..170 => 3.0,
        170..220 => 3.33,
        220..255 => 4.0,
        255.. => 2.0,
    };
    ((sum * level) as f64 * factor) as i64
}

/// `SetAbilities`. The server draws for each range of levels that a level is in, and keeps the last.
fn abilities(level: u8, random: &mut impl Random) -> Abilities {
    let mut draw = |from, to| {
        let mut one = || random.number(from, to) as i8;
        Abilities {
            strength: one(),
            intelligence: one(),
            wisdom: one(),
            dexterity: one(),
            constitution: one(),
            charisma: one(),
        }
    };
    if level == 255 {
        return Abilities::default();
    }
    let strong = draw(18, 25);
    match level {
        175.. => strong,
        125..175 => draw(15, 25),
        100..125 => draw(13, 25),
        40..100 => draw(11, 25),
        30..40 => draw(11, 20),
        20..30 => draw(11, 17),
        10..20 => draw(11, 13),
        ..10 => draw(9, 13),
    }
}

/// A new monster: `clone_mobile` and `random_mob_points` in db.mobile.c.
pub fn monster(template: &MonsterTemplate, rolled: Rolled, random: &mut impl Random) -> Character {
    let abilities = abilities(template.level, random);
    let beat = beat(random);
    // Up to a fifth more or less.
    let mut about = |value: f64| {
        let most = (value * 0.2) as i32;
        let by = random.number(0, most);
        if random.number(0, 1) != 0 { by } else { -by }
    };
    let hit_points = rolled.hit_points + about(rolled.hit_points.into());
    let gold = template.gold() + about(template.gold().into());
    let experience = rolled.experience + i64::from(about(rolled.experience as f64));
    Character {
        kind: Kind::Monster(template.number),
        name: template.name.clone(),
        short_description: template.short_description.clone(),
        long_description: template.long_description.clone(),
        description: template.description.clone(),
        sounds: template.sounds.clone(),
        flags: template.flags,
        affected_by: template.affected_by,
        alignment: template.alignment,
        level: template.level,
        race: template.race,
        sex: template.sex,
        weight: 200,
        height: 198,
        abilities,
        hit_points: Points::full(hit_points),
        mana: Points::full(10),
        movement: Points::full(150),
        gold,
        experience,
        attacks: template.attacks,
        hit_bonus: template.hit_bonus,
        armor: template.armor,
        damage: template.damage,
        position: template.position,
        default_position: template.default_position,
        immunity: template.immunity,
        saving_throws: [template.saving_throw; 5],
        conditions: Conditions {
            drunk: -1,
            full: -1,
            thirst: -1,
        },
        beat,
    }
}

/// An item exactly as its file has it: `make_object` with `NORAND`, as for the items of a save.
pub fn exact_item(template: &ItemTemplate, random: &mut impl Random) -> Item {
    let beat = beat(random);
    let mut item = Item {
        beat,
        name: template.name.clone(),
        short_description: template.short_description.clone(),
        description: template.description.clone(),
        action_description: template.action_description.clone(),
        kind: template.kind,
        flags: template.flags,
        wear: template.wear,
        values: template.values,
        weight: template.weight,
        cost: template.cost,
        rent: template.rent,
        level: template.level,
        durability: template.durability,
        encumbrance: template.encumbrance,
        extras: template.extras.iter().rev().cloned().collect(),
        ..Item::new(template.number)
    };
    for (slot, effect) in item.effects.iter_mut().zip(&template.effects) {
        *slot = *effect;
    }
    item
}

/// An item as a reset or a shop gets it.
#[derive(Clone, Debug, PartialEq)]
#[must_use = "one in 25 items is not finished"]
pub enum Varied {
    Finished(Item),
    /// It gets a random property on top, such as "of Fire": `add_random_obj` in db.random.c, which
    /// is not ported yet.
    WithProperty(Item),
}

/// An item that differs a little from others of its kind if it is worth something:
/// `clone_object` in db.object.c.
pub fn varied_item(template: &ItemTemplate, random: &mut impl Random) -> Varied {
    /// From this cost on, an item may lose effects.
    const COSTLY: i32 = 5000;
    const HIGHEST_LEVEL: i64 = 125;

    // The order of the draws is that of the server.
    let kept: [bool; MOST_EFFECTS] =
        std::array::from_fn(|_| random.percent() < 65 || template.cost < COSTLY);
    let mut item = exact_item(template, random);
    item.extras.reverse();
    let all = std::mem::take(&mut item.effects);
    let kept = all.iter().zip(kept).filter(|(_, kept)| *kept);
    for (slot, (effect, _)) in item.effects.iter_mut().zip(kept) {
        *slot = *effect;
    }

    if template.cost > COSTLY {
        match item.kind.known() {
            Some(ItemKind::Weapon) => {
                for value in &mut item.values[1..3] {
                    let half = *value / 2;
                    *value = (half + random.number_range(0, half)).max(1);
                }
                let damage = i64::from(item.values[1].wrapping_mul(item.values[2]));
                let level = damage * 3 / 5 / 5 * 5;
                item.level = item.level.max(level.min(HIGHEST_LEVEL));
            }
            Some(ItemKind::Armor | ItemKind::Treasure) => {
                let value = &mut item.values[0];
                *value = random.number_range(0, *value).max(1);
            }
            _ => {}
        }
    }
    if random.number_range(1, 1000) < 40 {
        Varied::WithProperty(item)
    } else {
        Varied::Finished(item)
    }
}
