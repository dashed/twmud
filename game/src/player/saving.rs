//! Saving those who play: `SaveChar`, and `do_save` and `save_what_was_given` in act.other.c.

use super::{Saved, ToWrite, account, standing};
use crate::calendar::Clock;
use crate::find::unseen::real_names;
use crate::rent::Rates;
use crate::save::{InFile, Installed};
use crate::session::{Account, Standing};
use crate::telling::{Stage, Telling};
use crate::world::live::{CharacterId, Given, Lodged, World};

/// `AUTO_RENT`: they were saved in the game, and not in an inn.
pub const IN_THE_GAME: i32 = -2;

pub trait Saving: Stage + Clock {
    /// This takes the place of their last save, for good. If it cannot, or that is not certain, the reason
    /// is in the log, and what a login would find now is the error.
    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile>;
}

/// Somebody is in their file as they are now.
#[derive(Debug, PartialEq, Eq)]
pub struct Kept {
    pub file: Installed,
    /// What the menu has to know of them.
    pub account: Account,
    /// What the lists of the gods have of them.
    pub standing: Standing,
}

/// They are saved as they are, to be found in this room the next time, for what a day there costs:
/// `SaveChar`. Whoever does something only if they are asks here, and says what they do for each [`InFile`]
/// if it is not certain. For all others there is [`save`].
pub fn keep(game: &mut impl Saving, who: CharacterId, room: i32) -> Result<Kept, InFile> {
    let world = game.world_mut();
    let rent = Rates::of(room).asks(world, who);
    world.is_asked_for(who, rent);
    writes(game, who, room)
}

/// Whoever has taken a room in an inn is saved in it, with what they have paid. Unless that is certain,
/// they have no room, and all as it was before.
pub(crate) fn keep_lodged(game: &mut impl Saving, lodged: Lodged) -> Option<Kept> {
    let who = lodged.who();
    let kept = here(game.world(), who).map(|room| writes(game, who, room));
    match kept {
        Some(Ok(kept)) => Some(kept),
        None | Some(Err(InFile::Last | InFile::This | InFile::Unknown)) => {
            game.world_mut().has_no_room(lodged);
            None
        }
    }
}

/// The number of the room where they are.
pub(crate) fn here(world: &World, who: CharacterId) -> Option<i32> {
    let room = world.room_of(who).and_then(|room| world.room(room))?;
    i32::try_from(room.number().0).ok()
}

/// What they are asked for has been said before.
fn writes(game: &mut impl Saving, who: CharacterId, room: i32) -> Result<Kept, InFile> {
    let now = game.now();
    let world = game.world_mut();
    let written = super::save(world, who, room, now.0);
    let Saved { save, .. } = written.map_err(|_| InFile::Last)?;
    let (account, standing) = (account(save.save()), standing(save.save()));
    let file = game.keeps(save)?;
    Ok(Kept {
        file,
        account,
        standing,
    })
}

/// Saves whoever has a save: `do_save`. Whoever `asks` for it reads whether they are for certain. They
/// play on, and any later save does it.
pub fn save(game: &mut impl Saving, who: CharacterId, asks: bool) {
    if !game.world().has_a_save(who) {
        return;
    }
    if asks {
        game.tell(who, "Saving.\n\r");
    }
    if keep(game, who, IN_THE_GAME).is_err() && asks {
        game.tell(who, "!!!SAVE FAILED!!!\n\r");
    }
}

/// Saves them where they are, as a bank does. Whoever cannot leave the game as they should comes back
/// there. False if it is not certain that they are saved.
pub fn save_here(game: &mut impl Saving, who: CharacterId) -> bool {
    here(game.world(), who).is_some_and(|room| keep(game, who, room).is_ok())
}

/// Who has something in a file of their own: a player, the guilds, or the letters of somebody.
pub(crate) trait Owner<G> {
    /// Their file is to have all that they have now. False unless that is certain.
    fn is_written(&self, game: &mut G) -> bool;

    /// Whether what they have is in that file.
    fn keeps_it(&self, game: &G) -> bool;

    /// For the log.
    fn name(&self, game: &G) -> Vec<u8>;
}

/// Whoever has no save loses nothing with it.
impl<G: Saving> Owner<G> for CharacterId {
    fn is_written(&self, game: &mut G) -> bool {
        !game.world().has_a_save(*self) || keep(game, *self, IN_THE_GAME).is_ok()
    }

    /// The save by a monster in which a god is, is that of the god.
    fn keeps_it(&self, game: &G) -> bool {
        game.world().has_a_save(*self) && !game.world().is_borrowed(*self)
    }

    fn name(&self, game: &G) -> Vec<u8> {
        real_names(game.world(), *self).to_vec()
    }
}

/// Whoever gets something could not be written, or that is not certain. The file of the other one still
/// has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NotWritten;

/// Something has gone from one to the other, and two files cannot change at the same time. So whoever
/// has it now is first, and unless that is certain the other file is left alone. Whenever the server
/// ends, one of the two files has it, or both. It is in both for longer only if the second one cannot be
/// written, and the log says so. Nobody else says who is first: spec/treasury.spock, spec/letters.spock.
pub(crate) fn write_both<G: Saving>(
    game: &mut G,
    from: &impl Owner<G>,
    to: &impl Owner<G>,
) -> Result<(), NotWritten> {
    if !to.is_written(game) {
        return Err(NotWritten);
    }
    if !from.is_written(game) && from.keeps_it(game) && to.keeps_it(game) {
        let (from, to) = (from.name(game), to.name(game));
        let words: [&[u8]; 5] = [
            b"In two files until ",
            &from,
            b" can be saved: what went to ",
            &to,
            b".",
        ];
        game.log(&words.concat());
    }
    Ok(())
}

/// Something has gone from hand to hand, and both are saved. If whoever has it now cannot be, the other
/// one still has it in their last save, until one of them is saved.
pub fn save_both(game: &mut impl Saving, given: Given) {
    let (from, to) = given.both();
    let _ = write_both(game, &from, &to);
}
