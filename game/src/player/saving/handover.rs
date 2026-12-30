//! Saved images for one gift. Preparing them changes neither player.
//! Only the two owners of ordinary saves and letters construct these.

use crate::last_corpse::Apart;
use crate::player::{ToWrite, away, leave};
use crate::save::{Digest, FileName};
use crate::world::live::{CharacterId, ItemId, World};

use super::Saving;

/// The answer about the recipient's file. A missing pair is distinct from a refusal.
#[must_use]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Written,
    /// The recipient could not be saved. Leave the giver's previous file alone.
    Refused,
    /// A later decision is required before either owner can save again.
    Recovering,
}

pub struct PlayerFile {
    pub who: CharacterId,
    pub name: FileName,
    pub bytes: Vec<u8>,
    save: Box<ToWrite>,
}

impl PlayerFile {
    fn new(world: &World, who: CharacterId, now: i64, post: Option<(ItemId, u32)>) -> Option<Self> {
        let save = leave::proposed(world, who, now, post)?;
        let (name, bytes) = save.for_delivery()?;
        Some(Self {
            who: world.who_is(who),
            name,
            bytes,
            save: Box::new(save),
        })
    }

    pub fn god(&self) -> bool {
        self.save.of_a_god()
    }

    /// Only after both files are in place, while the two names are reserved.
    pub fn list_after_delivery(&self, files: &mut impl away::Saves) {
        files.saved_equipment(&self.name, &self.save);
    }

    fn remembered(self, world: &mut World, now: i64) {
        world.is_asked_for(self.who, self.save.save().character.rent);
        let still_here = world.was_saved(self.who, now, |_| ());
        debug_assert!(still_here.is_some());
        let digest = Digest::of(&self.bytes);
        away::found(world, self.save.save(), Some(digest));
    }
}

pub enum To {
    Hand(PlayerFile),
    Letters {
        name: FileName,
        bytes: Vec<u8>,
        sender: CharacterId,
        item: ItemId,
    },
}

pub struct Pair {
    at: i64,
    from: PlayerFile,
    to: To,
}

impl Pair {
    pub(super) fn gift(game: &impl Saving, from: CharacterId, to: CharacterId) -> Option<Self> {
        let at = game.now().0;
        let recipient = PlayerFile::new(game.world(), to, at, None)?;
        let giver = PlayerFile::new(game.world(), from, at, None)?;
        if giver.name == recipient.name {
            return None;
        }
        Some(Self {
            at,
            from: giver,
            to: To::Hand(recipient),
        })
    }

    pub(crate) fn with_posted_item(
        game: &impl Saving,
        who: CharacterId,
        item: ItemId,
        price: u32,
        name: &FileName,
        letters: Vec<u8>,
    ) -> Option<Self> {
        let at = game.now().0;
        let from = PlayerFile::new(game.world(), who, at, Some((item, price)))?;
        if &from.name == name {
            return None;
        }
        Some(Self {
            at,
            from,
            to: To::Letters {
                name: name.clone(),
                bytes: letters,
                sender: who,
                item,
            },
        })
    }

    pub fn files(&self) -> (&PlayerFile, &To) {
        (&self.from, &self.to)
    }

    /// Both files are durable. Make the same decision in the world before
    /// either player can be saved again. This consumes the two images.
    pub fn record_delivery(self, world: &mut World, _: Apart) {
        match self.to {
            To::Hand(player) => player.remembered(world, self.at),
            To::Letters {
                name, sender, item, ..
            } => crate::mail::sent(world, sender, item, &name),
        }
        self.from.remembered(world, self.at);
    }
}
