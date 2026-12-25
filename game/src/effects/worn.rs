//! What an item changes while it is worn: `raw_equip` in db.relate.c.

use crate::world::code::{Coded, ItemKind};
use crate::world::live::Item;

use super::change::Change;

/// `APPLY_ARMOR` in structs.h.
const ARMOR: i8 = 17;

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
        on: ARMOR,
        by: -armor(item.kind, item.values[0], place),
        flags: 0,
    });
    changes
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
