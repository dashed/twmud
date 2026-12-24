//! An item in a save, and in the game.

use crate::random::Random;
use crate::save::record::{Item as Saved, ItemEffect};
use crate::save::{Items, LongText};
use crate::world::code::Coded;
use crate::world::flags::{ItemFlags, WearFlags};
use crate::world::live::{Item, Kept};
use crate::world::making;
use crate::world::number::ItemNumber;
use crate::world::template::{Effect, ItemTemplate, Table};
use crate::world::text::Text;

fn number(saved: &Saved) -> ItemNumber {
    match saved.number {
        Saved::OF_NO_KIND => ItemNumber::NONE,
        number => ItemNumber(number.into()),
    }
}

/// The numbers of all items in a save.
pub fn numbers(items: &Items) -> impl Iterator<Item = ItemNumber> {
    items.iter().map(|(_, _, item)| number(item))
}

/// The item of a save as it is in the game: `object_from_data` in db.player.c.
///
/// It is as the save has it. Its price and what can be read on it come from the files of the world,
/// if they still know its kind.
pub fn from_save(saved: &Saved, kinds: &Table<ItemTemplate>, random: &mut impl Random) -> Item {
    let number = number(saved);
    let mut item = match kinds.find(number) {
        Some(kind) => making::exact_item(kind, random),
        None => Item::new(number),
    };
    let text = |text: &LongText| Text::from(text.as_bytes());
    item.name = text(&saved.name);
    item.short_description = text(&saved.short_description);
    item.description = text(&saved.description);
    item.action_description = text(&saved.action_description);
    item.kind = Coded::from_number(saved.kind);
    item.flags = ItemFlags(saved.flags.into());
    item.wear = WearFlags(saved.wear);
    item.values = saved.values;
    item.weight = saved.weight;
    item.rent = saved.rent;
    item.level = saved.level.into();
    item.durability = saved.durability.into();
    item.encumbrance = saved.encumbrance.into();
    item.effects = saved.effects.each_ref().map(|effect| Effect {
        on: effect.applies_to,
        by: effect.modifier.into(),
    });
    item.kept = Kept {
        timer: saved.timer,
        no_loot: saved.no_loot,
    };
    item
}

/// What a save can hold of an item, and how many bytes of its texts it cannot. Where the game has
/// 64 bits for a number and the save 32, the others are lost: `putobject`.
pub fn to_save(item: &Item) -> (Saved, usize) {
    let mut lost = 0;
    let mut text = |text: &Text| {
        let (kept, more) = LongText::cut(text.as_bytes());
        lost += more;
        kept
    };
    let saved = Saved {
        // The world has none above 40001.
        number: item.number().0 as u16,
        kind: item.kind.number(),
        wear: item.wear.0,
        values: item.values,
        flags: item.flags.0 as u32,
        weight: item.weight,
        timer: item.kept.timer,
        rent: item.rent,
        level: item.level as i32,
        durability: item.durability as i32,
        encumbrance: item.encumbrance as i32,
        no_loot: item.kept.no_loot,
        name: text(&item.name),
        short_description: text(&item.short_description),
        description: text(&item.description),
        action_description: text(&item.action_description),
        effects: item.effects.map(|effect| ItemEffect {
            applies_to: effect.on,
            modifier: effect.by as i32,
        }),
    };
    (saved, lost)
}
