//! Things that people send each other: `mail.c`.
//!
//! Whoever is there gets it at once. If they are not, or cannot take it now, it waits for them in a
//! [file], with a letter that says who has sent it.
//!
//! # A thing is somewhere
//!
//! Whenever the server ends, a thing is on somebody, in their save, or in a letter, and never nowhere.
//! `spec/letters.spock` proves that for any number of people and things. It rests on the order in which
//! files change, and nobody chooses that order:
//!
//! - A [`Collection`] needs the exact save that received the letters. The server
//!   holds its name until recovery or a durable result. [`delete_all`] is separate,
//!   for somebody whose character was deleted.
//! - What goes from hand to hand is a [`Given`](crate::world::live::Given), and all that can be done with
//!   that is to save whoever has it now, and then the other one.
//!
//! What is in letters counts for the limits of the zones.

use std::fmt;
use std::sync::Arc;

use crate::channels::log::{Entry, Gods, Subject, all_gods_read, failure, logs, the_file_has};
use crate::find::unseen::real_names;
use crate::last_corpse::Apart;
use crate::newcomers::{self, Making};
use crate::player::away::Saves;
use crate::player::item::unpack;
use crate::player::saving::{IN_THE_GAME, Saving, keep, save};
use crate::save::{self, FileName};
use crate::telling::{Act, Line, Telling, To};
use crate::world::live::{CharacterId, ItemId, Place, World};
use crate::world::trust::GRUNT;

pub mod file;
mod sending;

use file::Letter;
pub use sending::sends;
pub(crate) use sending::sent;

/// Where the letters are, and the saves of those who are not in the game.
pub trait Letters: Saves {
    /// The bytes of the file with the letters for somebody, or none if there is no file.
    fn read(&mut self, to: &FileName) -> Result<Option<Vec<u8>>, Self::Error>;
    /// To put a new file in the place of the old one, which cannot have what is in the copy of the
    /// [last corpse](crate::last_corpse).
    fn disk(&mut self, to: &FileName, apart: Apart) -> Self::Disk<'_>;
    /// Takes a file away. If there is none, that is done.
    fn delete(&mut self, letters: Done) -> Result<(), Self::Error>;
}

impl<L: Letters> Letters for &mut L {
    fn read(&mut self, to: &FileName) -> Result<Option<Vec<u8>>, L::Error> {
        (**self).read(to)
    }

    fn disk(&mut self, to: &FileName, apart: Apart) -> L::Disk<'_> {
        (**self).disk(to, apart)
    }

    fn delete(&mut self, letters: Done) -> Result<(), L::Error> {
        (**self).delete(letters)
    }
}

/// The letters for somebody are done with, and their file goes. Nobody else can say so:
///
/// ```compile_fail,E0423
/// use game::mail::Done;
/// # let name = game::save::FileName::of(b"Ann").unwrap();
/// let done = Done(name);
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "their file has to go"]
pub struct Done(FileName);

impl Done {
    /// Whose letters they are.
    pub fn of(&self) -> &FileName {
        &self.0
    }
}

/// What this needs besides the world and its people.
pub trait Mailing: Saving + Making + crate::player::readings::Reports {
    fn letters(&mut self) -> impl Letters;
    /// Keep a receipt from the save until the letters have gone.
    fn hands_out_mail(&mut self, collection: Collection) -> Delivery;
}

/// Only receives has both the player and the items in hand.
pub struct Collection<'a> {
    who: CharacterId,
    to: FileName,
    waits: &'a Waiting,
    brought: &'a mut Vec<(Vec<u8>, Option<ItemId>)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[must_use]
pub enum Delivery {
    Waiting,
    HandedOver,
    Recovering,
}

impl<'a> Collection<'a> {
    /// Emergency saves visit the owner of the file, even in a shape.
    pub fn owner(&self, world: &World) -> CharacterId {
        world.who_is(self.who)
    }

    pub fn to(&self) -> &FileName {
        &self.to
    }

    /// The exact bytes read, also when a partial envelope follows.
    pub(crate) fn original(&self) -> Arc<[u8]> {
        self.waits.file.clone()
    }

    /// Unpack once, after reserving the save. Only the result can undo this.
    pub fn save(self, game: &mut impl Mailing) -> Receipt<'a> {
        *self.brought = brings(game, self.who, &self.to, self.waits);
        let installed = keep(game, self.who, IN_THE_GAME)
            .ok()
            .filter(|saved| saved.file.of() == &self.to)
            .map(|_| Done(self.to));
        Receipt {
            installed,
            brought: self.brought,
        }
    }
}

#[must_use]
pub struct Receipt<'a> {
    installed: Option<Done>,
    brought: &'a mut Vec<(Vec<u8>, Option<ItemId>)>,
}

impl Receipt<'_> {
    pub fn installed(&self) -> Option<&Done> {
        self.installed.as_ref()
    }

    /// The mailbox won. Restore the player before a crash can save them.
    pub fn take_back(self, world: &mut World) {
        for (_, item) in self.brought.drain(..) {
            if let Some(item) = item {
                let _ = world.remove_item(item);
            }
        }
    }
}

/// The original notice of a failed removal.
pub fn not_removed(game: &mut impl Telling, to: &FileName, why: &impl fmt::Display) {
    let line = format!(
        "ERROR - Unable to delete {}: {}",
        file_name(to),
        failure(why)
    );
    the_file_has(game, &line);
}

/// The file of these letters, as it also appears in the log.
pub fn file_name(to: &FileName) -> String {
    to.mail()
}

/// What waits for somebody.
#[derive(Default)]
struct Waiting {
    file: Arc<[u8]>,
    /// Length of the prefix containing complete letters.
    end: usize,
    count: usize,
    has_half: bool,
}

impl Waiting {
    fn whole(&self) -> &[u8] {
        &self.file[..self.end]
    }
}

/// Their file is damaged, and it is in the log. Nobody knows how many letters there are, and nobody
/// would find one that comes behind the damage.
struct Damaged;

fn waiting(game: &mut impl Mailing, to: &FileName, name: &[u8]) -> Result<Waiting, Damaged> {
    let read = game.letters().read(to);
    let file = match read {
        Ok(file) => file.unwrap_or_default(),
        Err(why) => {
            let name = to.as_str();
            the_file_has(
                game,
                &format!("MAIL - the letters for {name} cannot be read: {why}"),
            );
            return Err(Damaged);
        }
    };
    let Ok(found) = file::read(&file) else {
        let line = [b"MAIL - Invalid Magic Numero in ", name, b" file"].concat();
        logs(game, Entry::new(Subject::Errors, Gods::From(GRUNT), &line));
        return Err(Damaged);
    };
    Ok(Waiting {
        count: found.letters.len(),
        has_half: found.has_half,
        end: found.whole.len(),
        file: file.into(),
    })
}

fn log_half_a_letter(game: &mut impl Mailing, to: &FileName) {
    let name = to.as_str();
    the_file_has(
        game,
        &format!("MAIL - half a letter for {name} is taken away"),
    );
}

/// Whose letters those are that somebody asks for. A god in a monster asks for their own. None for a
/// monster, whatever it is called.
fn for_me(game: &mut impl Mailing, who: CharacterId) -> Option<(Waiting, FileName)> {
    let name = real_names(game.world(), who).to_vec();
    let to = FileName::of(&name)?;
    Some((waiting(game, &to, &name).ok()?, to))
}

/// Tells somebody how many letters wait for them: `do_mail_check`. If there are none, they read that only
/// if they have `asked`, and not when they come into the game.
pub fn checks(game: &mut impl Mailing, who: CharacterId, asked: bool) {
    match for_me(game, who).map_or(0, |(waiting, _)| waiting.count) {
        0 if asked => {
            game.tell(who, "Nope... nothing for you.  Try again tommorow :)\n\r");
        }
        0 => {}
        count => {
            let text = format!("$CRYou have {count} items waiting in storage.$CN\n\r");
            game.tell(who, Line::Colored(text.as_bytes()));
        }
    }
}

/// Somebody wants all that waits for them: `do_mail_receive`.
///
/// Only a confirmed refusal takes the items back. While the result is in
/// doubt neither the player's file nor their mailbox may be used again.
pub fn receives(game: &mut impl Mailing, who: CharacterId) {
    let waits = for_me(game, who);
    let Some((waits, to)) = waits.filter(|(waits, _)| waits.count > 0) else {
        return game.tell(who, "Sorry, I have nothing in storage for you.\n\r");
    };
    // No save has what a monster carries.
    if !game.world().character(who).is_some_and(|is| is.is_player()) {
        return game.tell(
            who,
            "The TWex delivery elf would not know you like this.\n\r",
        );
    }
    game.tell(
        who,
        "The TWex delivery elf falls from the sky, picks herself up\n\r\
         and looks at her list.  Seeing your name on her list, she smiles\n\r\
         and reaches into her Bag of Holding.\n\r",
    );
    let mut brought = Vec::new();
    let delivery = game.hands_out_mail(Collection {
        who,
        to: to.clone(),
        waits: &waits,
        brought: &mut brought,
    });
    if delivery == Delivery::Recovering {
        return;
    }
    if delivery == Delivery::Waiting {
        // Restore the old contents on a confirmed refusal.
        save(game, who, false);
        return game.tell(
            who,
            "But she cannot write down that you have got it, so she takes it all with\n\r\
             her again.  Please tell a god.\n\r",
        );
    }
    game.world_mut()
        .letters_count_no_more(to.as_str().as_bytes());
    if waits.has_half {
        log_half_a_letter(game, &to);
    }
    let dropped = hands_out(game, who, &brought);
    game.tell(
        who,
        "Seeing that her job is complete, she vanishes with a POP!\n\r",
    );
    let act = Act::new("$n just received a package.", who).hidden();
    game.act(&act, To::Room);
    if dropped {
        // They have less than was saved.
        save(game, who, false);
    }
}

/// What is in the letters comes into the world, to whoever it was sent to. With each is who sent it.
/// None if there is too much damage to say what it was.
fn brings(
    game: &mut impl Mailing,
    who: CharacterId,
    to: &FileName,
    waits: &Waiting,
) -> Vec<(Vec<u8>, Option<ItemId>)> {
    // It was read before.
    let letters = file::read(waits.whole()).unwrap_or_default().letters;
    let brought = letters.into_iter().map(|letter| {
        let item = match save::read_item(letter.item) {
            Ok((item, notes)) => {
                for note in notes {
                    log_damage(game, to, &letter, &note);
                }
                let mut parts = game.parts();
                let mut notices = Vec::new();
                let item = unpack(&item, &mut parts, Some(who), &mut notices);
                let made = newcomers::known_item(item, Place::Carried(who), &mut parts);
                for line in notices {
                    all_gods_read(game, &line);
                }
                made.ok()
            }
            Err(damage) => {
                log_damage(game, to, &letter, &damage);
                None
            }
        };
        (letter.from.to_vec(), item)
    });
    brought.collect()
}

fn log_damage(game: &mut impl Mailing, to: &FileName, letter: &Letter, what: &dyn fmt::Debug) {
    let text = format!(" for {}: {what:?}", to.as_str());
    let line = [b"MAIL - a damaged item from ", letter.from, text.as_bytes()];
    the_file_has(game, &line.concat());
}

/// They have it all already, and now they read what it is. One after the other, what they cannot carry
/// falls to the floor. Whether anything does.
fn hands_out(
    game: &mut impl Mailing,
    who: CharacterId,
    brought: &[(Vec<u8>, Option<ItemId>)],
) -> bool {
    let mut dropped = false;
    for (n, (from, item)) in brought.iter().enumerate() {
        let Some(item) = *item else {
            let name = real_names(game.world(), who);
            let line = [
                b"MAIL - a damaged item from ",
                &from[..],
                b" for ",
                name,
                b" is lost",
            ];
            the_file_has(game, &line.concat());
            let text = "Suddenly the elf frowns, realizes theres been a mistake and goes on.\n\r";
            game.tell(who, text);
            continue;
        };
        let name = short(game.world(), item);
        game.tell(
            who,
            &[b"She hands you ", &name[..], b" from ", from, b".\n\r"].concat(),
        );
        let later = brought[n + 1..].iter().filter_map(|(_, item)| *item);
        let room = game.world().room_of(who);
        if let Some(room) = room.filter(|_| has_too_much(game.world(), who, later)) {
            let text = "Hey... you can't carry that... here I'll put it on the floor for you.\n\r";
            game.tell(who, text);
            dropped |= game.world_mut().put(item, Place::Room(room)).is_ok();
        }
    }
    dropped
}

/// Whether somebody carries more than they can, without those that the elf has still to hand out.
fn has_too_much(world: &World, who: CharacterId, later: impl Iterator<Item = ItemId>) -> bool {
    let mut count = world.carried_count(who);
    let mut weight = world.carried_weight(who);
    for item in later {
        count -= 1;
        weight -= world.weight(item);
    }
    let most = (world.most_things(who), world.most_weight(who));
    count > most.0.unwrap_or_default() || weight > most.1.unwrap_or_default()
}

fn short(world: &World, item: ItemId) -> Vec<u8> {
    let is = world.item(item);
    is.map_or(Vec::new(), |is| is.short_description.as_bytes().to_vec())
}

/// Somebody is deleted, and all that waits for them goes with them, or whoever is the next with their
/// name would get it: `delete_mail`. Only [`player::away::delete`](crate::player::away::delete) asks
/// for this.
pub(crate) fn delete_all<L: Letters>(
    world: &mut World,
    letters: &mut L,
    to: &FileName,
) -> Result<(), L::Error> {
    letters.delete(Done(to.clone()))?;
    world.letters_count_no_more(to.as_str().as_bytes());
    Ok(())
}
