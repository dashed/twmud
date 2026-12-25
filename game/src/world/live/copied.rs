//! Of which corpse there is a copy in a file, and whether that copy still counts.
//!
//! The copy has all that was in the corpse when it was made. As soon as anything of that is somewhere else,
//! it would be there twice after a crash. A thing changes its place only in
//! [`AllItems`](super::all_items::AllItems), so it is noted there, whoever has moved it and why.
//! [`last_corpse`](crate::last_corpse) has the file.

use super::{ItemId, World};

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
    pub(crate) fn is_copied(&mut self, corpse: ItemId) {
        self.things.is_copied(corpse);
    }

    /// Whether the copy has to go. Whoever asks takes it away, and nobody is told a second time.
    pub(crate) fn stale_copy(&mut self) -> Option<Stale> {
        self.things.stale_copy().then_some(Stale(()))
    }
}
