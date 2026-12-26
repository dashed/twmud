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
//!
//! The server writes it before the corpse lies anywhere, so all that a copy has is in the corpse. One that
//! says anything else is damaged, and nothing of it is read: what lay beside the corpse could be taken
//! without anybody noticing that the copy has it too.

use std::fmt;

use super::items::{Holder, ItemIndex, Items};
use super::note::{At, Change, Damage, Note, Problem, Section};
use super::pass::{Part, Pass, fields, record, then};
use super::read::Reader;
use super::record::Item;
use super::text::LongText;
use super::write::{TooLong, Writer};
use super::{LONGEST, VERSION};

/// A corpse, and what was in it when somebody died. Nothing can be beside it:
///
/// ```compile_fail,E0451
/// use savefile::{Corpse, Items, LongText};
/// let (name, items) = (LongText::default(), Items::default());
/// let corpse = Corpse { room: 0, name, items };
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Corpse {
    /// The number of the room in which they died, or -1.
    pub room: i32,
    /// Whose it is.
    pub name: LongText,
    /// The corpse is the first of them, and in nothing. Each other one is in one before it.
    items: Items,
}

impl Corpse {
    /// None if there is no corpse, or something that is not in it.
    pub fn new(room: i32, name: LongText, items: Items) -> Option<Corpse> {
        let is_in_one = |(_, holder, _)| matches!(holder, Holder::In(_));
        let mut all = items.iter();
        let is_whole = matches!(all.next(), Some((_, Holder::Carried, _))) && all.all(is_in_one);
        is_whole.then_some(Corpse { room, name, items })
    }

    /// The corpse, which is in nothing, and then what is in it: each with the one that it is in, which comes
    /// before it.
    pub fn things(&self) -> impl Iterator<Item = (ItemIndex, Option<ItemIndex>, &Item)> {
        self.items.iter().map(|(index, holder, item)| {
            let around = match holder {
                Holder::In(around) => Some(around),
                Holder::Carried | Holder::Worn(_) => None,
            };
            (index, around, item)
        })
    }
}

/// Why nothing of a copy is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotWhole {
    Damaged(Damage),
    /// It could be read, but no server writes it like this.
    Odd(Note),
    /// It has no corpse, or something that is not in it.
    Beside,
}

impl From<Damage> for NotWhole {
    fn from(damage: Damage) -> NotWhole {
        NotWhole::Damaged(damage)
    }
}

impl fmt::Display for NotWhole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotWhole::Damaged(damage) => write!(f, "{damage}"),
            NotWhole::Odd(note) => write!(f, "{note}"),
            NotWhole::Beside => f.write_str("something in it is not in a corpse"),
        }
    }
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

/// Reads a copy of which [`write_corpse`] gives the same bytes again. Any other is damaged.
pub fn read_corpse(bytes: &[u8]) -> Result<Corpse, NotWhole> {
    let mut from = Reader::new(bytes);
    if bytes.len() > LONGEST {
        return Err(from.damage(Problem::TooLong).into());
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
        return Err(Damage { at, problem }.into());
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
    let corpse = Corpse::new(room, name, items).ok_or(NotWhole::Beside)?;
    if write_corpse(&corpse).as_deref() != Ok(bytes) {
        let at = At::start(Section::Items, 0);
        let change = Change::Unusual;
        notes.push(Note { at, change });
    }
    match notes.first() {
        Some(note) => Err(NotWhole::Odd(*note)),
        None => Ok(corpse),
    }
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
