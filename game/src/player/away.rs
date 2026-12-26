//! What happens to the file of a player, and the world that has to know of it.
//!
//! What is in the save of somebody who is not in the world counts for the limits of the zones, so the
//! world keeps what each file has. It hears of that here only: nothing of `game` writes such a file but
//! [`ToWrite::install`], and nothing deletes one but [`delete`]. Whoever has the files has to be given
//! a [`ToWrite`] or a [`ToDelete`] for that, which nobody else can make.

use std::fmt;

use rules::install::{Disk, Failed, Step};

use super::item;
use crate::last_corpse::{Apart, settle};
use crate::mail::{self, Letters};
use crate::save::{FileName, InFile, Installed, Save, TooLong, Why, Writable};
use crate::session::{Change, Name};
use crate::world::live::{Known, Stale, World};

/// Where the saves of players are, one file for each name. Nobody else changes them at the same time.
pub trait Saves {
    type Error: fmt::Debug + fmt::Display + 'static;
    type Disk<'a>: Disk<Error = Self::Error>
    where
        Self: 'a;

    /// The bytes of the last save, or none if there is no file.
    fn save_of(&mut self, who: &FileName) -> Result<Option<Vec<u8>>, Self::Error>;
    /// To put a new one in its place, which cannot have what is in the copy of the last corpse.
    fn new_save(&mut self, who: &FileName, apart: Apart) -> Self::Disk<'_>;
    /// Takes it away, and what else there is of this player. If there is none, that is done.
    fn delete_save(&mut self, gone: ToDelete) -> Result<(), Self::Error>;
    /// Takes the copy of the [last corpse](crate::last_corpse) away, so that not even a loss of power brings
    /// it back. If that cannot be done, the log says so, and the game goes on.
    fn remove_corpse(&mut self, gone: &Stale) -> Result<(), Self::Error>;
}

impl<S: Saves> Saves for &mut S {
    type Error = S::Error;
    type Disk<'a>
        = S::Disk<'a>
    where
        Self: 'a;

    fn save_of(&mut self, who: &FileName) -> Result<Option<Vec<u8>>, S::Error> {
        (**self).save_of(who)
    }

    fn new_save(&mut self, who: &FileName, apart: Apart) -> S::Disk<'_> {
        (**self).new_save(who, apart)
    }

    fn delete_save(&mut self, gone: ToDelete) -> Result<(), S::Error> {
        (**self).delete_save(gone)
    }

    fn remove_corpse(&mut self, gone: &Stale) -> Result<(), S::Error> {
        (**self).remove_corpse(gone)
    }
}

/// A save that is to take the place of the last one. The world counts what is in it as soon as it is
/// there.
///
/// A [`Writable`] is not enough, as the world does not know of it:
///
/// ```compile_fail,E0624
/// # let save = game::save::read(&[]).unwrap().exact().unwrap();
/// let bytes = save.to_bytes();
/// ```
///
/// ```compile_fail,E0423
/// # let save = game::save::read(&[]).unwrap().exact().unwrap();
/// let save = game::player::ToWrite(save);
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "it has to go into their file"]
pub struct ToWrite(Writable);

impl ToWrite {
    pub(super) fn new(save: Writable) -> ToWrite {
        ToWrite(save)
    }

    pub fn save(&self) -> &Save {
        self.0.save()
    }

    /// The bytes of the file, for whoever only looks.
    pub fn to_bytes(&self) -> Result<Vec<u8>, TooLong> {
        self.0.to_bytes()
    }

    /// Puts it in the place of the player's last save. The world knows afterwards what the file has,
    /// whatever fails.
    pub fn install<S: Saves>(
        self,
        world: &mut World,
        files: &mut S,
    ) -> Result<Installed, NotInstalled<S::Error>> {
        let apart = settle(world, files);
        let (file, done) = match self.0.install(|name| files.new_save(name, apart)) {
            Ok(installed) => (InFile::This, Ok(installed)),
            Err(why) => (self.after(&why, files), Err(why)),
        };
        if file == InFile::This {
            found(world, self.save());
        }
        done.map_err(|why| NotInstalled {
            save: Box::new(self),
            why,
            file,
        })
    }

    /// What the file has after this has failed.
    fn after<S: Saves>(&self, why: &Why<S::Error>, files: &mut S) -> InFile {
        let Why::Disk(Failed { step, .. }) = why else {
            return InFile::Last;
        };
        match step {
            Step::Create | Step::Write | Step::Flush => InFile::Last,
            // It may have changed its name all the same.
            Step::Swap => {
                let name = FileName::of(self.save().character.names.name.as_bytes());
                match name.map(|name| files.save_of(&name)) {
                    Some(Ok(file)) if file == self.to_bytes().ok() => InFile::This,
                    Some(Ok(_)) => InFile::Last,
                    Some(Err(_)) | None => InFile::Unknown,
                }
            }
            Step::FlushFolder => InFile::This,
        }
    }
}

/// The save comes back, for another try.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the save is only here"]
pub struct NotInstalled<E> {
    pub save: Box<ToWrite>,
    pub why: Why<E>,
    pub file: InFile,
}

/// Their file has this. It was just read, or written.
pub(crate) fn found(world: &mut World, is: &Save) {
    let name = is.character.names.name.as_bytes();
    world.save_has(name, item::numbers(&is.items));
    world.save_says(is);
}

/// The server has read all saves, at its start or because a god wants it: `boot_players`. Nobody else is
/// known then. This says nothing of the things in them, which count when [`found`] says so.
pub fn everybody_is_known(world: &mut World, known: Known) {
    world.saves_say(known);
}

/// Somebody is in the world, and what they have there counts, not their save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plays;

/// The save of somebody who is not in the world is written, as when a god changes a password or an
/// auction ends: `SaveUnplayedChar` in recept.c.
pub fn write(world: &World, save: Writable) -> Result<ToWrite, Plays> {
    let name = save.save().character.names.name.as_bytes();
    if world.find_player(&Name::saved(name.to_vec())).is_some() {
        return Err(Plays);
    }
    Ok(ToWrite::new(save))
}

/// What somebody at the menu has changed goes into their save, and nothing else does: `chpwd` of the
/// menu, and the text about themselves.
pub fn change(world: &World, mut save: Writable, change: Change<'_>) -> Result<ToWrite, Plays> {
    save.has_changed(change);
    write(world, save)
}

/// Somebody brings them back from the dead while they are away: what their last death took is in their
/// save again. None if nothing is left of one.
pub(crate) fn undo_the_last_death(
    world: &World,
    mut save: Writable,
) -> Option<Result<ToWrite, Plays>> {
    save.undo_the_last_death().then(|| write(world, save))
}

/// The file of this player is to go. Nobody else can say so:
///
/// ```compile_fail,E0423
/// use game::player::away::ToDelete;
/// # let name = game::save::FileName::of(b"Ann").unwrap();
/// let gone = ToDelete(name);
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "their file has to go"]
pub struct ToDelete(FileName);

impl ToDelete {
    pub fn of(&self) -> &FileName {
        &self.0
    }
}

/// The file of this player is gone, and so they may leave the game without a save:
/// [`Leaver::Deleted`](crate::leaving::Leaver). Nobody else can say so:
///
/// ```compile_fail,E0423
/// use game::player::away::Deleted;
/// # let name = game::save::FileName::of(b"Ann").unwrap();
/// let gone = Deleted(name);
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Deleted(FileName);

impl Deleted {
    pub fn of(&self) -> &FileName {
        &self.0
    }
}

/// The save of a player is deleted: `DelChar` in recept.c. Its items count no more. Whoever plays has
/// to leave: the next save of theirs would bring them back.
///
/// Their letters go before. If they stayed, the next player of this name would get them. If they cannot
/// be deleted, the save stays as well. When something else of theirs cannot be, the save may be gone.
pub fn delete<L: Letters>(
    world: &mut World,
    name: &FileName,
    files: &mut L,
) -> Result<Deleted, L::Error> {
    mail::delete_all(world, files, name)?;
    let deleted = files.delete_save(ToDelete(name.clone()));
    if deleted.is_ok() || matches!(files.save_of(name), Ok(None)) {
        world.save_is_gone(name.as_str().as_bytes());
    }
    deleted.map(|()| Deleted(name.clone()))
}
