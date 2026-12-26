//! What `identify` says of a thing.

use std::io::Write as _;

use crate::effects::change::On;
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
        item.edge().name(),
        item.kind.name()
    ));
    line(format_args!("Item is: {}", item.flags.names()));
    line(format_args!(
        "Weight: {}, Value: {}, Rent cost: {}",
        item.weight(),
        item.cost,
        item.rent.number()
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
                    line(format_args!("  {}", Skill::name_of(spell)));
                }
            }
        }
        Some(ItemKind::Wand | ItemKind::Staff) => {
            line(format_args!(
                "Has {second} charges, with {third} charges left."
            ));
            line(format_args!("Level {first} spell of:"));
            if last >= 1 {
                line(format_args!("  {}", Skill::name_of(last)));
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
    let mut effects = changes(item).peekable();
    if effects.peek().is_some() {
        line(format_args!("Can affect you as :"));
    }
    for effect in effects {
        let by = amount(effect);
        if effect.is_on(On::Page) {
            line(format_args!("    Contains text of : {by}"));
        } else {
            let what = name_of_change(effect.on);
            line(format_args!("    Affects : {what} By {by}"));
        }
    }
    text
}

/// Effects shown by both `identify` and `stat`, in the order on the item.
pub(crate) fn changes(item: &ItemTraits) -> impl Iterator<Item = &Effect> {
    item.effects
        .iter()
        .filter(|effect| !effect.is_on(On::Nothing) && effect.by != 0)
}

/// By how much a thing changes something, or what that number stands for.
pub(crate) fn amount(effect: &Effect) -> String {
    let by = effect.by;
    let bits = by.cast_unsigned();
    match i8::try_from(effect.on).map(On::of) {
        Ok(On::Resistant | On::Susceptible | On::Immune) => names::<Immunities>(bits),
        Ok(On::Affected) => names::<AffectFlags>(bits),
        Ok(On::More) => names::<MoreAffectFlags>(bits),
        Ok(On::Weapon | On::Food | On::Page) => Skill::name_of(by as i32),
        _ => by.to_string(),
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
