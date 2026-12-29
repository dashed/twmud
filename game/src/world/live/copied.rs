//! Of which corpse there is a copy in a file, and whether that copy still counts.
//!
//! The copy has all that was in the corpse when it was made. As soon as anything of that is somewhere else,
//! it would be there twice after a crash. A thing changes its place only in
//! [`AllItems`](super::all_items::AllItems), so it is noted there, whoever has moved it and why.
//! [`last_corpse`](crate::last_corpse) has the file.

use std::sync::Arc;

use super::{ItemId, World};

/// The file and the generation of every item in its original record order.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) bytes: Vec<u8>,
    pub(crate) ids: Vec<ItemId>,
}

/// The world after a start knows of no copy: `saved_corpse` in db.player.c.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Copied {
    /// There is no copy, or it has gone.
    #[default]
    Nothing,
    /// All that is in the copy is in this corpse, or in something in it.
    Of(ItemId),
    /// Something in the copy is somewhere else, and the copy is still there.
    Stale,
    /// So it is, and the disk has refused already to take it away.
    Refused,
}

/// The copy of the last corpse has to go. Only the world says so:
///
/// ```compile_fail,E0423
/// let gone = game::world::live::Stale(());
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "what is in the copy would be there twice"]
pub struct Stale(());

impl World {
    /// The file has a copy of this corpse now, and of nothing else.
    pub(crate) fn is_copied(&mut self, corpse: ItemId, ids: Vec<ItemId>, bytes: Vec<u8>) {
        self.copy_image = Some(Arc::new(Snapshot { ids, bytes }));
        self.things.set_copied(Copied::Of(corpse));
    }

    pub(crate) fn copy_image(&self) -> Option<&Arc<Snapshot>> {
        self.copy_image.as_ref()
    }

    /// Whether the copy has to go. So it is until [`has_tried`](World::has_tried) hears that it went.
    pub(crate) fn stale_copy(&self) -> Option<Stale> {
        let is_stale = matches!(self.things.copied(), Copied::Stale | Copied::Refused);
        is_stale.then_some(Stale(()))
    }

    /// Whether the disk has refused to take it away, and nobody has done it since.
    pub(crate) fn copy_was_refused(&self) -> bool {
        self.things.copied() == Copied::Refused
    }

    /// Whoever has asked for the stale copy has tried to take it away.
    pub(crate) fn has_tried<E>(&mut self, Stale(()): Stale, done: Result<(), E>) {
        self.things.set_copied(match done {
            Ok(()) => {
                self.copy_image = None;
                Copied::Nothing
            }
            Err(_) => Copied::Refused,
        });
    }
}
