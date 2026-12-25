//! Saving those who play: `SaveChar`, and `do_save` and `save_what_was_given` in act.other.c.

use super::{Saved, ToWrite, account, standing};
use crate::calendar::Clock;
use crate::save::Installed;
use crate::session::{Account, Standing};
use crate::telling::{Stage, Telling};
use crate::world::live::{CharacterId, Given, STORE, World};

/// `AUTO_RENT`: they were saved in the game, and not in an inn.
pub const IN_THE_GAME: i32 = -2;

pub trait Saving: Stage + Clock {
    /// This takes the place of their last save, for good. If it cannot, that one stays, and the reason is
    /// in the log.
    fn keeps(&mut self, save: ToWrite) -> Option<Installed>;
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

/// They are saved as they are, to be found in this room the next time: `SaveChar`. None if they are
/// not, and then their last save is as it was.
pub fn keep(game: &mut impl Saving, who: CharacterId, room: i32) -> Option<Kept> {
    let now = game.now();
    let world = game.world_mut();
    world.is_asked_for(who, 0);
    let Saved { save, .. } = super::save(world, who, room, now.0).ok()?;
    let (account, standing) = (account(save.save()), standing(save.save()));
    let file = game.keeps(save)?;
    Some(Kept {
        file,
        account,
        standing,
    })
}

/// Saves whoever has a save: `do_save`. Whoever `asks` for it reads whether they are.
pub fn save(game: &mut impl Saving, who: CharacterId, asks: bool) -> Option<Installed> {
    if !has_a_save(game.world(), who) {
        return None;
    }
    if asks {
        game.tell(who, "Saving.\n\r");
    }
    let kept = keep(game, who, IN_THE_GAME);
    if kept.is_none() && asks {
        game.tell(who, "!!!SAVE FAILED!!!\n\r");
    }
    kept.map(|kept| kept.file)
}

/// Saves them where they are, as a bank does. Whoever cannot leave the game as they should comes back
/// there.
pub fn save_here(game: &mut impl Saving, who: CharacterId) -> Option<Installed> {
    let world = game.world();
    let room = world.room(world.room_of(who)?)?;
    let room = i32::try_from(room.number().0).ok()?;
    keep(game, who, room).map(|kept| kept.file)
}

/// Whether a save has what is in this body: that of a player, or one that somebody is in. Of a
/// monster that a god has borrowed it has nothing, but the god. A body in the [`STORE`] waits for who is
/// in another one, and is not saved.
fn has_a_save(world: &World, who: CharacterId) -> bool {
    let room = world.room_of(who).and_then(|room| world.room(room));
    let waits = room.is_some_and(|room| room.number() == STORE);
    world.player_in(who).is_some() && !waits
}

/// Something has gone from one to the other, and both are saved: whoever has it now is first. If they
/// cannot be, the other one is not saved either, and still has it in their last save. So whenever the
/// server ends, one of them has it.
pub fn save_both(game: &mut impl Saving, given: Given) {
    let (from, to) = given.both();
    if has_a_save(game.world(), to) && save(game, to, false).is_none() {
        return;
    }
    save(game, from, false);
}
