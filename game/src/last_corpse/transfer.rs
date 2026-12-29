//! A save can take only the instances it actually serialized. Keep the
//! original file order independently of the order in which the game
//! has since moved things between bags and people.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::player::ToWrite;
use crate::save::{Corpse, Holder, Items, read_corpse, write_corpse};
use crate::session::Name;
use crate::world::live::{CharacterId, ItemId, Snapshot, World};

/// Only a live player's save made during a transfer needs this evidence.
/// The shared copy identifies this world even if a fresh one issues
/// the same handles after restart.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Packed {
    source: Arc<Snapshot>,
    who: CharacterId,
    items: Vec<ItemId>,
}

impl Packed {
    pub(crate) fn for_player(world: &World, who: CharacterId) -> Option<Self> {
        let _ = world.stale_copy()?;
        Some(Self {
            source: world.copy_image()?.clone(),
            who: world.who_is(who),
            items: Vec::new(),
        })
    }

    pub(crate) fn recorded(&mut self, item: ItemId) {
        self.items.push(item);
    }
}

/// A proposed pickup, still subject to the live authority check at install.
#[must_use]
pub struct Pickup {
    source: Arc<Snapshot>,
    who: CharacterId,
    selected: BTreeSet<ItemId>,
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
        let Ok(Some((from, selected))) = selection(world, save) else {
            return false;
        };
        from.who == self.who && Arc::ptr_eq(&from.source, &self.source) && selected == self.selected
    }
}

type Taken<'a> = Option<(&'a Packed, BTreeSet<ItemId>)>;

fn selection<'a>(world: &World, save: &'a ToWrite) -> Result<Taken<'a>, Changed> {
    let Some(packed) = save.packed() else {
        return if world.stale_copy().is_some() {
            Err(Changed)
        } else {
            Ok(None)
        };
    };
    let copy = world.copy_image().ok_or(Changed)?;
    let name = Name::saved(save.save().character.names.name.as_bytes().to_vec());
    if !Arc::ptr_eq(&packed.source, copy) || world.find_player(&name) != Some(packed.who) {
        return Err(Changed);
    }
    let body = world.has_theirs(packed.who);
    let now = world.to_write_down(body);
    let kept = now.iter().filter(|one| one.is_kept).map(|one| one.item);
    // A shape can hand a waiting pack back after serialization.
    // The order can change there, while every instance must remain.
    let all: BTreeSet<_> = packed.items.iter().copied().collect();
    if all.len() != packed.items.len() || kept.collect::<BTreeSet<_>>() != all {
        return Err(Changed);
    }
    let mut selected = BTreeSet::new();
    for &id in copy.ids.iter().skip(1) {
        if all.contains(&id) {
            selected.insert(id);
        }
    }
    Ok((!selected.is_empty()).then_some((packed, selected)))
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
    let Some((packed, selected)) = selection(world, save)? else {
        return Ok(None);
    };
    let source = &packed.source;
    let original = read_corpse(&source.bytes).map_err(|_| Changed)?;
    let mut parents = BTreeMap::new();
    let mut items = Items::default();
    let mut ids = Vec::new();
    let mut recorded = source.ids.iter();
    for (index, around, item) in original.things() {
        let &id = recorded.next().ok_or(Changed)?;
        let nearest = keep_or_pass_on(
            around,
            selected.contains(&id),
            |parent| parents.get(&parent).copied(),
            |outer| {
                let holder = outer.map_or(Holder::Carried, Holder::In);
                let kept = items.add(holder, item.clone()).map_err(|_| Changed)?;
                ids.push(id);
                Ok(kept)
            },
        )?;
        parents.insert(index, nearest);
    }
    if recorded.next().is_some() || ids.len() + selected.len() != source.ids.len() {
        return Err(Changed);
    }
    let remaining = if ids.len() == 1 {
        None
    } else {
        let rest = Corpse::new(original.room, original.name, items).ok_or(Changed)?;
        let bytes = write_corpse(&rest).map_err(|_| Changed)?;
        Some(Snapshot { bytes, ids })
    };
    Ok(Some(Pickup {
        source: source.clone(),
        who: packed.who,
        selected,
        remaining,
    }))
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
