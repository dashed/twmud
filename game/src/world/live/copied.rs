//! Of which corpse there is a copy in a file, and whether that copy still counts.
//!
//! The copy has all that was in the corpse when it was made. As soon as anything of that is somewhere else,
//! it would be there twice after a crash. A thing changes its place only in
//! [`AllItems`](super::all_items::AllItems), so it is noted there, whoever has moved it and why.
//! [`last_corpse`](crate::last_corpse) has the file.

use std::collections::{BTreeMap, BTreeSet};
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
        name: crate::save::FileName,
        image: Arc<Snapshot>,
    },
    Owed {
        owner: CharacterId,
        source: Arc<Snapshot>,
        remaining: Option<Arc<Snapshot>>,
        name: crate::save::FileName,
        items: BTreeSet<ItemId>,
        coins: BTreeMap<ItemId, u32>,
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

    pub(crate) fn completed_copy(
        &mut self,
        replacement: Option<Arc<Snapshot>>,
        settled: Option<(CharacterId, &BTreeMap<ItemId, u32>)>,
    ) {
        if replacement.is_none() {
            self.copy_piles.clear();
        } else if let Some((owner, coins)) = settled {
            for (&pile, &amount) in coins {
                let empty = self.copy_piles.get_mut(&pile).is_some_and(|shares| {
                    if let Some(have) = shares.get_mut(&owner) {
                        *have = have.saturating_sub(amount);
                        if *have == 0 {
                            shares.remove(&owner);
                        }
                    }
                    shares.is_empty()
                });
                if empty {
                    self.copy_piles.remove(&pile);
                }
            }
        }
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
        self.copy_piles.clear();
        self.copy_image = Some(Arc::new(image));
        self.things.set_copied(Copied::Of(corpse));
    }

    /// Record coins gathered from a pile in a protected corpse copy.
    /// The pile item itself is gone, so its value is tracked per owner
    /// until each player's save debits their share from the corpse file.
    pub(super) fn gathered_from_copy(&mut self, pile: ItemId, who: CharacterId, coins: u32) {
        if coins == 0 || self.player_of(who).is_none() {
            return;
        }
        let tracked = self
            .copy_image
            .as_ref()
            .is_some_and(|copy| copy.protected && copy.ids.iter().skip(1).any(|&id| id == pile));
        if !tracked {
            return;
        }
        let owner = self.who_is(who);
        *self
            .copy_piles
            .entry(pile)
            .or_default()
            .entry(owner)
            .or_insert(0) += coins;
        self.copy_generation = Some(Arc::new(()));
    }

    /// Transfer pending corpse-pile shares to players who received a split share.
    /// Conservation holds across every save order: see `spec/saved_shares.spock`.
    pub(super) fn split_copy_shares(
        &mut self,
        who: CharacterId,
        recipients: &[CharacterId],
        share: u32,
    ) {
        if share == 0 || self.copy_piles.is_empty() || self.player_of(who).is_none() {
            return;
        }
        let from = self.who_is(who);
        let mut moved = false;
        for &recipient in recipients {
            if self.player_of(recipient).is_none() {
                continue;
            }
            let to = self.who_is(recipient);
            if to == from {
                continue;
            }
            let mut remaining = share;
            for shares in self.copy_piles.values_mut() {
                if remaining == 0 {
                    break;
                }
                let take = shares
                    .get(&from)
                    .copied()
                    .map_or(0, |have| remaining.min(have));
                if take == 0 {
                    continue;
                }
                if let Some(have) = shares.get_mut(&from) {
                    *have -= take;
                    if *have == 0 {
                        shares.remove(&from);
                    }
                }
                *shares.entry(to).or_insert(0) += take;
                remaining -= take;
                moved = true;
            }
        }
        if moved {
            self.copy_generation = Some(Arc::new(()));
        }
    }

    pub(crate) fn copy_pile_shares(&self, owner: CharacterId) -> BTreeMap<ItemId, u32> {
        let mut out = BTreeMap::new();
        for (&pile, shares) in &self.copy_piles {
            if let Some(&amount) = shares.get(&owner)
                && amount > 0
            {
                out.insert(pile, amount);
            }
        }
        out
    }

    pub(crate) fn has_unsettled_piles(&self) -> bool {
        self.copy_piles.values().any(|shares| {
            shares
                .iter()
                .any(|(&owner, &amount)| amount > 0 && self.character(owner).is_some())
        })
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
                self.copy_piles.clear();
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

    /// Keep at most one image per victim and only for a live corpse
    /// with all of its original items. A vanished handle cannot be reused.
    /// An isolated claim needs no serialized bytes, just the exact objects
    /// still in play and the name of the last confirmed save.
    fn isolate_missing(&mut self) {
        for index in 0..self.waiting_deaths.len() {
            let old = &self.waiting_deaths[index];
            let evidence = match &old.image {
                Some(image)
                    if self.character(old.who).is_some()
                        && image.ids.iter().all(|&item| self.item(item).is_some()) =>
                {
                    continue;
                }
                Some(image) => image.ids.iter().copied().collect(),
                None => old.disputed.clone(),
            };
            let live = evidence
                .into_iter()
                .filter(|&id| self.item(id).is_some())
                .collect();
            let entry = &mut self.waiting_deaths[index];
            entry.image = None;
            entry.disputed = live;
        }
    }

    pub(crate) fn death_needs_recovery(&mut self, name: &crate::save::FileName) -> bool {
        self.isolate_missing();
        self.waiting_deaths
            .iter()
            .any(|entry| entry.name.as_ref() == Some(name) && entry.image.is_none())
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
        self.isolate_missing();
        let name = self.name_of(owner).and_then(crate::save::FileName::of);
        let active =
            matches!(&self.copy_claim, Some(Claim::Death { owner: old, .. }) if *old == owner);
        let index = self
            .waiting_deaths
            .iter()
            .position(|old| old.who == owner || name.is_some() && old.name == name);
        let conflicts = image.as_ref().is_some_and(|copy| {
            self.waiting_deaths.iter().any(|entry| {
                copy.ids.iter().any(|item| {
                    entry.disputed.contains(item)
                        || entry
                            .image
                            .as_ref()
                            .is_some_and(|old| old.ids.contains(item))
                })
            })
        });
        if index.is_none() && !active && !conflicts && image.is_some() {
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

    /// Recheck the same victim, name, corpse and contents on every
    /// request. An isolated death has no image that a retry could use.
    fn ready_death(
        &self,
        who: CharacterId,
        name: &crate::save::FileName,
    ) -> Option<(usize, &Arc<Snapshot>)> {
        let slot = self
            .waiting_deaths
            .iter()
            .position(|old| old.image.is_some())?;
        let front = self.waiting_deaths.get(slot)?;
        let image = front.image.as_ref()?;
        (front.who == who && front.name.as_ref() == Some(name) && self.retains_all(image))
            .then_some((slot, image))
    }

    pub(crate) fn waiting_copy(
        &self,
        who: CharacterId,
        name: &crate::save::FileName,
    ) -> Option<Arc<Snapshot>> {
        self.ready_death(who, name).map(|(_, image)| image.clone())
    }

    pub(crate) fn resume_death(&mut self, who: CharacterId, name: &crate::save::FileName) -> bool {
        if self.copy_claim.is_some() {
            return false;
        }
        let Some((slot, image)) = self.ready_death(who, name) else {
            return false;
        };
        let image = image.clone();
        let _ = self.waiting_deaths.remove(slot);
        self.holds_copy(Claim::Death {
            owner: who,
            name: name.clone(),
            image,
        });
        true
    }
}
