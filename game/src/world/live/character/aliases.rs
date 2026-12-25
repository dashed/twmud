//! The words to which a player has given a line of their own: `aliases` of the C++ server.

use crate::save;

/// Each has one of [`save::Aliases::MOST`] places, and a new one gets the first that is free: what
/// stands in the list where one was taken away, and in a save, is the next that comes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aliases(Vec<Option<save::Alias>>);

impl Aliases {
    pub fn of_save(saved: &save::Aliases) -> Aliases {
        Aliases(saved.iter().cloned().map(Some).collect())
    }

    /// The next login finds them without the places that are free.
    pub fn to_save(&self) -> save::Aliases {
        let mut saved = save::Aliases::default();
        for alias in self.iter() {
            let added = saved.add(alias.clone());
            debug_assert!(added.is_ok(), "a save has as many places");
        }
        saved
    }

    pub fn iter(&self) -> impl Iterator<Item = &save::Alias> {
        self.0.iter().flatten()
    }

    /// The line that is meant by this word: `find_alias`. Capital letters make no difference. An old save
    /// can have two that differ in nothing else: then it is the one that is written like the word.
    pub fn line_for(&self, word: &[u8]) -> Option<&[u8]> {
        let alias = self.0[self.place(word)?].as_ref();
        alias.map(|alias| alias.line().as_bytes())
    }

    /// The word means this line from now on. If it had another one, it is written as it was. False if it
    /// is new and there is no place.
    #[must_use]
    pub fn give(&mut self, alias: save::Alias) -> bool {
        if let Some(place) = self.place(alias.word().as_bytes()) {
            let word = self.0[place].as_ref().map(|old| old.word().clone());
            self.0[place] = word.and_then(|word| save::Alias::new(word, alias.line().clone()));
            return true;
        }
        if let Some(free) = self.0.iter_mut().find(|place| place.is_none()) {
            *free = Some(alias);
            return true;
        }
        let has_room = self.0.len() < save::Aliases::MOST;
        if has_room {
            self.0.push(Some(alias));
        }
        has_room
    }

    /// The word means only itself again. False if it did before.
    #[must_use]
    pub fn take(&mut self, word: &[u8]) -> bool {
        let place = self.place(word);
        place.is_some_and(|place| self.0[place].take().is_some())
    }

    fn place(&self, word: &[u8]) -> Option<usize> {
        let with = |same: fn(&[u8], &[u8]) -> bool| {
            let is_it = |alias: &save::Alias| same(alias.word().as_bytes(), word);
            self.0
                .iter()
                .position(|alias| alias.as_ref().is_some_and(is_it))
        };
        with(|a, b| a == b).or_else(|| with(<[u8]>::eq_ignore_ascii_case))
    }
}
