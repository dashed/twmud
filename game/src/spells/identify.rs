//! What `identify` says of a thing and how much of that somebody can tell by `appraise`.

use std::io::Write as _;

use crate::class::{Class, ClassSet, Classes};
use crate::effects::change::On;
use crate::random::Random;
use crate::skills::Skill;
use crate::world::code::{ItemKind, name_of_change};
use crate::world::flags::{AffectFlags, Immunities, MoreAffectFlags, Worded as _, names};
use crate::world::live::ItemTraits;
use crate::world::template::Effect;

/// All that there is to know of a thing: `spell_identify` in magic.c.
pub fn describe(item: &ItemTraits) -> Vec<u8> {
    report(item, Insight::All)
}

/// A thief with a single class identifies an item outright. Others can guess at some of it.
pub(crate) fn appraised(
    item: &ItemTraits,
    classes: Classes,
    error: i32,
    random: &mut impl Random,
) -> Vec<u8> {
    if classes.set.has(Class::Thief) && classes.is_pure() {
        return describe(item);
    }
    report(
        item,
        Insight::Some {
            classes: classes.set,
            error,
            random,
        },
    )
}

enum Insight<'a> {
    All,
    Some {
        classes: ClassSet,
        error: i32,
        random: &'a mut dyn Random,
    },
}

impl Insight<'_> {
    fn has(&self, class: Class) -> bool {
        match self {
            Self::All => true,
            Self::Some { classes, .. } => classes.has(class),
        }
    }

    /// `app_rand` rounds the percentage to a float, and the change to an integer.
    fn estimate(&mut self, value: i32, least: i32) -> i32 {
        let Self::Some { error, random, .. } = self else {
            return value;
        };
        let part = (f64::from(*error) / 100.0) as f32;
        let change = if random.number(0, 1) == 1 {
            part
        } else {
            -part
        };
        let guess = i64::from(value) - (value as f32 * change) as i64;
        guess.clamp(i64::from(least), i64::from(i32::MAX)) as i32
    }

    fn misses(&mut self) -> bool {
        match self {
            Self::All => false,
            Self::Some { error, random, .. } => random.number(0, 101) < *error,
        }
    }
}

fn report(item: &ItemTraits, mut knows: Insight<'_>) -> Vec<u8> {
    let all = matches!(knows, Insight::All);
    let mut text = Vec::new();
    if all {
        text.extend(b"You feel informed:\n\r");
    }
    text.extend(b"Object '");
    text.extend(item.name.as_bytes());
    let mut line = |line: std::fmt::Arguments| {
        let _ = text.write_fmt(line);
        text.extend(b"\n\r");
    };
    let [first, second, third, last] = item.values;
    line(format_args!(
        "', Item type: {} {}",
        item.edge().name(),
        item.kind.name()
    ));
    if knows.has(Class::Cleric) || knows.has(Class::Druid) {
        line(format_args!("Item is: {}", item.flags.names()));
    }
    // Within a line the server estimates the last number first.
    if knows.has(Class::Thief) {
        let rent = knows.estimate(item.rent.number(), -1);
        let cost = knows.estimate(item.cost, -1);
        line(format_args!(
            "Weight: {}, Value: {cost}, Rent cost: {rent}",
            item.weight()
        ));
        if !all {
            line(format_args!(""));
        }
    } else {
        line(format_args!("Weight: {}", item.weight()));
    }
    if all {
        line(format_args!(
            "Level: {}, Durability: {}, Encumbrance: {}",
            item.level, item.durability, item.encumbrance
        ));
    }
    let fights = knows.has(Class::Warrior) || knows.has(Class::Paladin) || knows.has(Class::Ranger);
    match item.kind.known() {
        Some(ItemKind::Scroll | ItemKind::Potion) if knows.has(Class::Mage) => {
            let level = knows.estimate(first, 1);
            line(format_args!("Level {level} spells of:"));
            for spell in [second, third, last] {
                if spell >= 1 {
                    if knows.misses() {
                        line(format_args!("Unknown"));
                    } else {
                        line(format_args!("  {}", Skill::name_of(spell)));
                    }
                }
            }
        }
        Some(ItemKind::Wand | ItemKind::Staff) if knows.has(Class::Mage) => {
            let left = knows.estimate(third, 1);
            let charges = knows.estimate(second, 1);
            let level = knows.estimate(first, 1);
            line(format_args!(
                "Has {charges} charges, with {left} charges left."
            ));
            line(format_args!("Level {level} spell of:"));
            // Even an empty wand has its draw.
            if knows.misses() {
                line(format_args!("Unknown"));
            } else if last >= 1 {
                line(format_args!("  {}", Skill::name_of(last)));
            }
        }
        Some(ItemKind::Weapon) if fights => {
            let third = knows.estimate(third, 1);
            let second = knows.estimate(second, 1);
            line(format_args!("Damage Dice is '{second}D{third}'"));
        }
        Some(ItemKind::FireWeapon) if knows.has(Class::Ranger) => {
            let third = knows.estimate(third, 1);
            let second = knows.estimate(second, 1);
            line(format_args!("Hit is '{second}'"));
            line(format_args!("Max range/Dam is '{third}'"));
            line(format_args!(
                "Type of bow[must match arrow type #] is '{last}'"
            ));
        }
        Some(ItemKind::Missile) if knows.has(Class::Ranger) => {
            let third = knows.estimate(third, 1);
            let second = knows.estimate(second, 1);
            let first = knows.estimate(first, 0);
            line(format_args!(
                "Change of breaking on impact[Percentage] is '{first}'"
            ));
            line(format_args!("Damage Dice is '{second}D{third}'"));
            line(format_args!(
                "Type of arrow[must match bow type #] is '{last}'"
            ));
        }
        Some(ItemKind::Armor) if fights => {
            line(format_args!("AC-apply is {}", knows.estimate(first, 1)))
        }
        Some(ItemKind::SpellBook) if all => {
            for (page, left) in item.values.iter().enumerate() {
                line(format_args!("Page {page} {}", written_by(*left)));
            }
        }
        _ => (),
    }
    if !all {
        return text;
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
    changes_in(&item.effects)
}

fn changes_in(effects: &[Effect]) -> impl Iterator<Item = &Effect> {
    effects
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

/// The fifth place may have writing too, even though only four pages have a count
/// of how many times the spell can be cast. A spell number may be unknown.
fn writing(effects: &[Effect]) -> impl Iterator<Item = &Effect> {
    changes_in(effects).filter(|effect| effect.is_on(On::Page))
}

pub(crate) fn book_text(book: &ItemTraits) -> Vec<u8> {
    let mut text = book.short_description.as_bytes().to_vec();
    text.extend(b" contains the text for:\n\r");
    for effect in writing(&book.effects) {
        text.extend(b"  ");
        text.extend(amount(effect).as_bytes());
        text.extend(b"\n\r");
    }
    text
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

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::world::template::MOST_EFFECTS;

    #[kani::proof]
    #[kani::unwind(6)]
    fn the_whole_book_is_read_in_order() {
        let effects = [(); MOST_EFFECTS].map(|()| Effect {
            on: kani::any(),
            by: kani::any(),
        });
        let mut read = writing(&effects);
        kani::cover!(effects[4].on == 51 && effects[4].by < 0);
        kani::cover!(effects[0].on == 51 && effects[0].by == 0 && effects[1].on != 51);
        for effect in &effects {
            if effect.on == 51 && effect.by != 0 {
                assert!(read.next() == Some(effect));
            }
        }
        assert!(read.next().is_none());
    }
}
