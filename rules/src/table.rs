//! A table in the order of its keys, each of which is there once. The other cores stand on it.
//!
//! All of it is in one list. So "which one is it", "the one before" and "all from the first to the
//! last" are one search or one walk, and there is no second list that could say something else.

use alloc::vec::Vec;

/// What entries are ordered by.
pub type Key = u128;

#[derive(Clone, Debug)]
pub struct Entry<T> {
    pub(crate) key: Key,
    pub(crate) value: T,
}

impl<T> Entry<T> {
    pub fn value(&self) -> &T {
        &self.value
    }
}

/// How many entries have a key below this one, when they are in the order of their keys: the place
/// of the first that has this key, or of where it would be.
pub(crate) fn below<T>(entries: &[Entry<T>], key: Key) -> usize {
    let mut low = 0;
    let mut high = entries.len();
    while low < high {
        let middle = low + (high - low) / 2;
        if entries[middle].key < key {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

#[derive(Clone, Debug)]
pub struct Table<T> {
    entries: Vec<Entry<T>>,
}

impl<T> Table<T> {
    pub const fn new() -> Table<T> {
        Table {
            entries: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn place(&self, key: Key) -> Option<usize> {
        let place = below(&self.entries, key);
        if place < self.entries.len() && self.entries[place].key == key {
            Some(place)
        } else {
            None
        }
    }

    pub fn get(&self, key: Key) -> Option<&T> {
        match self.place(key) {
            Some(place) => Some(&self.entries[place].value),
            None => None,
        }
    }

    pub fn get_mut(&mut self, key: Key) -> Option<&mut T> {
        match self.place(key) {
            Some(place) => Some(&mut self.entries[place].value),
            None => None,
        }
    }

    /// Puts the value at the key, and gives back the one that was there.
    pub fn insert(&mut self, key: Key, value: T) -> Option<T> {
        let place = below(&self.entries, key);
        let before = if place < self.entries.len() && self.entries[place].key == key {
            Some(self.entries.remove(place).value)
        } else {
            None
        };
        self.entries.insert(place, Entry { key, value });
        before
    }

    pub fn remove(&mut self, key: Key) -> Option<T> {
        match self.place(key) {
            Some(place) => Some(self.entries.remove(place).value),
            None => None,
        }
    }

    /// The entry at this place in the order of the keys, counted from 0.
    pub fn at(&self, place: usize) -> Option<&Entry<T>> {
        if place < self.entries.len() {
            Some(&self.entries[place])
        } else {
            None
        }
    }

    /// The last entry whose key is below this one, whether anything has this one or not.
    pub fn before(&self, key: Key) -> Option<&Entry<T>> {
        let place = below(&self.entries, key);
        if place == 0 {
            None
        } else {
            Some(&self.entries[place - 1])
        }
    }
}

impl<T> Default for Table<T> {
    fn default() -> Table<T> {
        Table::new()
    }
}
