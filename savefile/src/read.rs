//! From the bytes of a file to a save.

use super::note::{At, Change, Damage, Note, Problem, Section};
use super::pass::{Part, Pass};
use super::{Header, LONGEST, MAGIC, Save, VERSION, write};

/// Reads what `read_player` in db.player.c reads, all of it, and says what of the file is not in the
/// save, in the order in which that was found. If that is nothing, [`write`] gives the same file
/// again, byte for byte.
///
/// Whatever the file is, this takes memory and time in proportion to its length.
pub fn read(file: &[u8]) -> Result<(Save, Vec<Note>), Damage> {
    let mut from = Reader::new(file);
    if file.len() > LONGEST {
        return Err(from.damage(Problem::TooLong));
    }
    let header = header(&mut from)?;
    let mut save = Save::default();
    let parts = in_order(parts(&mut from, &header, &mut save)?);
    let mut notes = from.notes;
    not_read(&parts, file.len(), &mut notes);
    if notes.is_empty() {
        unusual(file, &save, &parts, &mut notes);
    }
    Ok((save, notes))
}

/// Whatever else a file has that no server writes.
fn unusual(file: &[u8], save: &Save, parts: &[Stretch; 4], notes: &mut Vec<Note>) {
    let mut kept = 0;
    let mut length = 0;
    if let Ok(again) = write(save) {
        kept = same(&again, file);
        length = again.len();
    }
    if kept < file.len() || kept < length {
        let at = At::start(section_at(parts, kept), kept);
        let change = Change::Unusual;
        notes.push(Note { at, change });
    }
}

/// The header of a save that can be read: the other parts begin at 0 or after it.
pub(super) fn header(from: &mut Reader) -> Result<Header, Damage> {
    let mut header = Header::default();
    header.pass(from)?;
    if header.magic != MAGIC {
        return Err(in_header(0, "magic", Problem::NotASave));
    }
    if header.version != VERSION {
        return Err(in_header(1, "version", Problem::Version(header.version)));
    }
    begins(2, "character", header.character)?;
    begins(3, "items", header.items)?;
    begins(4, "aliases", header.aliases)?;
    Ok(header)
}

fn begins(before: usize, field: &'static str, offset: i32) -> Result<(), Damage> {
    if offset < 0 {
        return Err(in_header(before, field, Problem::BelowNone(offset)));
    }
    Ok(())
}

fn in_header(before: usize, field: &'static str, problem: Problem) -> Damage {
    let at = At::header(before, field);
    Damage { at, problem }
}

/// A part of the file, and from where to where it goes.
#[derive(Clone, Copy)]
pub(super) struct Stretch {
    pub(super) section: Section,
    pub(super) start: usize,
    pub(super) end: usize,
}

fn parts(from: &mut Reader, header: &Header, save: &mut Save) -> Result<[Stretch; 4], Damage> {
    let (character, items, aliases) = (header.character, header.items, header.aliases);
    let first = Stretch {
        section: Section::Header,
        start: 0,
        end: from.at.offset,
    };
    let character = from.section(Section::Character, character, &mut save.character)?;
    let items = from.section(Section::Items, items, &mut save.items)?;
    let aliases = from.section(Section::Aliases, aliases, &mut save.aliases)?;
    Ok([first, character, items, aliases])
}

/// By where they begin; two that begin at the same place stay as they are.
fn in_order(mut parts: [Stretch; 4]) -> [Stretch; 4] {
    let mut round = 0;
    while round < 3 {
        let mut n = 0;
        while n < 3 {
            if parts[n + 1].start < parts[n].start {
                parts.swap(n, n + 1);
            }
            n += 1;
        }
        round += 1;
    }
    parts
}

/// Says what none of the parts has read, which are in order.
fn not_read(parts: &[Stretch; 4], all: usize, notes: &mut Vec<Note>) {
    let mut end = 0;
    let mut n = 0;
    while n < 4 {
        let part = parts[n];
        gap(part.section, end, part.start, notes);
        if part.end > end {
            end = part.end;
        }
        n += 1;
    }
    gap(Section::Aliases, end, all, notes);
}

fn gap(section: Section, end: usize, start: usize, notes: &mut Vec<Note>) {
    if start > end {
        let at = At::start(section, end);
        let change = Change::NotRead { bytes: start - end };
        notes.push(Note { at, change });
    }
}

/// How many bytes are the same from the beginning.
fn same(one: &[u8], other: &[u8]) -> usize {
    let mut n = 0;
    while n < one.len() && n < other.len() && one[n] == other[n] {
        n += 1;
    }
    n
}

/// The last that begins there or before.
fn section_at(parts: &[Stretch; 4], offset: usize) -> Section {
    let mut section = Section::Header;
    let mut n = 0;
    while n < 4 {
        if parts[n].start <= offset {
            section = parts[n].section;
        }
        n += 1;
    }
    section
}

pub(super) struct Reader<'a> {
    file: &'a [u8],
    pub(super) at: At,
    pub(super) notes: Vec<Note>,
}

/// Where `length` bytes from `offset` on end, if a file of `all` bytes has them.
pub(super) fn end_of(offset: usize, length: usize, all: usize) -> Option<usize> {
    if offset <= all && length <= all - offset {
        Some(offset + length)
    } else {
        None
    }
}

impl<'a> Reader<'a> {
    pub(super) fn new(file: &'a [u8]) -> Reader<'a> {
        Reader {
            file,
            at: At::start(Section::Header, 0),
            notes: Vec::new(),
        }
    }

    pub(super) fn damage(&self, problem: Problem) -> Damage {
        Damage {
            at: self.at,
            problem,
        }
    }

    /// Reads a part of the save, which begins at `offset`, not below 0, and says from where to where
    /// it goes.
    pub(super) fn section(
        &mut self,
        section: Section,
        offset: i32,
        part: &mut impl Part,
    ) -> Result<Stretch, Damage> {
        let offset = offset as usize;
        self.at = At::start(section, offset);
        part.pass(self)?;
        Ok(Stretch {
            section,
            start: offset,
            end: self.at.offset,
        })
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
