//! Saving those who play: `SaveChar`, and `do_save` and `save_what_was_given` in act.other.c.

use super::{Saved, ToWrite, account, standing};
use crate::calendar::Clock;
use crate::save::{InFile, Installed};
use crate::session::{Account, Standing};
use crate::telling::{Stage, Telling};
use crate::world::live::{CharacterId, Given};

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

/// They are saved as they are, to be found in this room the next time: `SaveChar`. Whoever does
/// something only if they are asks here, and says what they do for each [`InFile`] if it is not certain.
/// For all others there is [`save`].
pub fn keep(game: &mut impl Saving, who: CharacterId, room: i32) -> Result<Kept, InFile> {
    let now = game.now();
    let world = game.world_mut();
    world.is_asked_for(who, 0);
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
/// there.
pub fn save_here(game: &mut impl Saving, who: CharacterId) {
    let world = game.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    if let Some(room) = room.and_then(|room| i32::try_from(room.number().0).ok()) {
        // If they cannot be, their last save is as it was, and the next one may work.
        let _ = keep(game, who, room);
    }
}

/// Something has gone from one to the other, and both are saved: whoever has it now is first. Unless
/// that is certain, the other one is not saved, and still has it in their last save. So whenever the
/// server ends, one of them has it, or both.
pub fn save_both(game: &mut impl Saving, given: Given) {
    let (from, to) = given.both();
    if game.world().has_a_save(to) {
        match keep(game, to, IN_THE_GAME) {
            Ok(_) => {}
            Err(InFile::Last | InFile::This | InFile::Unknown) => return,
        }
    }
    save(game, from, false);
}
