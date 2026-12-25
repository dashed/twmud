//! What happens to the file of a player, and the world that has to know of it.
//!
//! What is in the save of somebody who is not in the world counts for the limits of the zones. So
//! nothing of `game` writes such a file or deletes it without the world: only a [`ToWrite`] has the
//! bytes for one, and [`player::save`](super::save), [`player::leave`](super::leave) and [`write`]
//! are all that make one. Whoever takes a file away has to have a [`ToDelete`], from [`delete`].

use rules::install::Disk;

use super::item;
use crate::mail::{self, Letters};
use crate::save::{FileName, Installed, Save, TooLong, Why, Writable};
use crate::session::{Change, Name};
use crate::world::live::World;

/// A save that is to take the place of the last one, and that the world has counted.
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
    /// Of somebody who plays on. What they have counts in the world, and not what is in the file.
    pub(super) fn of_who_plays(save: Writable) -> ToWrite {
        ToWrite(save)
    }

    /// Of somebody who is not in the world. From now on its items count.
    pub(super) fn of_who_is_away(world: &mut World, save: Writable) -> ToWrite {
        let is = save.save();
        let name = is.character.names.name.as_bytes();
        world.save_counts(name, item::numbers(&is.items));
        ToWrite(save)
    }

    pub fn save(&self) -> &Save {
        self.0.save()
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Result<Vec<u8>, TooLong> {
        self.0.to_bytes()
    }

    /// Puts it in the place of the player's last save. `files` has those of a name, and nobody else
    /// may have them at the same time.
    pub fn install<D: Disk>(
        self,
        files: impl FnOnce(&FileName) -> D,
    ) -> Result<Installed, NotInstalled<D::Error>> {
        match self.0.install(files) {
            Ok(installed) => Ok(installed),
            Err(why) => Err(NotInstalled {
                save: Box::new(self),
                why,
            }),
        }
    }
}

/// The save comes back, for another try. The last one is as it was, or, after
/// [`Step::Swap`](rules::install::Step::Swap), this one may be in its place already.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the save is only here"]
pub struct NotInstalled<E> {
    pub save: Box<ToWrite>,
    pub why: Why<E>,
}

/// Somebody is in the world, and what they have there counts, not their save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plays;

/// The save of somebody who is not in the world is written, as when a god changes a password or an
/// auction ends: `SaveUnplayedChar` in recept.c.
pub fn write(world: &mut World, save: Writable) -> Result<ToWrite, Plays> {
    let name = save.save().character.names.name.as_bytes();
    if world.find_player(&Name::saved(name.to_vec())).is_some() {
        return Err(Plays);
    }
    Ok(ToWrite::of_who_is_away(world, save))
}

/// What somebody at the menu has changed goes into their save, and nothing else does: `chpwd` of the
/// menu, and the text about themselves.
pub fn change(world: &mut World, mut save: Writable, change: Change<'_>) -> Result<ToWrite, Plays> {
    save.has_changed(change);
    write(world, save)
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

/// The save of a player is deleted: `DelChar` in recept.c. Its items count no more. Whoever plays
/// goes on with what they have.
///
/// Their letters go before. If they stayed, the next player of this name would get them. If they cannot
/// be deleted, the save stays as well.
pub fn delete<L: Letters>(
    world: &mut World,
    name: FileName,
    letters: &mut L,
) -> Result<ToDelete, L::Error> {
    mail::delete_all(world, letters, &name)?;
    world.save_counts_no_more(name.as_str().as_bytes());
    Ok(ToDelete(name))
}
