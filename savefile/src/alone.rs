//! An item without a character, as a letter has it: `putitem` and `getitem` in db.player.c.
//!
//! The version of the format is before it, and then it is as in a save, where it would be the first
//! one and carried.

use super::items::place;
use super::note::{At, Change, Damage, Note, Problem, Section};
use super::pass::{Part, Pass};
use super::read::Reader;
use super::write::{TooLong, Writer};
use super::{Holder, Item, Items, VERSION};

/// Reads an item, and says what of the bytes is not in it. If that is nothing, [`write_item`] gives
/// the same bytes again.
///
/// Where it was in the world means nothing, as nobody has it yet.
pub fn read_item(bytes: &[u8]) -> Result<(Item, Vec<Note>), Damage> {
    let mut from = Reader::new(bytes);
    from.at = At::start(Section::Items, 0);
    from.next("version");
    let at = from.here();
    let mut version = 0_u16;
    version.pass(&mut from)?;
    if i32::from(version) != VERSION {
        let problem = Problem::Version(version.into());
        return Err(Damage { at, problem });
    }
    let mut item = Item::default();
    item.pass_with(&mut Default::default(), &mut from)?;
    let mut notes = from.notes;
    if notes.is_empty() && write_item(&item).as_deref() != Ok(bytes) {
        let change = Change::Unusual;
        notes.push(Note { at, change });
    }
    Ok((item, notes))
}

/// The bytes of an item that nobody has. Its four texts are bounded, and a whole save can have a thousand
/// times as much, so there is always room.
pub fn write_item(item: &Item) -> Result<Vec<u8>, TooLong> {
    let mut item = item.clone();
    let mut first = Items::default();
    let index = first.add(Holder::Carried, Item::default());
    let mut place = place(Holder::Carried, index.map_err(|_| TooLong)?);
    let mut to = Writer::default();
    let mut version = VERSION as u16;
    version.pass(&mut to)?;
    item.pass_with(&mut place, &mut to)?;
    Ok(to.file)
}
