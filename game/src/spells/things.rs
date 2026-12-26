//! What a spell does to a thing. Few spells do anything to one, and those that do have nothing in
//! common with what they do to people but the name.

use super::harm::LAST_MORTAL;
use super::identify::describe;
use super::working::{Magic, Working, classes_of, is_god, reads};
use crate::class::Class;
use crate::random::Random;
use crate::skills::Skill;
use crate::slot::Slot;
use crate::telling::{Act, Line, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::{AffectFlags, ItemFlags};
use crate::world::live::{CharacterId, ItemId, Place};
use crate::world::template::Effect;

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
    /// It gives whoever wears it this from now on, and everybody around reads the text.
    Fill(AffectFlags, &'static str),
    /// A weapon hits better and harder.
    Enchant,
    /// Something that shoots breaks less.
    Harden,
    Identify,
}

/// None if the spell does nothing to things, or nothing here knows it yet.
pub const fn of(spell: Skill) -> Option<ToThings> {
    Some(match spell {
        Skill::Curse => ToThings::Curse,
        Skill::RemoveCurse => ToThings::LiftCurse,
        Skill::Invisibility => ToThings::Hide,
        Skill::Poison => ToThings::Poison,
        Skill::RemovePoison => ToThings::TakePoison,
        Skill::DetectPoison => ToThings::FindPoison,
        Skill::ContinualLight => ToThings::Fill(
            AffectFlags::CONTINUAL_LIGHT,
            "$p flares and shines brightly!",
        ),
        Skill::ContinualDark => ToThings::Fill(
            AffectFlags::CONTINUAL_DARK,
            "$p flares strangely and everything goes black!",
        ),
        Skill::EnchantWeapon => ToThings::Enchant,
        Skill::HardenWeapon => ToThings::Harden,
        Skill::Identify => ToThings::Identify,
        _ => return None,
    })
}

pub(super) fn carry_out(stage: &mut impl Magic, working: &Working, item: ItemId, does: ToThings) {
    let caster = working.caster;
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
        ToThings::Fill(gives, text) => {
            let gives = Effect {
                on: GIVES,
                by: gives.0.cast_signed(),
            };
            match bind(stage, item, gives) {
                Ok(()) => show(stage, caster, item, text, true),
                Err(_) => reads(
                    stage,
                    caster,
                    "This item will not accept your spell effect.\n\r",
                ),
            }
        }
        ToThings::Enchant => enchant(stage, working, item),
        ToThings::Harden => harden(stage, caster, item),
        ToThings::Identify => {
            let Some(item) = stage.world().item(item) else {
                return;
            };
            let text = describe(item);
            stage.tell(caster, Line::Plain(&text));
        }
    }
}

/// `APPLY_SPELL` and `APPLY_HITNDAM` in structs.h.
const GIVES: i16 = 29;
const HITS_AND_HURTS: i16 = 40;

/// Why there can be no more magic in a thing.
enum Full {
    /// It has some already.
    IsMagic,
    /// It does as many other things as one can.
    NoPlace,
}

/// The thing is magic from now on, and does one thing more to whoever wears it.
fn bind(stage: &mut impl Magic, item: ItemId, effect: Effect) -> Result<(), Full> {
    let Some(item) = stage.world_mut().item_mut(item) else {
        return Err(Full::NoPlace);
    };
    if item.flags.has(ItemFlags::MAGIC) {
        return Err(Full::IsMagic);
    }
    let mut places = item.effects.iter_mut();
    let place = places.find(|place| place.on == 0).ok_or(Full::NoPlace)?;
    *place = effect;
    item.flags = item.flags.with(ItemFlags::MAGIC);
    Ok(())
}

fn enchant(stage: &mut impl Magic, working: &Working, item: ItemId) {
    let caster = working.caster;
    let kind = stage.world().item(item).and_then(|item| item.kind.known());
    if kind != Some(ItemKind::Weapon) && !is_god(stage, caster) {
        reads(stage, caster, "You can't enchant that!\n\r");
        return;
    }
    let above = |least: &&u8| working.level > **least;
    let effect = Effect {
        on: HITS_AND_HURTS,
        by: 1 + [20, 40, 80, 120, LAST_MORTAL].iter().filter(above).count() as i64,
    };
    if let Err(full) = bind(stage, item, effect) {
        let text = match full {
            Full::IsMagic => "This weapon is already enchanted!\n\r",
            Full::NoPlace => "This weapon already has too many effects!\n\r",
        };
        reads(stage, caster, text);
        return;
    }
    let character = stage.world().character(caster);
    let (text, flags) = match character.map_or(0, |one| one.traits().alignment) {
        350.. => ("$p glows briefly with a light aura!", ItemFlags::ANTI_EVIL),
        ..=-350 => ("$p glows briefly with a dark aura!", ItemFlags::ANTI_GOOD),
        _ => ("$p glows for a brief moment!", ItemFlags::default()),
    };
    if let Some(item) = stage.world_mut().item_mut(item) {
        item.flags = item.flags.with(flags);
    }
    show(stage, caster, item, text, true);
}

fn harden(stage: &mut impl Magic, caster: CharacterId, item: ItemId) {
    let Some(weapon) = stage.world().item(item) else {
        return;
    };
    let refusal = if weapon.kind != ItemKind::FireWeapon.into() {
        Some("You can't make that any harder!\n\r")
    } else if weapon.flags.has(ItemFlags::HARDEN) {
        Some("This weapon is already hard enough don't you think?!\n\r")
    } else {
        None
    };
    if let Some(text) = refusal {
        reads(stage, caster, text);
        return;
    }
    let level = classes_of(stage.world(), caster).levels.of(Class::Ranger);
    let thrown = stage.random().number(1, 101);
    let luck = [50, 70, 90, 110, 124]
        .iter()
        .filter(|least| level > **least);
    // If it goes wrong, nobody reads anything.
    if level > LAST_MORTAL || thrown + luck.count() as i32 > 20 {
        if let Some(item) = stage.world_mut().item_mut(item) {
            item.flags = item.flags.with(ItemFlags::HARDEN);
        }
        let text = "$p glows briefly and becomes stronger!";
        show(stage, caster, item, text, true);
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
