//! A save can take only the instances it actually serialized. Keep the
//! original file order independently of the order in which the game
//! has since moved things between bags and people.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::player::ToWrite;
use crate::player::away::Saves;
use crate::save::{Corpse, Holder, Items, read_corpse, write_corpse};
use crate::save::{FileName, Route, Why};
use crate::session::Name;
use crate::world::code::{Code, ItemKind};
use crate::world::live::Claim;
use crate::world::live::money::Purse;
use crate::world::live::{CharacterId, ItemId, Place, Snapshot, World};

/// Every live player's save records its exact serialized instances and
/// holders. When a stale corpse exists, it also binds the corpse snapshot.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Packed {
    source: Option<Arc<Snapshot>>,
    who: CharacterId,
    items: Vec<(ItemId, Option<Holder<ItemId>>)>,
    pile_shares: BTreeMap<ItemId, u32>,
}

impl Packed {
    pub(crate) fn for_player(world: &World, who: CharacterId) -> Self {
        let source = world.stale_copy().and_then(|_| world.copy_image().cloned());
        let owner = world.who_is(who);
        let pile_shares = if source.as_ref().is_some_and(|copy| copy.protected) {
            world.copy_pile_shares(owner)
        } else {
            BTreeMap::new()
        };
        Self {
            source,
            who: owner,
            items: Vec::new(),
            pile_shares,
        }
    }

    pub(crate) fn source_protected(&self) -> bool {
        self.source.as_ref().is_some_and(|copy| copy.protected)
    }

    pub(crate) fn recorded(&mut self, item: ItemId) {
        self.items.push((item, None));
    }

    /// Only a player's own body and its shape can carry the same pack.
    /// Keep a worn slot or a container's identity across a change of body.
    fn held(world: &World, body: CharacterId, item: ItemId) -> Option<Holder<ItemId>> {
        match world.place(item)? {
            Place::Carried(who) if who == body => Some(Holder::Carried),
            Place::Worn(who, slot) if who == body => Some(Holder::Worn(slot)),
            Place::Inside(bag) => Some(Holder::In(bag)),
            _ => None,
        }
    }

    /// The waiting body's gear can change hands after the file has been
    /// prepared. Remember where each instance ended up before play resumes.
    pub(crate) fn after_save(&mut self, world: &World) {
        let body = world.has_theirs(self.who);
        for (item, place) in &mut self.items {
            *place = Self::held(world, body, *item);
        }
    }

    fn current(&self, world: &World, saved: &Items) -> Result<BTreeSet<ItemId>, Changed> {
        let body = world.has_theirs(self.who);
        let mut records = saved.iter();
        let mut all = BTreeSet::new();
        for &(item, place) in &self.items {
            if place.is_none() || Self::held(world, body, item) != place || !all.insert(item) {
                return Err(Changed);
            }
            let (_, _, written) = records.next().ok_or(Changed)?;
            let (now, _) = crate::player::item::to_save(world, item).ok_or(Changed)?;
            if &now != written {
                return Err(Changed);
            }
        }
        if records.next().is_some() {
            return Err(Changed);
        }
        Ok(all)
    }

    /// Revalidate complete kept instance membership, normalized holders on the
    /// serialized body, and serialized item fields. Sibling order may change
    /// (for instance after shape handback), while every instance must match.
    pub(crate) fn verify_live(
        &self,
        world: &World,
        saved: &Items,
    ) -> Result<BTreeSet<ItemId>, Changed> {
        let body = world.has_theirs(self.who);
        let now = world.to_write_down(body);
        let kept: BTreeSet<_> = now
            .iter()
            .filter(|one| one.is_kept)
            .map(|one| one.item)
            .collect();
        let all = self.current(world, saved)?;
        if kept != all {
            return Err(Changed);
        }
        Ok(all)
    }
}

/// A proposed pickup, still subject to the live authority check at install.
#[must_use]
pub struct Pickup {
    source: Arc<Snapshot>,
    who: CharacterId,
    selected: BTreeSet<ItemId>,
    coins: BTreeMap<ItemId, u32>,
    remaining: Option<Snapshot>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Changed;

impl Pickup {
    /// The expected source and the exact replacement. None removes
    /// the old copy only when all its saved contents were delivered.
    pub fn images(&self) -> (&[u8], Option<&[u8]>) {
        let remaining = self.remaining.as_ref().map(|one| one.bytes.as_slice());
        (&self.source.bytes, remaining)
    }

    /// A later save may have different numbers, but it cannot silently
    /// take more items, forget an item, or substitute another player.
    pub fn still_theirs(&self, world: &World, save: &ToWrite) -> bool {
        let Ok(Some((from, source, selected, coins))) = selection(world, save) else {
            return false;
        };
        self.matches_claim(from.who, source, &selected, &coins)
    }

    fn matches_claim(
        &self,
        owner: CharacterId,
        source: &Arc<Snapshot>,
        items: &BTreeSet<ItemId>,
        coins: &BTreeMap<ItemId, u32>,
    ) -> bool {
        owner == self.who
            && Arc::ptr_eq(source, &self.source)
            && *items == self.selected
            && *coins == self.coins
    }
}

type Taken<'a> = Option<(
    &'a Packed,
    &'a Arc<Snapshot>,
    BTreeSet<ItemId>,
    BTreeMap<ItemId, u32>,
)>;

fn selection<'a>(world: &World, save: &'a ToWrite) -> Result<Taken<'a>, Changed> {
    let Some(packed) = save.packed() else {
        return if world.stale_copy().is_some() {
            Err(Changed)
        } else {
            Ok(None)
        };
    };
    if world.stale_copy().is_none() {
        return Ok(None);
    }
    let copy = world.copy_image().ok_or(Changed)?;
    let source = packed.source.as_ref().ok_or(Changed)?;
    let name = Name::saved(save.save().character.names.name.as_bytes().to_vec());
    if !Arc::ptr_eq(source, copy) || world.find_player(&name) != Some(packed.who) {
        return Err(Changed);
    }
    let all = packed.verify_live(world, &save.save().items)?;
    let mut selected = BTreeSet::new();
    for &id in copy.ids.iter().skip(1) {
        if all.contains(&id) {
            selected.insert(id);
        }
    }
    let coins = world.copy_pile_shares(packed.who);
    if coins != packed.pile_shares {
        return Err(Changed);
    }
    if !coins.is_empty() {
        let body = world.has_theirs(packed.who);
        let live_gold = world.gold_in(Purse::Hand(body)).ok_or(Changed)?;
        if live_gold != i64::from(save.save().character.points.gold) {
            return Err(Changed);
        }
    }
    Ok((!selected.is_empty() || !coins.is_empty()).then_some((packed, source, selected, coins)))
}

/// Map one original index to the nearest surviving container for its
/// children. The parent precedes its children in a checked corpse. A bag
/// taken by one player can still have contents due to someone else.
fn keep_or_pass_on<I: Copy>(
    parent: Option<I>,
    taken: bool,
    nearest: impl FnOnce(I) -> Option<I>,
    keep: impl FnOnce(Option<I>) -> Result<I, Changed>,
) -> Result<I, Changed> {
    let Some(parent) = parent else {
        return keep(None);
    };
    let outer = nearest(parent).ok_or(Changed)?;
    if taken { Ok(outer) } else { keep(Some(outer)) }
}

/// Select the live player's share and preserve the item fields of
/// everything left. If a bag leaves, its contents move to the nearest
/// remaining container. Holder indices may therefore change.
pub fn pickup(world: &World, save: &ToWrite) -> Result<Option<Pickup>, Changed> {
    let Some((packed, source, selected, coins)) = selection(world, save)? else {
        return Ok(None);
    };
    let original = read_corpse(&source.bytes).map_err(|_| Changed)?;
    let mut parents = BTreeMap::new();
    let mut items = Items::default();
    let mut ids = Vec::new();
    let mut emptied_piles = 0usize;
    let mut matched_piles = 0usize;
    let mut recorded = source.ids.iter();
    for (index, around, item) in original.things() {
        let &id = recorded.next().ok_or(Changed)?;
        let (taken, replacement) = if let Some(&debit) = coins.get(&id) {
            matched_piles += 1;
            let debit = i32::try_from(debit).map_err(|_| Changed)?;
            if item.kind != ItemKind::Money.number() || item.values[0] < debit {
                return Err(Changed);
            }
            let left = item.values[0] - debit;
            if left == 0 {
                emptied_piles += 1;
                (true, None)
            } else {
                let mut updated = item.clone();
                updated.values[0] = left;
                (false, Some(updated))
            }
        } else {
            (selected.contains(&id), None)
        };
        let nearest = keep_or_pass_on(
            around,
            taken,
            |parent| parents.get(&parent).copied(),
            |outer| {
                let holder = outer.map_or(Holder::Carried, Holder::In);
                let saved = replacement.unwrap_or_else(|| item.clone());
                let kept = items.add(holder, saved).map_err(|_| Changed)?;
                ids.push(id);
                Ok(kept)
            },
        )?;
        parents.insert(index, nearest);
    }
    if recorded.next().is_some()
        || matched_piles != coins.len()
        || ids.len() + selected.len() + emptied_piles != source.ids.len()
    {
        return Err(Changed);
    }
    let remaining = if ids.len() == 1 {
        None
    } else {
        let rest = Corpse::new(original.room, original.name, items).ok_or(Changed)?;
        let bytes = write_corpse(&rest).map_err(|_| Changed)?;
        Some(Snapshot {
            bytes,
            ids,
            protected: true,
        })
    };
    Ok(Some(Pickup {
        source: source.clone(),
        who: packed.who,
        selected,
        coins,
        remaining,
    }))
}

/// Every prepared live save has the same owner and the same generation
/// at installation. A later corpse or publication invalidates that proof.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Writer {
    actor: CharacterId,
    at: Option<Arc<()>>,
    held_back: bool,
}

impl Writer {
    pub(crate) fn for_player(world: &World, who: CharacterId) -> Self {
        Self {
            actor: world.who_is(who),
            at: world.copy_generation().cloned(),
            held_back: world.has_unsettled_item(world.who_is(who)),
        }
    }

    fn current(&self, world: &World) -> bool {
        if self.held_back || world.has_unsettled_item(self.actor) {
            return false;
        }
        match (self.at.as_ref(), world.copy_generation()) {
            (None, None) => true,
            (Some(before), Some(now)) => Arc::ptr_eq(before, now),
            _ => false,
        }
    }
}

/// What a single ordinary player save also has to do.
pub enum Movement<'a> {
    Death(&'a [u8]),
    Pickup {
        previous: &'a [u8],
        remaining: Option<&'a [u8]>,
    },
    Continue,
}

/// Only an actual, revalidated player save can ask the backend for
/// publication. The backend cannot change either the owner or the bytes.
pub struct Request<'a> {
    who: CharacterId,
    name: &'a FileName,
    bytes: &'a [u8],
    movement: Movement<'a>,
}

impl Request<'_> {
    pub fn who(&self) -> CharacterId {
        self.who
    }

    pub fn image(&self) -> (&FileName, &[u8]) {
        (self.name, self.bytes)
    }

    pub fn movement(&self) -> &Movement<'_> {
        &self.movement
    }
}

#[must_use]
pub enum ResultOf<E> {
    Unsupported,
    Settled,
    Owed,
    Previous(E),
    Interrupted(E),
}

/// Keep the key even when the actor disappears before either file
/// has been opened. A replacement character cannot resume that claim.
fn reserved(world: &World) -> Option<(CharacterId, &FileName)> {
    match world.copy_in_flight()? {
        Claim::Death { owner, name, .. } | Claim::Owed { owner, name, .. } => Some((*owner, name)),
    }
}

pub fn deferred(world: &World, name: &FileName) -> bool {
    world.has_unsettled_name(name) || reserved(world).is_some_and(|(_, held)| held == name)
}

/// Whether a coordinated corpse death or pickup is still unsettled in memory.
pub fn has_pending(world: &World) -> bool {
    protects(world)
}

pub(super) fn protects(world: &World) -> bool {
    world.death_waits() || prior_unsettled(world)
}

fn prior_unsettled(world: &World) -> bool {
    if world.copy_in_flight().is_some() {
        return true;
    }
    let Some(copy) = world.copy_image() else {
        return false;
    };
    if !copy.protected || world.stale_copy().is_none() {
        return false;
    }
    if world.has_unsettled_piles() {
        return true;
    }
    // A thing in a bag is held by whoever holds the outermost bag.
    // Leaving an item on the floor still has the old consequence.
    copy.ids.iter().skip(1).any(|&item| {
        world
            .holder(item)
            .is_some_and(|who| world.player_of(who).is_some())
    })
}

type Prepared<'a, S> = Result<Route<<S as Saves>::Disk<'a>>, Why<<S as Saves>::Error>>;

/// Revalidate save authority, live pack identity and corpse transfer
/// generation before any file or corpse side effect. Only the proposed
/// image gets one chance to use that decision. Both the world and the
/// file owner stay borrowed in the meantime.
pub(crate) fn prepare<'a, S: Saves>(
    world: &'a mut World,
    files: &'a mut S,
    save: &'a ToWrite,
) -> impl FnOnce(&FileName, &[u8]) -> Prepared<'a, S> {
    move |name, bytes| {
        if !save.is_current(world, files, name)
            || save.writer().is_some_and(|writer| !writer.current(world))
            // With no transfer to protect a dropped item, an earlier pack
            // must not reach an ordinary save. A refused unlink can leave
            // the file generation unchanged.
            || (save.packed().is_some_and(Packed::source_protected)
                && !protects(world)
                && !matches!(selection(world, save), Ok(None)))
        {
            return Err(Why::Pending);
        }
        match super::settle(world, files) {
            Some(apart) => Ok(Route::Ordinary(files.new_save(name, apart))),
            None => install(world, files, save, name, bytes),
        }
    }
}

fn install<'a, S: Saves>(
    world: &mut World,
    files: &'a mut S,
    save: &ToWrite,
    name: &FileName,
    bytes: &[u8],
) -> Prepared<'a, S> {
    let current = world.find_player(&Name::saved(
        save.save().character.names.name.as_bytes().to_vec(),
    ));
    let actor = save.writer().map(|one| one.actor);
    if actor != current
        || reserved(world).is_some_and(|(owner, held)| (held == name) != (actor == Some(owner)))
    {
        return Err(Why::Pending);
    }
    if world.has_unsettled_name(name) {
        if world.death_needs_recovery(name) {
            return Err(Why::DeathNeedsRecovery);
        }
        let who = actor.ok_or(Why::Pending)?;
        // Retry the same cleanup offered when the corpse was laid out.
        // Only the original claimant's own corpse can stand for their pack.
        if matches!(world.copy_in_flight(), Some(Claim::Owed { .. })) {
            let image = world.waiting_copy(who, name).ok_or(Why::Pending)?;
            match retire_prior(world, files, Some((who, &image))) {
                Readiness::Clear => {}
                Readiness::Due | Readiness::Changed => return Err(Why::Pending),
                Readiness::Failed(why) => return Err(Why::Interrupted(why)),
            }
        }
        if prior_unsettled(world) || !world.resume_death(who, name) {
            return Err(Why::Pending);
        }
    }
    let Some(who) = actor else {
        // An offline edit cannot contain live handles. Held names are
        // still refused by the file owner before opening an ordinary save.
        return Ok(Route::Ordinary(files.new_save(name, super::Apart(()))));
    };

    let pending = world.copy_in_flight();
    if let Some(Claim::Death { owner, image, .. }) = pending
        && *owner == who
    {
        if !world.retains_all(image) {
            return Err(Why::Pending);
        }
        let order = Request {
            who,
            name,
            bytes,
            movement: Movement::Death(&image.bytes),
        };
        return match files.write_corpse_transfer(order) {
            ResultOf::Settled => {
                let image = image.clone();
                world.completed_copy(Some(image), None);
                Ok(Route::written_together(name))
            }
            ResultOf::Previous(why) => Err(Why::Refused(why)),
            ResultOf::Interrupted(why) => Err(Why::Interrupted(why)),
            ResultOf::Unsupported | ResultOf::Owed => Err(Why::Pending),
        };
    }

    if let Some(Claim::Death { image, .. }) = pending
        && !world.retains_all(image)
    {
        return Err(Why::Pending);
    }
    let next = if world.copy_image().is_some() && world.stale_copy().is_some() {
        pickup(world, save).map_err(|_| Why::Pending)?
    } else {
        None
    };
    let continuing = match pending {
        Some(Claim::Owed {
            owner,
            source,
            items,
            coins,
            name: held,
            ..
        }) if *owner == who => {
            if held != name {
                return Err(Why::Pending);
            }
            let taking = next.as_ref().ok_or(Why::Pending)?;
            if !taking.matches_claim(*owner, source, items, coins) {
                return Err(Why::Pending);
            }
            true
        }
        Some(_) if next.is_some() => return Err(Why::Pending),
        _ => false,
    };
    let Some(taking) = next else {
        // An unrelated player cannot retire this generation.
        return Ok(Route::Ordinary(files.new_save(name, super::Apart(()))));
    };
    let movement = if continuing {
        Movement::Continue
    } else {
        let (previous, remaining) = taking.images();
        Movement::Pickup {
            previous,
            remaining,
        }
    };
    let order = Request {
        who,
        name,
        bytes,
        movement,
    };
    match files.write_corpse_transfer(order) {
        ResultOf::Unsupported => return Err(Why::Pending),
        ResultOf::Settled => {
            world.completed_copy(taking.remaining.map(Arc::new), Some((who, &taking.coins)))
        }
        ResultOf::Owed => world.holds_copy(Claim::Owed {
            owner: who,
            source: taking.source,
            remaining: taking.remaining.map(Arc::new),
            name: name.clone(),
            items: taking.selected,
            coins: taking.coins,
        }),
        ResultOf::Previous(why) => return Err(Why::Refused(why)),
        ResultOf::Interrupted(why) => return Err(Why::Interrupted(why)),
    }
    Ok(Route::written_together(name))
}

/// Permission to retry the source side only. No replacement player
/// bytes, command or unrelated recipient can be attached.
pub struct Cleanup {
    who: CharacterId,
    name: FileName,
}

impl Cleanup {
    pub fn who(&self) -> CharacterId {
        self.who
    }

    pub fn name(&self) -> &FileName {
        &self.name
    }
}

#[must_use]
#[derive(Debug, PartialEq, Eq)]
pub enum Readiness<E> {
    Clear,
    Due,
    Changed,
    Failed(E),
}

/// Only the exact file already published can prompt a cleanup on read.
/// The caller still checks the name after this attempt.
pub(crate) fn before_read<S: Saves>(
    world: &mut World,
    files: &mut S,
    name: &FileName,
) -> Result<(), S::Error> {
    if matches!(world.copy_in_flight(), Some(Claim::Owed { name: held, .. }) if held == name)
        && let Readiness::Failed(why) = retire(world, files)
    {
        return Err(why);
    }
    Ok(())
}

/// Try only at a boundary that requires a free writer. Preserve
/// ordinary delayed retries between commands. This never renews a save.
pub fn retire<S: Saves>(world: &mut World, files: &mut S) -> Readiness<S::Error> {
    retire_prior(world, files, None)
}

/// When a claimant dies, the items have already left their pack.
/// Only the same player and the exact laid-out corpse can account for them.
pub(super) fn retire_prior<S: Saves>(
    world: &mut World,
    files: &mut S,
    death: Option<(CharacterId, &Snapshot)>,
) -> Readiness<S::Error> {
    let Some(claim) = world.copy_in_flight() else {
        return Readiness::Clear;
    };
    let Claim::Owed {
        owner,
        name,
        items,
        coins,
        source,
        remaining,
    } = claim
    else {
        return Readiness::Changed;
    };
    let present = world.character(*owner).is_some();
    let used = Name::saved(name.as_str().as_bytes().to_vec());
    if world.find_player(&used) != present.then_some(*owner)
        || (present && world.name_of(*owner).and_then(FileName::of).as_ref() != Some(name))
    {
        return Readiness::Changed;
    }
    let laid = death
        .filter(|(who, copy)| who == owner && present && world.retains_all(copy))
        .map(|(_, copy)| copy.ids.iter().copied().collect::<BTreeSet<_>>());
    let retained = |&item| {
        if present {
            world.holder(item) == Some(world.has_theirs(*owner))
                || laid.as_ref().is_some_and(|ids| ids.contains(&item))
        } else {
            // After a successful logout only the installed image has it.
            world.item(item).is_none()
        }
    };
    if !items.iter().all(retained)
        || world
            .copy_image()
            .is_none_or(|copy| !Arc::ptr_eq(copy, source))
    {
        return Readiness::Changed;
    }
    let request = Cleanup {
        who: *owner,
        name: name.clone(),
    };
    let ready = files.retire_corpse_transfer(request);
    if matches!(&ready, Readiness::Clear) {
        let owner = *owner;
        let coins = coins.clone();
        let remaining = remaining.clone();
        world.completed_copy(remaining, Some((owner, &coins)));
    }
    ready
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// One step for any parent mapping. Repeated skips pass the same
    /// nearest ancestor on, even when its index changed on output.
    #[kani::proof]
    fn a_missing_bag_passes_its_parent_to_its_children() {
        let parent: Option<u16> = kani::any();
        let nearest: Option<u16> = kani::any();
        let output: Option<u16> = kani::any();
        let taken: bool = kani::any();
        let mut asked = None;
        let mut wrote = None;
        let next = keep_or_pass_on(
            parent,
            taken,
            |old| {
                asked = Some(old);
                nearest
            },
            |holder| {
                wrote = Some(holder);
                output.ok_or(Changed)
            },
        );
        assert!(asked == parent);
        let missing = parent.is_some() && nearest.is_none();
        let skip = parent.is_some() && taken;
        let emits = !missing && !skip;
        let holder = parent.and(nearest);
        assert!(wrote == emits.then_some(holder));
        let expected = if emits { output } else { holder };
        assert!(next == expected.ok_or(Changed));
        kani::cover!(parent.is_none() && next.is_ok());
        kani::cover!(missing && taken && next.is_err());
        kani::cover!(skip && holder.is_some() && parent != holder && next.is_ok());
        kani::cover!(emits && holder.is_some() && parent != holder && next.is_ok());
        kani::cover!(emits && output.is_none() && next.is_err());
    }
}
