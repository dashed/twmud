//! What is in files and still counts: the items of players who are not in the world, and those that
//! wait for somebody in letters.
//!
//! An item counts from [`World::add_item`] to [`World::remove_item`]. When a player leaves, their
//! items end, and those that the save has count for it until they come back or are deleted. An item
//! that is sent ends as well, and counts until its letter is received or deleted. What each file added
//! is remembered here, and that is taken off again: the file can be damaged by then.
//! `spec/counts.spock` has the rule.

use std::collections::BTreeMap;

use super::World;
use crate::world::number::ItemNumber;

/// By the name of the player, in small letters.
type Files = BTreeMap<Vec<u8>, Vec<ItemNumber>>;

#[derive(Clone, Debug, Default)]
pub(super) struct Away {
    /// Only of players who are not in the world.
    saves: Files,
    /// Of all players.
    letters: Files,
}

impl World {
    /// From now on the items in the save of `name`, who is not in the world, count, and those that it
    /// had before do not.
    pub(crate) fn save_counts(&mut self, name: &[u8], items: impl Iterator<Item = ItemNumber>) {
        self.save_counts_no_more(name);
        let kinds = self.count_in_file(items);
        self.away.saves.insert(name.to_ascii_lowercase(), kinds);
    }

    /// They come into the world, or the save is deleted.
    pub(crate) fn save_counts_no_more(&mut self, name: &[u8]) {
        let kinds = self.away.saves.remove(&name.to_ascii_lowercase());
        self.uncount_in_file(kinds);
    }

    /// One more letter waits for `name`, with this in it: `count_letter`.
    pub(crate) fn letter_counts(&mut self, name: &[u8], item: ItemNumber) {
        let kinds = self.count_in_file([item].into_iter());
        let letters = self.away.letters.entry(name.to_ascii_lowercase());
        letters.or_default().extend(kinds);
    }

    /// The letters for `name` are deleted: `uncount_letters`.
    pub(crate) fn letters_count_no_more(&mut self, name: &[u8]) {
        let kinds = self.away.letters.remove(&name.to_ascii_lowercase());
        self.uncount_in_file(kinds);
    }

    /// The letters for one name are for another one now, and those that it had are deleted:
    /// `rename_letters`.
    pub(super) fn letters_go_along(&mut self, from: &[u8], to: &[u8]) {
        self.letters_count_no_more(to);
        let letters = self.away.letters.remove(&from.to_ascii_lowercase());
        if let Some(letters) = letters {
            self.away.letters.insert(to.to_ascii_lowercase(), letters);
        }
    }

    /// Says which of them count: an item can be of no kind.
    fn count_in_file(&mut self, items: impl Iterator<Item = ItemNumber>) -> Vec<ItemNumber> {
        let mut kinds = Vec::new();
        for number in items {
            if let Some(count) = self.items.count_mut(number) {
                count.in_files += 1;
                kinds.push(number);
            }
        }
        kinds
    }

    fn uncount_in_file(&mut self, kinds: Option<Vec<ItemNumber>>) {
        for number in kinds.into_iter().flatten() {
            if let Some(count) = self.items.count_mut(number) {
                count.in_files -= 1;
            }
        }
    }

    pub(super) fn check_files(&self) -> Vec<String> {
        let kinds = self.items.table.iter().map(|kind| kind.number);
        let wrong = kinds.filter(|number| {
            let files = self.away.saves.values().chain(self.away.letters.values());
            let there = files.flatten().filter(|kind| *kind == number);
            let count = self.items.count(*number);
            count.is_some_and(|count| count.in_files as usize != there.count())
        });
        wrong
            .map(|number| format!("item {number} counts wrongly for files"))
            .collect()
    }
}
