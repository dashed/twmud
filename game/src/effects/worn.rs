//! What an item changes while it is worn: `raw_equip` in db.relate.c.

use crate::world::code::{Coded, ItemKind};
use crate::world::live::Item;

use super::change::{Change, On};

/// All that this item changes while it is worn there: `place` is one of `WEAR_*` in structs.h.
pub fn worn(item: &Item, place: usize) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut at = 0;
    while at < item.effects.len() {
        changes.push(Change {
            on: item.effects[at].on as i8,
            by: item.effects[at].by,
            flags: 0,
        });
        at += 1;
    }
    changes.push(Change {
        on: On::Armor.number(),
        by: -armor(item.kind, item.values[0], place),
        flags: 0,
    });
    changes
}

/// What it changes for good in something that is made out of it: `AddAffects` in magic.c. Nothing behind
/// the first empty place counts.
pub fn built_in(item: &Item) -> impl Iterator<Item = Change> {
    let effects = item
        .effects
        .iter()
        .take_while(|effect| !effect.is_on(On::Nothing));
    effects.map(|effect| Change {
        on: effect.on as i8,
        by: effect.by,
        flags: 0,
    })
}

/// So much better armor.
pub fn better_armor(by: i32) -> Change {
    Change {
        on: On::Armor.number(),
        by: -i64::from(by),
        flags: 0,
    }
}

/// What a piece of armor is worth: `apply_ac` in handler.c. Around the body three times its first
/// value, and nothing where no armor goes, such as around a finger.
pub fn armor(kind: Coded<ItemKind>, value: i32, place: usize) -> i64 {
    let times = match (kind.known(), place) {
        (Some(ItemKind::Armor), 5) => 3,
        (Some(ItemKind::Armor), 6 | 7) => 2,
        (Some(ItemKind::Armor), 8..=11) => 1,
        _ => 0,
    };
    times * i64::from(value)
}
