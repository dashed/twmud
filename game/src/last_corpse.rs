//! The copy of the last corpse of a player, in case the server is killed: `savecorpse`, `loadcorpse` and
//! `corpse_has_changed` in db.player.c.
//!
//! Whoever dies is saved without what they had. That lies in their corpse, and a corpse is in the memory of
//! the server only. So a [file](Corpses) has a copy of it, and with the next start it lies again
//! [where its owner died](comes_back). There is one copy, of the last player who died.
//!
//! # Nothing comes back that somebody has
//!
//! The copy has all that was in the corpse. So it goes as soon as anything of that is somewhere else, and
//! before a file is written that could have it: a save, or a letter. `spec/last_corpse.spock` proves for any
//! number of corpses and things that no save has then what is in the copy, if nobody but the dead ever had it
//! in an older save. In the code it rests on this:
//!
//! - The world notes by itself that something has left the corpse, where each thing changes its place
//!   (`world::live::copied`). Nobody else has to think of it.
//! - Ordinary saves and letters require [`Apart`]. On an ordinary save
//!   cleanup is tried before validating the file name or encoding the bytes.
//!   The transfer owner checks the player and items for a paired write.
//!
//! ```compile_fail,E0061
//! use game::{player::away::Saves, save::FileName};
//! fn before_the_copy_is_gone<S: Saves>(files: &mut S, who: &FileName) {
//!     files.new_save(who);
//! }
//! ```
//! ```compile_fail,E0603
//! let apart = game::last_corpse::Apart(());
//! ```
//!
//! A store that coordinates corpse transfers defers publication until
//! both exact images are available. It keeps a stale file while a player
//! holds an item from it. All other stores use the original order.
//!
//! What the original order does not cover:
//!
//! - A kill between the copy and the first save of whoever died that works. Two files cannot change at the
//!   same time.
//! - A kill while the disk refuses to take a stale copy away. The log says so, and each save and letter tries
//!   again. They are written all the same: a disk like that may lose one thing twice, and not all that people
//!   have.
//! - What somebody gave to the dead or dropped for them, and is still in their own older save.

pub mod transfer;

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use rules::install::{Failed, Step, install};

use crate::mail::Mailing;
use crate::newcomers::{Parts, known_item};
use crate::player::away::Saves;
use crate::player::{NotPacked, item, pack};
use crate::random::Random;
use crate::save::{Corpse, Holder, Items, LongText, NotWhole, TooLong};
use crate::save::{read_corpse, write_corpse};
use crate::world::live::{CannotPut, CharacterId, Claim, ItemId, MORGUE, Place, Remains};
use crate::world::live::{Rent, RoomId, Snapshot, World};
use crate::world::number::RoomNumber;

/// Where the copy is.
pub trait Corpses: Saves {
    /// Only a disk with the paired recovery protocol can opt in.
    fn coordinated(&self) -> bool {
        false
    }
    /// The bytes of the copy, or none if there is none.
    fn corpse(&mut self) -> Result<Option<Vec<u8>>, Self::Error>;
    /// To put a new one in its place.
    fn new_corpse(&mut self) -> Self::Disk<'_>;
}

/// The writer can proceed separately. Removal may still fail.
/// A transfer in progress withholds this permission.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "a file is to be written"]
pub struct Apart(());

/// If anything has left the corpse of which there is a copy, the copy goes. If the disk refuses, whoever
/// writes the next file tries again.
pub fn settle(world: &mut World, files: &mut impl Saves) -> Option<Apart> {
    if transfer::protects(world) {
        return None;
    }
    if let Some(stale) = world.stale_copy() {
        let done = files.remove_corpse(&stale);
        world.has_tried(stale, done);
    }
    Some(Apart(()))
}

/// The same before a letter is written.
pub(crate) fn settle_for_a_letter(game: &mut impl Mailing) -> Option<Apart> {
    if transfer::protects(game.world_mut()) {
        return None;
    }
    if let Some(stale) = game.world_mut().stale_copy() {
        let done = game.letters().remove_corpse(&stale);
        game.world_mut().has_tried(stale, done);
    }
    Some(Apart(()))
}

/// The same as soon as something has left it, and before anybody writes: `corpse_has_changed`. The server
/// asks for this many times in a second, so what the disk has refused once waits for the next file.
pub fn settle_soon(world: &mut World, files: &mut impl Saves) {
    if !world.copy_was_refused() {
        let _ = settle(world, files);
    }
}

/// What an inn asks for a corpse in the copy. In the game nobody can rent with one, and what costs less
/// than nothing is in no file.
const RENT_IN_THE_COPY: i32 = 1;
/// For whoever died in no room.
const NOWHERE: i32 = -1;

/// The copy is still that of the last corpse, if there was one.
#[derive(Debug, PartialEq, Eq)]
pub enum NotKept<E> {
    /// A transfer already owns the copy.
    Pending,
    /// The corpse is gone already.
    Gone,
    Items(NotPacked),
    TooLong,
    Disk(Failed<E>),
}

impl<E> From<NotPacked> for NotKept<E> {
    fn from(why: NotPacked) -> NotKept<E> {
        NotKept::Items(why)
    }
}

impl<E> From<TooLong> for NotKept<E> {
    fn from(TooLong: TooLong) -> NotKept<E> {
        NotKept::TooLong
    }
}

/// Copy the last corpse. When both owners have live files, prepare
/// the corpse for publication with the save of the player who died.
///
/// It is an error, too, if only a loss of power can bring back the copy before: then the new one counts.
pub fn keep<F: Corpses>(
    world: &mut World,
    files: &mut F,
    who: Option<CharacterId>,
    corpse: ItemId,
    died_in: Option<RoomId>,
) -> Result<(), NotKept<F::Error>> {
    let protected = files.coordinated();
    let player = who.filter(|_| protected).map(|who| world.who_is(who));
    if player.is_none() {
        let _ = settle(world, files).ok_or(NotKept::Pending)?;
    }
    let prepared = copy_of(world, corpse, died_in).and_then(|(copy, ids)| {
        let bytes = write_corpse(&copy)?;
        Ok(Snapshot {
            bytes,
            ids,
            protected,
        })
    });
    if let Some(owner) = player {
        let Some(name) = world.name_of(owner).and_then(crate::save::FileName::of) else {
            world.defer_death(owner, corpse, None);
            return Err(NotKept::Pending);
        };
        let image = match prepared {
            Ok(image) => Arc::new(image),
            Err(why) => {
                world.defer_death(owner, corpse, None);
                return Err(why);
            }
        };
        let _ = transfer::retire_prior(world, files, Some((owner, &image)));
        if transfer::protects(world) {
            world.defer_death(owner, corpse, Some(image));
            return Err(NotKept::Pending);
        }
        world.holds_copy(Claim::Death { owner, name, image });
        return Ok(());
    }
    let Snapshot { bytes, ids, .. } = prepared?;
    let done = install(&mut files.new_corpse(), &bytes);
    let is_there = match &done {
        Ok(_) => true,
        Err(Failed { step, .. }) => match step {
            Step::Create | Step::Write | Step::Flush => false,
            // It may have changed its name all the same.
            Step::Swap => matches!(files.corpse(), Ok(Some(is)) if is == bytes),
            Step::FlushFolder => true,
        },
    };
    if is_there {
        world.is_copied(
            corpse,
            Snapshot {
                bytes,
                ids,
                protected,
            },
        );
    }
    done.map(drop).map_err(NotKept::Disk)
}

fn copy_of<E>(
    world: &World,
    corpse: ItemId,
    died_in: Option<RoomId>,
) -> Result<(Corpse, Vec<ItemId>), NotKept<E>> {
    let (mut saved, _) = item::to_save(world, corpse).ok_or(NotKept::Gone)?;
    saved.rent = RENT_IN_THE_COPY;
    let whose = world.item(corpse).and_then(|is| is.remains.as_ref());
    let name = whose.and_then(|of| of.name.as_ref());
    let name = name.map(|name| LongText::cut(name.as_bytes()).0);
    let room = died_in.and_then(|room| world.room(room));
    let mut items = Items::default();
    let index = items.add(Holder::Carried, saved);
    let index = index.map_err(NotPacked::Items)?;
    let inside = world.kept_in(Place::Inside(corpse));
    let mut ids = vec![corpse];
    ids.extend(inside.iter().filter(|one| one.is_kept).map(|one| one.item));
    // Of a text that is too long for a save the rest is lost, as in every other.
    pack(world, inside, |_| Holder::In(index), &mut items, &mut 0)?;
    let room = room.map_or(NOWHERE, |room| room.number().0 as i32);
    let corpse = Corpse::new(room, name.unwrap_or_default(), items).ok_or(NotKept::Gone)?;
    Ok((corpse, ids))
}

/// Why no corpse comes back.
#[derive(Debug, PartialEq, Eq)]
pub enum NotBack<E> {
    Disk(E),
    Damaged(NotWhole),
    /// Neither the room where they died is there, nor the morgue.
    NoPlace(CannotPut),
}

impl<E: fmt::Display> fmt::Display for NotBack<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotBack::Disk(why) => write!(f, "{why}"),
            NotBack::Damaged(why) => write!(f, "{why}"),
            NotBack::NoPlace(why) => write!(f, "there is no place for it: {why:?}"),
        }
    }
}

/// After a start, the corpse of the copy lies where its owner died, or in the morgue if that room is not
/// there any more, with all that was in it. Nobody can rent with it, and it does not rot any more. None if
/// there is no copy.
///
/// The copy stays, for the next crash. Of one that is damaged nothing comes.
pub fn comes_back<F: Corpses>(
    files: &mut F,
    parts: &mut Parts<'_, impl Random>,
    notices: &mut Vec<Vec<u8>>,
) -> Result<Option<ItemId>, NotBack<F::Error>> {
    let Some(bytes) = files.corpse().map_err(NotBack::Disk)? else {
        return Ok(None);
    };
    let copy = read_corpse(&bytes).map_err(NotBack::Damaged)?;
    let room = parts.world.find_room(RoomNumber(copy.room.into()));
    let room = room.or_else(|| parts.world.find_room(MORGUE));
    let floor = Place::Room(room.ok_or(NotBack::NoPlace(CannotPut::Gone))?);
    let mut came = BTreeMap::new();
    for (index, around, saved) in copy.things() {
        let mut item = item::unpack(saved, parts, None, notices);
        let place = match around {
            Some(around) => Place::Inside(came[&around]),
            None => {
                item.rent = Rent::NONE;
                item.remains = Some(Remains {
                    name: Some(copy.name.as_bytes().into()),
                    kind: None,
                    level: 0,
                });
                floor
            }
        };
        let item = known_item(item, place, parts).map_err(NotBack::NoPlace)?;
        came.insert(index, item);
    }
    let ids: Vec<_> = came.into_values().collect();
    let corpse = ids.first().copied();
    if let Some(corpse) = corpse {
        let protected = files.coordinated();
        parts.world.is_copied(
            corpse,
            Snapshot {
                bytes,
                ids,
                protected,
            },
        );
    }
    Ok(corpse)
}
