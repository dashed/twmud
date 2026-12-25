//! The copy of a player's corpse with all that was in it: `putcorpse` and `getcorpse` in db.player.c.
//!
//! | Part | What it has |
//! |---|---|
//! | count | how many items there are: the corpse, and all that is in it |
//! | version | that of the format |
//! | room | where its owner died |
//! | name | whose corpse it is |
//! | items | each as in a save: the corpse, which is in nothing, and then the others |
//!
//! So it has the [`Items`] of a save, but for the place of their count. A copy is made of that here when
//! it is read, and the other way round when it is written, and the rest is the reader and the writer of a
//! save.

use super::items::Items;
use super::note::{At, Change, Damage, Note, Problem, Section};
use super::pass::{Part, Pass, fields, record, then};
use super::read::Reader;
use super::text::LongText;
use super::write::{TooLong, Writer};
use super::{LONGEST, VERSION};

/// A corpse, and what was in it when somebody died.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Corpse {
    /// The number of the room in which they died, or -1.
    pub room: i32,
    /// Whose it is.
    pub name: LongText,
    /// The corpse is the first of them, and in nothing.
    pub items: Items,
}

record! {
    struct Heading {
        pub version: u16,
        pub room: i32,
        pub name: LongText,
    }
}

/// So many bytes has the number of the items.
const COUNT: usize = 2;

/// Reads a copy, and says what of the bytes is not in it. If that is nothing, [`write_corpse`] gives the
/// same bytes again.
pub fn read_corpse(bytes: &[u8]) -> Result<(Corpse, Vec<Note>), Damage> {
    let mut from = Reader::new(bytes);
    if bytes.len() > LONGEST {
        return Err(from.damage(Problem::TooLong));
    }
    from.next("count");
    let mut count = [0; COUNT];
    from.bytes(&mut count)?;
    let mut heading = Heading::default();
    heading.pass(&mut from)?;
    if i32::from(heading.version) != VERSION {
        let mut at = At::start(Section::Header, COUNT);
        at.field = "version";
        let problem = Problem::Version(heading.version.into());
        return Err(Damage { at, problem });
    }
    let mut notes = from.notes;

    let begin = from.at.offset;
    let mut file = bytes.to_vec();
    file[..begin].rotate_left(COUNT);
    let mut from = Reader::new(&file);
    from.at = At::start(Section::Items, begin - COUNT);
    let mut items = Items::default();
    items.pass(&mut from)?;
    notes.extend(from.notes);

    let Heading { room, name, .. } = heading;
    let corpse = Corpse { room, name, items };
    if notes.is_empty() && write_corpse(&corpse).as_deref() != Ok(bytes) {
        let at = At::start(Section::Items, 0);
        let change = Change::Unusual;
        notes.push(Note { at, change });
    }
    Ok((corpse, notes))
}

/// The bytes of the file.
pub fn write_corpse(corpse: &Corpse) -> Result<Vec<u8>, TooLong> {
    let Corpse { room, name, items } = corpse.clone();
    let mut heading = Heading {
        version: VERSION as u16,
        room,
        name,
    };
    let mut items = items;
    let mut to = Writer::default();
    heading.pass(&mut to)?;
    let end = to.file.len() + COUNT;
    items.pass(&mut to)?;
    to.file[..end].rotate_right(COUNT);
    Ok(to.file)
}
