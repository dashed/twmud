//! What `identify` says of a thing.

use std::io::Write as _;

use crate::skills::Skill;
use crate::world::code::{ItemKind, name_of_change};
use crate::world::flags::{AffectFlags, Immunities, MoreAffectFlags, Worded as _, names};
use crate::world::live::ItemTraits;
use crate::world::template::Effect;

/// All that there is to know of a thing: `spell_identify` in magic.c.
pub fn describe(item: &ItemTraits) -> Vec<u8> {
    let mut text = b"You feel informed:\n\rObject '".to_vec();
    text.extend(item.name.as_bytes());
    let mut line = |line: std::fmt::Arguments| {
        text.write_fmt(line).expect("memory takes any text");
        text.extend(b"\n\r");
    };
    let [first, second, third, last] = item.values;
    line(format_args!(
        "', Item type: {} {}",
        way_to_hurt(last),
        item.kind.name()
    ));
    line(format_args!("Item is: {}", item.flags.names()));
    line(format_args!(
        "Weight: {}, Value: {}, Rent cost: {}",
        item.weight(),
        item.cost,
        item.rent
    ));
    line(format_args!(
        "Level: {}, Durability: {}, Encumbrance: {}",
        item.level, item.durability, item.encumbrance
    ));
    match item.kind.known() {
        Some(ItemKind::Scroll | ItemKind::Potion) => {
            line(format_args!("Level {first} spells of:"));
            for spell in [second, third, last] {
                if spell >= 1 {
                    line(format_args!("  {}", spell_name(spell)));
                }
            }
        }
        Some(ItemKind::Wand | ItemKind::Staff) => {
            line(format_args!(
                "Has {second} charges, with {third} charges left."
            ));
            line(format_args!("Level {first} spell of:"));
            if last >= 1 {
                line(format_args!("  {}", spell_name(last)));
            }
        }
        Some(ItemKind::Weapon) => line(format_args!("Damage Dice is '{second}D{third}'")),
        Some(ItemKind::FireWeapon) => {
            line(format_args!("Hit is '{second}'"));
            line(format_args!("Max range/Dam is '{third}'"));
            line(format_args!(
                "Type of bow[must match arrow type #] is '{last}'"
            ));
        }
        Some(ItemKind::Missile) => {
            line(format_args!(
                "Change of breaking on impact[Percentage] is '{first}'"
            ));
            line(format_args!("Damage Dice is '{second}D{third}'"));
            line(format_args!(
                "Type of arrow[must match bow type #] is '{last}'"
            ));
        }
        Some(ItemKind::Armor) => line(format_args!("AC-apply is {first}")),
        Some(ItemKind::SpellBook) => {
            for (page, left) in item.values.iter().enumerate() {
                line(format_args!("Page {page} {}", written_by(*left)));
            }
        }
        _ => (),
    }
    let gives = |effect: &&Effect| effect.on != 0 && effect.by != 0;
    let mut effects = item.effects.iter().filter(gives).peekable();
    if effects.peek().is_some() {
        line(format_args!("Can affect you as :"));
    }
    for Effect { on, by } in effects {
        let what = name_of_change(*on);
        match on {
            51 => line(format_args!(
                "    Contains text of : {}",
                spell_name(*by as i32)
            )),
            _ => line(format_args!("    Affects : {what} By {}", amount(*on, *by))),
        }
    }
    text
}

/// By the last of its values, whatever kind of thing it is: `GET_WPN_DMG_TYPE`.
fn way_to_hurt(value: i32) -> &'static str {
    match value {
        12 => "RANGED",
        10.. => "SLASH",
        5.. => "PIERCE",
        _ => "BLUNT",
    }
}

/// The number, or what it stands for.
fn amount(on: i16, by: i64) -> String {
    let bits = by.cast_unsigned();
    match on {
        // What it makes somebody resist, be immune to and suffer from.
        26..=28 => names::<Immunities>(bits),
        29 => names::<AffectFlags>(bits),
        48 => names::<MoreAffectFlags>(bits),
        // The spell that a weapon casts, and the one that something eats.
        30 | 31 => spell_name(by as i32),
        _ => by.to_string(),
    }
}

/// `spell_name` in spelltab.c.
fn spell_name(number: i32) -> String {
    match Skill::from_number(number) {
        Some(skill) => skill.terms().name.to_owned(),
        None => format!("Illegal Spell #{number}"),
    }
}

/// How well a page of a book is written, by how often it can be read.
fn written_by(left: i32) -> &'static str {
    match left {
        i32::MIN..=0 => "has not been written on yet.",
        1..=250 => "was inscribed by a child.",
        251..=500 => "was inscribed by an apprentice. ",
        501..=750 => "was inscribed by an journeyman. ",
        751..=1000 => "was inscribed by a true master. ",
        _ => "was inscribed by the Gods themselves.",
    }
}
