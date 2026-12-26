//! What is in files and counts: the items of players who are not in the world, and those that wait for
//! somebody in letters.
//!
//! An item counts from [`World::add_item`] to [`World::remove_item`]. When a player leaves, their
//! items end, and those that their save has count for it until they come back or are deleted. An item
//! that is sent ends as well, and counts until its letter is received or deleted. What each file has is
//! kept here, also while its owner plays, since they may leave without a new one.
//! `spec/counts.spock` has the rule.
//!
//! A start knows of no file. It hears of a save as soon as somebody reads or writes it.

use std::collections::BTreeMap;

use super::World;
use crate::save::FileName;
use crate::session::Name;
use crate::world::number::ItemNumber;

/// By the name of the player, in small letters.
type Files = BTreeMap<Vec<u8>, Vec<ItemNumber>>;

#[derive(Clone, Debug, Default)]
pub(super) struct Away {
    /// Of all players of whom that is known. They count while their player is not in the world.
    saves: Files,
    /// Of all players.
    letters: Files,
}

impl World {
    /// The save of `name` has these items from now on, and no others.
    pub(crate) fn save_has(&mut self, name: &[u8], items: impl Iterator<Item = ItemNumber>) {
        let known = items.filter(|item| self.items.count(*item).is_some());
        let kinds = known.collect();
        self.changes_save(name, |saves, name| {
            saves.insert(name, kinds);
        });
    }

    /// There is no save of `name` any more.
    pub(crate) fn save_is_gone(&mut self, name: &[u8]) {
        self.known.forget(name);
        self.owes_nothing(name);
        // There is no longer anybody of that name to whom a hero point could go.
        self.election.is_left_by(&Name::saved(name.to_vec()));
        self.changes_save(name, |saves, name| {
            saves.remove(&name);
        });
    }

    pub(crate) fn knows_save(&self, name: &[u8]) -> bool {
        self.away.saves.contains_key(&name.to_ascii_lowercase())
    }

    fn changes_save(&mut self, name: &[u8], change: impl FnOnce(&mut Files, Vec<u8>)) {
        self.save_counts(name, false);
        change(&mut self.away.saves, name.to_ascii_lowercase());
        self.save_counts(name, true);
    }

    /// Whether the save of `name` counts from now on. Of somebody who is in the world it does not.
    pub(super) fn save_counts(&mut self, name: &[u8], counts: bool) {
        if self.find_player(&Name::saved(name.to_vec())).is_some() {
            return;
        }
        let kinds = self.away.saves.get(&name.to_ascii_lowercase());
        for number in kinds.into_iter().flatten() {
            if let Some(count) = self.items.count_mut(*number) {
                match counts {
                    true => count.in_files += 1,
                    false => count.in_files -= 1,
                }
            }
        }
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

    /// The files of one name are those of another one now, which is not the same in capitals. Those that
    /// it had are gone: `rename_letters`. Whoever had the one name plays, and nobody who plays had the
    /// other, so its save counted. The lists hear of the new name with the next save.
    pub(super) fn files_went_along(&mut self, from: &FileName, to: &FileName) {
        let [from, to] = [from, to].map(|name| name.as_str().as_bytes());
        for name in [from, to] {
            self.known.forget(name);
        }
        let Away { saves, letters } = &mut self.away;
        let gone = [saves, letters].map(|files| {
            let moved = files.remove(from);
            match moved {
                Some(kinds) => files.insert(to.to_vec(), kinds),
                None => files.remove(to),
            }
        });
        for kinds in gone {
            self.uncount_in_file(kinds);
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
        let is_away = |name: &[u8]| self.find_player(&Name::saved(name.to_vec())).is_none();
        let saves = self.away.saves.iter().filter(|(name, _)| is_away(name));
        let files = saves.chain(&self.away.letters).map(|(_, kinds)| kinds);
        let counting: Vec<_> = files.collect();
        let wrong = kinds.filter(|number| {
            let there = counting
                .iter()
                .copied()
                .flatten()
                .filter(|kind| *kind == number);
            let count = self.items.count(*number);
            count.is_some_and(|count| count.in_files as usize != there.count())
        });
        wrong
            .map(|number| format!("item {number} counts wrongly for files"))
            .collect()
    }
}
