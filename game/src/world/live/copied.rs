//! Of which corpse there is a copy in a file, and whether that copy still counts.
//!
//! The copy has all that was in the corpse when it was made. As soon as anything of that is somewhere else,
//! it would be there twice after a crash. A thing changes its place only in
//! [`AllItems`](super::all_items::AllItems), so it is noted there, whoever has moved it and why.
//! [`last_corpse`](crate::last_corpse) has the file.

use std::sync::Arc;

use super::{CharacterId, ItemId, World};

/// The file and the generation of every item in its original record order.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) bytes: Vec<u8>,
    pub(crate) ids: Vec<ItemId>,
    pub(crate) protected: bool,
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

#[derive(Debug)]
pub(crate) enum Claim {
    Death {
        owner: CharacterId,
        image: Arc<Snapshot>,
    },
    Owed {
        owner: CharacterId,
        source: Arc<Snapshot>,
        remaining: Option<Arc<Snapshot>>,
        name: crate::save::FileName,
        items: std::collections::BTreeSet<ItemId>,
    },
}

impl World {
    pub(crate) fn copy_generation(&self) -> Option<&Arc<()>> {
        self.copy_generation.as_ref()
    }

    pub(crate) fn copy_in_flight(&self) -> Option<&Claim> {
        self.copy_claim.as_ref()
    }

    pub(crate) fn holds_copy(&mut self, claim: Claim) {
        self.copy_generation = Some(Arc::new(()));
        self.copy_claim = Some(claim);
    }

    pub(crate) fn retains_all(&self, image: &Snapshot) -> bool {
        let Some(&corpse) = image.ids.first() else {
            return false;
        };
        if self.item(corpse).is_none() {
            return false;
        }
        let here: std::collections::BTreeSet<_> =
            self.with_all_inside(corpse).into_iter().collect();
        image.ids.iter().all(|one| here.contains(one))
    }

    pub(crate) fn completed_copy(&mut self, replacement: Option<Arc<Snapshot>>) {
        let status = match &replacement {
            Some(image) if self.retains_all(image) => Copied::Of(image.ids[0]),
            Some(_) => Copied::Stale,
            None => Copied::Nothing,
        };
        self.copy_generation = Some(Arc::new(()));
        self.copy_claim = None;
        self.copy_image = replacement;
        self.things.set_copied(status);
    }

    /// The file has a copy of this corpse now, and of nothing else.
    pub(crate) fn is_copied(&mut self, corpse: ItemId, image: Snapshot) {
        if image.protected {
            self.copy_generation = Some(Arc::new(()));
        }
        self.copy_image = Some(Arc::new(image));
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
                if self.copy_generation.is_some() {
                    self.copy_generation = Some(Arc::new(()));
                }
                self.copy_image = None;
                Copied::Nothing
            }
            Err(_) => Copied::Refused,
        });
    }
}

/// A later death can arrive before an earlier corpse is settled.
/// No file has changed at this point. Only a fresh save by the original
/// victim can advance a complete request. Conflicting requests by the
/// same victim keep their item handles until the next recovery.
#[derive(Debug)]
pub(super) struct Waiting {
    who: CharacterId,
    name: Option<crate::save::FileName>,
    image: Option<Arc<Snapshot>>,
    disputed: std::collections::BTreeSet<ItemId>,
}

impl World {
    pub(crate) fn death_waits(&self) -> bool {
        !self.waiting_deaths.is_empty()
    }

    pub(crate) fn has_unsettled_name(&self, name: &crate::save::FileName) -> bool {
        self.waiting_deaths
            .iter()
            .any(|entry| entry.name.as_ref() == Some(name))
    }

    /// The player may have loot from another player's unconfirmed death.
    /// Include the contents of every bag and use the exact body serialized.
    pub(crate) fn has_unsettled_item(&self, who: CharacterId) -> bool {
        let body = self.has_theirs(who);
        let held = |item: &ItemId| self.holder(*item) == Some(body);
        let carries = |image: &Snapshot| image.ids.iter().any(held);
        if matches!(&self.copy_claim, Some(Claim::Death { image, .. }) if carries(image)) {
            return true;
        }
        self.waiting_deaths.iter().any(|entry| {
            entry.image.as_deref().is_some_and(carries) || entry.disputed.iter().any(held)
        })
    }

    /// Keep one entry per victim. A second unresolved death cannot overwrite
    /// the first. Its contents are still visible to live looters.
    pub(crate) fn defer_death(
        &mut self,
        owner: CharacterId,
        root: ItemId,
        image: Option<Arc<Snapshot>>,
    ) {
        self.copy_generation = Some(Arc::new(()));
        let name = self.name_of(owner).and_then(crate::save::FileName::of);
        let active =
            matches!(&self.copy_claim, Some(Claim::Death { owner: old, .. }) if *old == owner);
        let index = self
            .waiting_deaths
            .iter()
            .position(|old| old.who == owner || name.is_some() && old.name == name);
        if index.is_none() && !active && image.is_some() {
            self.waiting_deaths.push_back(Waiting {
                who: owner,
                name,
                image,
                disputed: Default::default(),
            });
            return;
        }
        let mut disputed: std::collections::BTreeSet<_> =
            self.with_all_inside(root).into_iter().collect();
        if let Some(i) = index {
            let old = &self.waiting_deaths[i];
            disputed.extend(
                old.disputed
                    .iter()
                    .copied()
                    .filter(|id| self.item(*id).is_some()),
            );
            if let Some(prior) = &old.image {
                disputed.extend(
                    prior
                        .ids
                        .iter()
                        .copied()
                        .filter(|id| self.item(*id).is_some()),
                );
            }
            self.waiting_deaths[i].image = None;
            self.waiting_deaths[i].disputed = disputed;
        } else {
            self.waiting_deaths.push_back(Waiting {
                who: owner,
                name,
                image: None,
                disputed,
            });
        }
    }

    /// Only the earliest outstanding death may replace the old copy.
    /// A later death may supersede this one once this pair has completed.
    pub(crate) fn resume_death(&mut self, who: CharacterId, name: &crate::save::FileName) -> bool {
        let Some(front) = self.waiting_deaths.front() else {
            return false;
        };
        if self.copy_claim.is_some() || front.who != who || front.name.as_ref() != Some(name) {
            return false;
        }
        let Some(image) = front.image.clone() else {
            return false;
        };
        if !self.retains_all(&image) {
            return false;
        }
        self.waiting_deaths.pop_front();
        self.holds_copy(Claim::Death { owner: who, image });
        true
    }
}
