//! Saving those who play: `SaveChar`, and `do_save` and `save_what_was_given` in act.other.c.

use super::{Saved, ToWrite, account, standing};
use crate::calendar::Clock;
use crate::channels::log::all_gods_read;
use crate::find::unseen::real_names;
use crate::rent::Rates;
use crate::save::{InFile, Installed};
use crate::session::{Account, Standing};
use crate::slot::Slot;
use crate::telling::{Stage, Telling};
use crate::world::live::money::CannotPay;
use crate::world::live::{CannotPut, CharacterId, Given, ItemId, Lodged, Place, World};

pub mod handover;
use handover::{Outcome, Pair};

/// `AUTO_RENT`: they were saved in the game, and not in an inn.
pub const IN_THE_GAME: i32 = -2;

pub trait Saving: Stage + Clock {
    /// An earlier callback has already left a file for recovery.
    fn transfer_pending(&self) -> bool {
        false
    }

    /// This takes the place of their last save, for good. If it cannot, or that is not certain, the reason
    /// is in the log, and what a login would find now is the error.
    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile>;

    /// Whether player-to-player deliveries use the atomic paired handover (`saves_together`)
    /// rather than separate C++-order writes.
    fn is_paired(&self) -> bool {
        false
    }

    /// None leaves the original recipient-first saves to the caller.
    /// Implementations without a durable decision need no extra image.
    fn saves_together(&mut self, _prepare: impl FnOnce(&Self) -> Option<Pair>) -> Option<Outcome>
    where
        Self: Sized,
    {
        None
    }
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
    fn giver(&self, _: &G) -> Option<CharacterId> {
        None
    }

    fn paired_with(&self, _: &mut G, _: CharacterId) -> Option<Outcome> {
        None
    }

    /// Their file is to have all that they have now. False unless that is certain.
    fn is_written(&self, game: &mut G) -> bool;

    /// Whether what they have is in that file.
    fn keeps_it(&self, game: &G) -> bool;

    /// For the log.
    fn name(&self, game: &G) -> Vec<u8>;
}

/// Whoever has no save loses nothing with it.
impl<G: Saving> Owner<G> for CharacterId {
    fn giver(&self, game: &G) -> Option<CharacterId> {
        self.keeps_it(game).then_some(*self)
    }

    fn paired_with(&self, game: &mut G, from: CharacterId) -> Option<Outcome> {
        if !self.keeps_it(game) {
            return None;
        }
        game.saves_together(|game| Pair::gift(game, from, *self))
    }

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

/// A recoverable pair either decides the delivery or leaves it for recovery.
/// A refused post leaves both owners as they were. For separate saves,
/// two files cannot change at the same time. So whoever
/// has it now is first, and unless that is certain the other file is left alone. Whenever the server
/// ends, one of the two files has it, or both. It is in both for longer only if the second one cannot be
/// written, and the log says so. Nobody else says who is first: spec/treasury.spock, spec/letters.spock.
pub(crate) fn write_both<G: Saving>(
    game: &mut G,
    from: &impl Owner<G>,
    to: &impl Owner<G>,
) -> Outcome {
    let pair = from
        .giver(game)
        .and_then(|giver| to.paired_with(game, giver));
    decided(pair, || {
        if !to.is_written(game) {
            return false;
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
            all_gods_read(game, &words.concat());
        }
        true
    })
}

/// Only an owner without a pair uses the two separate writes.
pub(super) fn decided(pair: Option<Outcome>, separate: impl FnOnce() -> bool) -> Outcome {
    match pair {
        Some(result) => result,
        None if separate() => Outcome::Written,
        None => Outcome::Refused,
    }
}

/// One tentative in-memory move inside [`Hands`], undone if its paired save is refused.
#[derive(Debug)]
enum Moved {
    Item {
        item: ItemId,
        from: CharacterId,
        slot: Option<Slot>,
    },
    Coins {
        from: CharacterId,
        to: CharacterId,
        coins: u32,
        made: bool,
    },
}

/// What goes from hand to hand in one go: see [`handing`], which alone has one.
///
/// ```compile_fail,E0451
/// let hands = game::player::saving::Hands { last: None, moved: Vec::new() };
/// ```
#[derive(Debug)]
pub struct Hands {
    /// What has gone last. Neither of the two is saved with it yet.
    last: Option<Given>,
    moved: Vec<Moved>,
}

/// Somebody hands things or gold to others. Whoever gets something is saved with it before anybody else
/// gets anything, or else at the end, and whoever gave it after them. So nobody can forget it with a gift
/// or with a letter that comes at once; `steal` of a player has to go this way too.
///
/// A shop does not: a keeper is in no save, and what a customer pays and what they get for it are in the one
/// file of the customer, which changes as a whole.
pub fn handing<S: Saving, T>(game: &mut S, does: impl FnOnce(&mut S, &mut Hands) -> T) -> T {
    handing_outcome(game, does).0
}

/// Runs [`handing`] and reports whether the final pending batch was written, refused (and rolled back),
/// or left for recovery.
pub(crate) fn handing_outcome<S: Saving, T>(
    game: &mut S,
    does: impl FnOnce(&mut S, &mut Hands) -> T,
) -> (T, Outcome) {
    let mut hands = Hands {
        last: None,
        moved: Vec::new(),
    };
    let done = does(game, &mut hands);
    let outcome = hands.flush(game);
    (done, outcome)
}

/// Why the next thing or payment never left the giver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotGive<E> {
    Recovering,
    Refused(E),
}

impl Hands {
    /// Whoever carries this has it no more, and the other one does.
    pub fn give(
        &mut self,
        game: &mut impl Saving,
        item: ItemId,
        to: CharacterId,
    ) -> Result<(), CannotGive<CannotPut>> {
        self.take_from(game, item, to, None)
    }

    /// Moves an item (optionally unequipped from `slot` first) to `to`, rolling it back to
    /// its original place if the paired save is refused before committing.
    pub(crate) fn take_from(
        &mut self,
        game: &mut impl Saving,
        item: ItemId,
        to: CharacterId,
        slot: Option<Slot>,
    ) -> Result<(), CannotGive<CannotPut>> {
        self.turn_to(game, to)?;
        if let Some(slot) = slot
            && let Some(owner) = game.world().holder(item)
        {
            game.world_mut().take_off(owner, &[slot]);
        }
        let from = match game.world().place(item) {
            Some(Place::Carried(from)) => Some(from),
            _ => None,
        };
        let given = match game.world_mut().give_item(item, to) {
            Ok(given) => given,
            Err(why) => {
                if let Some(slot) = slot
                    && let Some(owner) = game.world().holder(item)
                {
                    game.world_mut().undo_give_item(item, owner, Some(slot));
                }
                return Err(CannotGive::Refused(why));
            }
        };
        if let Some(from) = from {
            self.moved.push(Moved::Item { item, from, slot });
        }
        self.last = Some(given);
        Ok(())
    }

    /// The same for coins. If they are `made` for it, whoever gives them has as many as before. How much
    /// the other one may carry, whoever calls this asks before.
    pub fn pay(
        &mut self,
        game: &mut impl Saving,
        (from, to): (CharacterId, CharacterId),
        coins: u32,
        made: bool,
    ) -> Result<(), CannotGive<CannotPay>> {
        self.turn_to(game, to)?;
        let given = game
            .world_mut()
            .give_gold(from, to, coins, made)
            .map_err(CannotGive::Refused)?;
        self.moved.push(Moved::Coins {
            from,
            to,
            coins,
            made,
        });
        self.last = Some(given);
        Ok(())
    }

    /// Persists the current batch if any; rolls back every tentative move in the batch on refusal.
    pub(crate) fn flush(&mut self, game: &mut impl Saving) -> Outcome {
        let Some(last) = self.last.take() else {
            self.moved.clear();
            return Outcome::Written;
        };
        let outcome = save_both(game, Some(last));
        match outcome {
            Outcome::Written | Outcome::Recovering => self.moved.clear(),
            Outcome::Refused => self.rollback(game),
        }
        outcome
    }

    fn rollback(&mut self, game: &mut impl Saving) {
        let world = game.world_mut();
        for moved in self.moved.drain(..).rev() {
            match moved {
                Moved::Item { item, from, slot } => world.undo_give_item(item, from, slot),
                Moved::Coins {
                    from,
                    to,
                    coins,
                    made,
                } => world.undo_give_gold(from, to, coins, made),
            }
        }
    }

    /// A program can send away whoever got the last one, and the next one of that name gets the next.
    fn turn_to<E>(&mut self, game: &mut impl Saving, to: CharacterId) -> Result<(), CannotGive<E>> {
        if game.transfer_pending() {
            return Err(CannotGive::Recovering);
        }
        if self
            .last
            .as_ref()
            .is_some_and(|given| given.goes_to() != to)
            && self.flush(game) != Outcome::Written
        {
            return Err(CannotGive::Recovering);
        }
        Ok(())
    }
}

/// Write the last gift when the recipient changes and at the end.
/// Paired handovers refuse cleanly before touching disk (returning `Outcome::Refused`
/// so the caller rolls back the tentative in-memory move). Non-paired stores keep the
/// original separate-write fallback.
fn save_both(game: &mut impl Saving, last: Option<Given>) -> Outcome {
    may_continue(game.transfer_pending(), last, |given| {
        let (from, to) = given.both();
        write_hand(game, &from, &to)
    })
}

fn write_hand<G: Saving>(game: &mut G, from: &impl Owner<G>, to: &impl Owner<G>) -> Outcome {
    if let Some(result) = from
        .giver(game)
        .and_then(|giver| to.paired_with(game, giver))
    {
        return result;
    }
    if to.is_written(game) && !from.is_written(game) && from.keeps_it(game) && to.keeps_it(game) {
        let (from, to) = (from.name(game), to.name(game));
        let words: [&[u8]; 5] = [
            b"In two files until ",
            &from,
            b" can be saved: what went to ",
            &to,
            b".",
        ];
        all_gods_read(game, &words.concat());
    }
    Outcome::Written
}

/// A reservation prevents both the next write and the next transfer.
/// A refused write rolls back the batch and stops further transfers.
fn may_continue<T>(held: bool, last: Option<T>, write: impl FnOnce(T) -> Outcome) -> Outcome {
    if held {
        return Outcome::Recovering;
    }
    match last {
        Some(given) => write(given),
        None => Outcome::Written,
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn one_recipient_at_a_time() {
        let held: bool = kani::any();
        let another: bool = kani::any();
        let answer: u8 = kani::any();
        let mut called = false;
        let outcome = may_continue(held, another.then_some(()), |()| {
            called = true;
            match answer {
                0 => Outcome::Written,
                1 => Outcome::Refused,
                _ => Outcome::Recovering,
            }
        });
        let next = outcome == Outcome::Written;
        assert!(called == (another && !held));
        assert!(next == (!held && (!another || answer == 0)));
        assert!((outcome == Outcome::Refused) == (!held && another && answer == 1));
        assert!((outcome == Outcome::Recovering) == (held || (another && answer > 1)));
        kani::cover!(held && another && !called);
        kani::cover!(held && !another && !next);
        kani::cover!(called && answer == 0 && next);
        kani::cover!(called && answer == 1 && !next);
        kani::cover!(called && answer > 1 && !next);
        kani::cover!(!called && next);

        // Once the pair answers, neither owner can try a separate write.
        let pair = match answer {
            0 => None,
            1 => Some(Outcome::Written),
            2 => Some(Outcome::Refused),
            _ => Some(Outcome::Recovering),
        };
        let can_write: bool = kani::any();
        let mut separate = false;
        let result = decided(pair, || {
            separate = true;
            can_write
        });
        assert!(separate == (answer == 0));
        assert!((result == Outcome::Refused) == (answer == 2 || (answer == 0 && !can_write)));
        assert!((result == Outcome::Recovering) == (answer > 2));
        assert!((result == Outcome::Written) == (answer == 1 || (answer == 0 && can_write)));
        kani::cover!(answer == 0 && separate && can_write);
        kani::cover!(answer == 0 && separate && !can_write);
        kani::cover!(answer == 2 && !separate && can_write);
        kani::cover!(answer > 2 && !separate && can_write);
    }
}
