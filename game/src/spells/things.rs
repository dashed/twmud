//! What a spell does to a thing. Few spells do anything to one, and those that do have nothing in
//! common with what they do to people but the name.

use super::working::{Magic, reads};
use crate::skills::Skill;
use crate::slot::Slot;
use crate::telling::{Act, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::ItemFlags;
use crate::world::live::{CharacterId, ItemId, Place};

/// What can be done to a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToThings {
    /// Whoever has it cannot put it down.
    Curse,
    LiftCurse,
    Hide,
    /// Whoever eats of it or drinks from it is poisoned.
    Poison,
    TakePoison,
    FindPoison,
}

/// None if the spell does nothing to things, or nothing here knows it yet.
pub fn of(spell: Skill) -> Option<ToThings> {
    Some(match spell {
        Skill::Curse => ToThings::Curse,
        Skill::RemoveCurse => ToThings::LiftCurse,
        Skill::Invisibility => ToThings::Hide,
        Skill::Poison => ToThings::Poison,
        Skill::RemovePoison => ToThings::TakePoison,
        Skill::DetectPoison => ToThings::FindPoison,
        _ => return None,
    })
}

pub(super) fn carry_out(stage: &mut impl Magic, caster: CharacterId, item: ItemId, does: ToThings) {
    match does {
        ToThings::Curse => {
            if let Some(item) = stage.world_mut().item_mut(item) {
                item.flags = item.flags.with(ItemFlags::NODROP);
            }
            let text = "$p briefly glows with a red aura.";
            show(stage, caster, item, text, true);
        }
        ToThings::LiftCurse => {
            if !lift_curse(stage, caster, item) {
                let act = Act::new("$p is not cursed!", caster).with(item);
                stage.act(&act, To::Actor);
            }
        }
        ToThings::Hide => {
            let is = stage.world().item(item);
            if is.is_some_and(|is| !is.flags.has(ItemFlags::INVISIBLE)) {
                // They still see it go.
                show(stage, caster, item, "$Cw$p turns invisible.", true);
                if let Some(item) = stage.world_mut().item_mut(item) {
                    item.flags = item.flags.with(ItemFlags::INVISIBLE);
                }
            }
        }
        ToThings::Poison => {
            let text = match set_poison(stage, item, true) {
                true => "You poison it!\n\r",
                false => "You cannot poison that.\n\r",
            };
            reads(stage, caster, text);
        }
        ToThings::TakePoison => {
            if set_poison(stage, item, false) {
                show(stage, caster, item, "$p steams briefly.", false);
            }
        }
        ToThings::FindPoison => {
            let world = stage.world();
            let Some(item) = world.item(item).filter(|_| is_a_meal(stage, item)) else {
                return;
            };
            let text = match item.values[POISON] {
                0 => "You sense nothing harmful.\n\r",
                _ => "Poisonous properties are revealed!",
            };
            reads(stage, caster, text);
        }
    }
}

/// Which of the values of food and of what somebody drinks from says that it is poisoned.
const POISON: usize = 3;

fn is_a_meal(stage: &impl Magic, item: ItemId) -> bool {
    let item = stage.world().item(item);
    let kind = item.and_then(|item| item.kind.known());
    matches!(kind, Some(ItemKind::DrinkContainer | ItemKind::Food))
}

/// False if nobody eats of it or drinks from it.
fn set_poison(stage: &mut impl Magic, item: ItemId, is_poisoned: bool) -> bool {
    let is_a_meal = is_a_meal(stage, item);
    if let Some(item) = stage.world_mut().item_mut(item).filter(|_| is_a_meal) {
        item.values[POISON] = is_poisoned.into();
    }
    is_a_meal
}

/// False if it was not cursed.
fn lift_curse(stage: &mut impl Magic, caster: CharacterId, item: ItemId) -> bool {
    let item_mut = stage.world_mut().item_mut(item);
    let Some(cursed) = item_mut.filter(|item| item.flags.has(ItemFlags::NODROP)) else {
        return false;
    };
    cursed.flags = cursed.flags.without(ItemFlags::NODROP);
    let text = "$p briefly glows blue for a moment.";
    show(stage, caster, item, text, false);
    true
}

/// All that somebody wears, and then all that they carry, but not what is inside of it.
pub(super) fn purify(stage: &mut impl Magic, caster: CharacterId, who: CharacterId) {
    let world = stage.world();
    let worn = Slot::ALL.iter().filter_map(|slot| world.worn(who, *slot));
    let all: Vec<_> = worn.chain(world.items_in(Place::Carried(who))).collect();
    for item in all {
        lift_curse(stage, caster, item);
    }
}

/// For the caster, and for the others in the room.
fn show(
    stage: &mut impl Magic,
    caster: CharacterId,
    item: ItemId,
    text: &'static str,
    hidden: bool,
) {
    let act = Act::new(text, caster).with(item);
    stage.act(&act, To::Actor);
    stage.act(&Act { hidden, ..act }, To::Room);
}
