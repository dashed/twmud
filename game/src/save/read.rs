//! From the bytes of a file to a save.

use std::ops::Range;

use super::note::{At, Change, Damage, Note, Problem, Section};
use super::pass::{Part, Pass};
use super::{Header, LONGEST, MAGIC, Save, VERSION, write};

/// A save as it was read, and what of the file is not in it.
#[derive(Debug, PartialEq)]
#[must_use = "the notes say what is lost if this save is written again"]
pub struct Reading {
    pub(super) save: Save,
    pub(super) notes: Vec<Note>,
}

impl Reading {
    pub fn save(&self) -> &Save {
        &self.save
    }

    /// In the order in which they were found.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Whether writing the save again gives the same file, byte for byte.
    pub fn is_exact(&self) -> bool {
        self.notes.is_empty()
    }
}

/// Reads what `read_player` in db.player.c reads, all of it.
///
/// Whatever the file is, this takes memory and time in proportion to its length.
pub fn read(file: &[u8]) -> Result<Reading, Damage> {
    let mut from = Reader::new(file);
    if file.len() > LONGEST {
        return Err(from.damage(Problem::TooLong));
    }
    let mut header = Header::default();
    header.pass(&mut from)?;
    let in_header = |field, problem| Damage {
        at: At::header(field),
        problem,
    };
    if header.magic != MAGIC {
        return Err(in_header("magic", Problem::NotASave));
    }
    if header.version != VERSION {
        return Err(in_header("version", Problem::Version(header.version)));
    }
    let offset = |field, offset| {
        usize::try_from(offset).map_err(|_| in_header(field, Problem::BelowNone(offset)))
    };
    let character = offset("character", header.character)?;
    let items = offset("items", header.items)?;
    let aliases = offset("aliases", header.aliases)?;

    let mut save = Save::default();
    let mut parts = [
        (Section::Header, 0..from.at.offset),
        from.section(Section::Character, character, &mut save.character)?,
        from.section(Section::Items, items, &mut save.items)?,
        from.section(Section::Aliases, aliases, &mut save.aliases)?,
    ];

    // What none of them has read.
    parts.sort_by_key(|(_, part)| part.start);
    let mut end = 0;
    for (section, start, stop) in parts
        .iter()
        .map(|(section, part)| (*section, part.start, part.end))
        .chain([(Section::Aliases, file.len(), file.len())])
    {
        if start > end {
            let mark = At::start(section, end);
            from.change(mark, Change::NotRead { bytes: start - end });
        }
        end = end.max(stop);
    }

    // Whatever else a file has that no server writes.
    let mut notes = from.notes;
    if notes.is_empty() {
        let again = write(&save).unwrap_or_default();
        if again != file {
            let same = again.iter().zip(file).take_while(|(a, b)| a == b).count();
            let part = parts.iter().rfind(|(_, part)| part.start <= same);
            let section = part.map_or(Section::Header, |(section, _)| *section);
            let at = At::start(section, same);
            let change = Change::Unusual;
            notes.push(Note { at, change });
        }
    }
    Ok(Reading { save, notes })
}

struct Reader<'a> {
    file: &'a [u8],
    at: At,
    notes: Vec<Note>,
}

/// Where `length` bytes from `offset` on end, if a file of `all` bytes has them.
pub(super) fn end_of(offset: usize, length: usize, all: usize) -> Option<usize> {
    offset.checked_add(length).filter(|end| *end <= all)
}

impl<'a> Reader<'a> {
    fn new(file: &'a [u8]) -> Reader<'a> {
        Reader {
            file,
            at: At::start(Section::Header, 0),
            notes: Vec::new(),
        }
    }

    fn damage(&self, problem: Problem) -> Damage {
        Damage {
            at: self.at,
            problem,
        }
    }

    /// Reads a part of the save, which begins at `offset`, and says from where to where it goes.
    fn section(
        &mut self,
        section: Section,
        offset: usize,
        part: &mut impl Part,
    ) -> Result<(Section, Range<usize>), Damage> {
        self.at = At::start(section, offset);
        part.pass(self)?;
        Ok((section, offset..self.at.offset))
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Damage> {
        let Some(end) = end_of(self.at.offset, length, self.file.len()) else {
            return Err(self.damage(Problem::Ends));
        };
        let taken = &self.file[self.at.offset..end];
        self.at.offset = end;
        Ok(taken)
    }
}

impl Pass for Reader<'_> {
    type Stop = Damage;
    type Mark = At;

    fn next(&mut self, field: &'static str) {
        self.at.field = field;
    }

    fn nth(&mut self, n: usize) {
        self.at.nth = Some(n);
    }

    fn bytes(&mut self, bytes: &mut [u8]) -> Result<(), Damage> {
        bytes.copy_from_slice(self.take(bytes.len())?);
        Ok(())
    }

    fn run(&mut self, length: usize, text: &mut Vec<u8>) -> Result<(), Damage> {
        *text = self.take(length)?.to_vec();
        Ok(())
    }

    fn here(&self) -> At {
        self.at
    }

    fn change(&mut self, mark: At, change: Change) {
        self.notes.push(Note { at: mark, change });
    }

    fn below_none(&mut self, mark: At, count: i32) -> Damage {
        Damage {
            at: mark,
            problem: Problem::BelowNone(count),
        }
    }
}
