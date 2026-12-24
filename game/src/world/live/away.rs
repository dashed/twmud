//! What the saves of players who are not in the world add to how many there are of each kind of item.
//!
//! An item counts from [`World::add_item`] to [`World::remove_item`]. When a player leaves, their
//! items end, and those that the save has count for it until they come back or are deleted. What each
//! save added is remembered here, and that is taken off again: the file can be damaged by then.
//! `spec/counts.spock` has the rule.

use std::collections::BTreeMap;

use super::World;
use crate::world::number::ItemNumber;

/// By the name of the player, in small letters.
pub(super) type Away = BTreeMap<Vec<u8>, Vec<ItemNumber>>;

impl World {
    /// From now on the items in the save of `name`, who is not in the world, count, and those that it
    /// had before do not.
    pub(crate) fn save_counts(&mut self, name: &[u8], items: impl Iterator<Item = ItemNumber>) {
        self.save_counts_no_more(name);
        let mut kinds = Vec::new();
        for number in items {
            // An item can be of no kind.
            if let Some(count) = self.items.count_mut(number) {
                count.in_saves += 1;
                kinds.push(number);
            }
        }
        self.away.insert(name.to_ascii_lowercase(), kinds);
    }

    /// They come into the world, or the save is deleted.
    pub(crate) fn save_counts_no_more(&mut self, name: &[u8]) {
        let kinds = self.away.remove(&name.to_ascii_lowercase());
        for number in kinds.into_iter().flatten() {
            if let Some(count) = self.items.count_mut(number) {
                count.in_saves -= 1;
            }
        }
    }

    pub(super) fn check_saves(&self) -> Vec<String> {
        let kinds = self.items.table.iter().map(|kind| kind.number);
        let wrong = kinds.filter(|number| {
            let there = self.away.values().flatten().filter(|kind| *kind == number);
            let count = self.items.count(*number);
            count.is_some_and(|count| count.in_saves as usize != there.count())
        });
        wrong
            .map(|number| format!("item {number} counts wrongly for saves"))
            .collect()
    }
}
