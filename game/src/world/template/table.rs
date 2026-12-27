//! The kinds of monsters and items, and how one is found by its number: `generate_indices` in
//! db.utility.c, `real_mobile` and `real_object`.

use std::sync::Arc;

use super::reader::{INDEX_LINE, Reader};
use super::report::{LoadError, Oddity, Problem, Record};

/// Something with a number in the files.
pub trait Numbered {
    type Number: Copy + Ord;

    fn number(&self) -> Self::Number;
}

/// All of a kind, in the order of their file.
#[derive(Clone, Debug, PartialEq)]
pub struct Table<T> {
    // Worlds share these read-only entries. Each world keeps its own counts and rolls.
    entries: Arc<[T]>,
}

impl<T> Default for Table<T> {
    fn default() -> Table<T> {
        Table {
            entries: Arc::default(),
        }
    }
}

impl<T: Numbered> Table<T> {
    #[cfg(kani)]
    pub(crate) fn for_proof(entries: Vec<T>) -> Self {
        Self::of(entries)
    }

    pub(super) fn of(entries: Vec<T>) -> Table<T> {
        Table {
            entries: entries.into(),
        }
    }

    /// Finds one by its number, as the C++ server does: it halves the table again and again. What
    /// is not in order in the file may not be found, and then it is nowhere in the game: a command
    /// that names it does nothing. The report of the loader names these.
    pub fn find(&self, number: T::Number) -> Option<&T> {
        self.place(number).map(|place| &self.entries[place])
    }

    /// Which entry it is, counted from 0.
    pub fn place(&self, number: T::Number) -> Option<usize> {
        let (mut bottom, mut top) = (0, self.entries.len());
        while bottom < top {
            let middle = (bottom + top - 1) / 2;
            let found = self.entries[middle].number();
            if found == number {
                return Some(middle);
            }
            if found > number {
                top = middle;
            } else {
                bottom = middle + 1;
            }
        }
        None
    }

    /// Those that cannot be found are among them.
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Reads a file in which each entry begins with a line `#` and its number.
    pub(super) fn load(
        file: &mut Reader,
        name: impl Fn(i32) -> (T::Number, Record),
        entry: impl Fn(&mut Reader, T::Number, &[u8]) -> Result<T, LoadError>,
    ) -> Result<Table<T>, LoadError> {
        let starts = starts(file, &name)?;
        let mut entries = Vec::with_capacity(starts.len());
        for (which, start) in starts.iter().enumerate() {
            let (number, record) = name(start.number);
            file.record = Some(record);
            file.go_to(start.at);
            entries.push(entry(file, number, &start.words)?);
            let next = starts.get(which + 1).map(|next| next.at);
            if next.is_some_and(|next| file.position() > next) {
                return Err(file.error(Problem::RunsIntoTheNext));
            }
        }
        let table = Table::of(entries);
        for (which, start) in starts.into_iter().enumerate() {
            let (number, record) = name(start.number);
            if table.place(number) != Some(which) {
                file.record = Some(record);
                file.go_to(start.at);
                file.note(Oddity::NeverFound);
            }
        }
        file.record = None;
        Ok(table)
    }
}

// From this number on, the server does not look at the name for its index.
const OMEGA: i32 = 99_999;

/// The number, the position after it, and the name that belongs to the index.
pub(super) struct Start {
    pub number: i32,
    pub at: usize,
    words: Vec<u8>,
}

pub(super) fn starts<N>(
    file: &mut Reader,
    name: impl Fn(i32) -> (N, Record),
) -> Result<Vec<Start>, LoadError> {
    let mut starts = Vec::new();
    while let Some(line) = file.next_line(INDEX_LINE) {
        if line[0] != b'#' {
            continue;
        }
        file.letter();
        file.record = None;
        let number = file.number("what is described here")?;
        file.record = Some(name(number).1);
        // What is of no kind has -1 in a save and in the game (`ItemNumber::NONE`), and the server
        // looks up no number below 0 in the shops.
        if number < 0 {
            return Err(file.error(Problem::Impossible("the number of a kind", number.into())));
        }
        let at = file.position();
        let words = if number < OMEGA {
            file.index_text()?
        } else {
            b"omega".to_vec()
        };
        starts.push(Start { number, at, words });
    }
    // Without a single kind of monster or item there is no world.
    if starts.is_empty() {
        return Err(file.error(Problem::Expected("a line with # and a number")));
    }
    // It has 16 bits for the place in the table.
    if starts.len() > i16::MAX as usize {
        return Err(file.error(Problem::Impossible(
            "the number of entries",
            starts.len() as i64,
        )));
    }
    Ok(starts)
}

impl<'a, T: Numbered> IntoIterator for &'a Table<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
