//! What breaks, and the scraps that are left of it: scrap.c.
//!
//! A blow can break what somebody wears where it hits, and fire, lightning and acid whatever they have.
//! The rules are functions of numbers: [`suffers`], [`withstands`] and [`harms`]. [`falls_on`] and
//! [`breaks`] do to the things what the rules say, and nobody else makes scraps.

use crate::channels::log::all_gods_read;
use crate::decay::{self, How};
use crate::effects::change::On;
use crate::fight::{Breath, Means, Strike};
use crate::newcomers::{self, Making};
use crate::random::Random;
use crate::skills::Aura;
use crate::skills::Skill;
use crate::slot::Slot;
use crate::spells::saving::Saving;
use crate::telling::{Act, Telling, To};
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::{ItemFlags, RoomFlags};
use crate::world::live::{CharacterId, ItemId, Place};
use crate::world::making;
use crate::world::template::Effect;

// ---- The rules ----

/// By what a thing is harmed: `FIRE_DAMAGE` and the others. The server knows cold as well, but nothing
/// ever harms a thing with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Harm {
    Fire,
    Lightning,
    Blow,
    Acid,
}

impl Harm {
    /// What burns, melts or strikes everything that somebody has: `GetItemDamageType`.
    fn of(with: Means) -> Option<Harm> {
        match with {
            Means::Breath(Breath::Fire) => Some(Harm::Fire),
            Means::Breath(Breath::Lightning) => Some(Harm::Lightning),
            Means::Breath(Breath::Acid) => Some(Harm::Acid),
            Means::Aura(Aura::Fire) => Some(Harm::Fire),
            Means::Aura(Aura::Acid) => Some(Harm::Acid),
            Means::Skill(skill) => match skill {
                Skill::BurningHands
                | Skill::FireWind
                | Skill::Flamestrike
                | Skill::Fireball
                | Skill::LavaStorm => Some(Harm::Fire),
                Skill::CallLightning
                | Skill::ShockingGrasp
                | Skill::Electrocute
                | Skill::ElectricFire
                | Skill::ChainElectrocution => Some(Harm::Lightning),
                Skill::AcidBlast | Skill::AcidRain => Some(Harm::Acid),
                _ => None,
            },
            _ => None,
        }
    }

    /// What somebody reads of their thing: `ItemDamType`.
    fn done(self) -> &'static str {
        match self {
            Harm::Fire => "burned",
            Harm::Lightning => "electrified",
            Harm::Blow => "crushed",
            Harm::Acid => "corroded",
        }
    }
}

/// What may break now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suffers {
    /// Whatever somebody wears there, by a blow.
    At(Slot),
    /// All that they wear or carry.
    All(Harm),
}

/// Fewer blows than one in four harm more than the skin.
const OFTEN: i32 = 25;

/// What this much damage can break: `DamageStuff`. It draws for that also if they have nothing.
pub fn suffers(with: Means, damage: i32, random: &mut impl Random) -> Option<Suffers> {
    if damage <= 0 || random.percent() >= OFTEN {
        return None;
    }
    let least = match with {
        Means::Strike(Strike::Impale) => return None,
        Means::Strike(strike) => withstood(strike),
        _ => return Harm::of(with).map(Suffers::All),
    };
    // From the neck to what the hands hold.
    let slot = random.number(Slot::FirstNeck as i32, Slot::Held as i32);
    let slot = usize::try_from(slot).ok().and_then(Slot::from_number)?;
    (damage > least?).then_some(Suffers::At(slot))
}

/// A blow that does no more than this breaks nothing. None if one of this kind never does.
fn withstood(strike: Strike) -> Option<i32> {
    match strike {
        Strike::Crush => Some(5),
        Strike::Pound | Strike::Smash | Strike::Smite => Some(10),
        Strike::Bite => Some(15),
        Strike::Hit | Strike::Claw => Some(20),
        Strike::Slash => Some(30),
        Strike::Pierce
        | Strike::Whip
        | Strike::Sting
        | Strike::Cleave
        | Strike::Stab
        | Strike::Impale => None,
    }
}

/// What a die with 20 sides has to reach for a thing of this kind: `ItemSaveThrows`. Whatever is of no
/// kind is as any other thing.
fn throw(kind: Coded<ItemKind>, by: Harm) -> i32 {
    let [fire, lightning, blow, acid] = match kind.known() {
        Some(ItemKind::Light | ItemKind::Food | ItemKind::Boat) => [3, 3, 3, 6],
        Some(ItemKind::SpellBook | ItemKind::Sky) => [3, 3, 3, 6],
        Some(ItemKind::Scroll | ItemKind::Worn) => [10, 5, 1, 10],
        Some(ItemKind::Note | ItemKind::DrinkContainer) => [10, 5, 1, 10],
        Some(ItemKind::Wand | ItemKind::Missile | ItemKind::Pen) => [5, 5, 2, 10],
        Some(ItemKind::Staff | ItemKind::Weapon | ItemKind::FireWeapon) => [5, 3, 1, 10],
        Some(ItemKind::Treasure) => [3, 3, 1, 6],
        Some(ItemKind::Armor) => [3, 1, 1, 6],
        Some(ItemKind::Potion) => [6, 6, 6, 6],
        Some(ItemKind::Trap) => [5, 5, 2, 5],
        Some(ItemKind::Container) => [5, 3, 1, 5],
        Some(ItemKind::Key | ItemKind::Money | ItemKind::Audio | ItemKind::Board) => [1, 1, 1, 1],
        Some(ItemKind::Other | ItemKind::Trash) | None => [5, 5, 5, 5],
    };
    match by {
        Harm::Fire => fire,
        Harm::Lightning => lightning,
        Harm::Blow => blow,
        Harm::Acid => acid,
    }
}

/// Whether a thing stays whole this time: `ItemSave`. One that is brittle never does, and one that was
/// hardened always, and nothing is drawn for either.
pub fn withstands(
    kind: Coded<ItemKind>,
    flags: ItemFlags,
    effects: &[Effect],
    by: Harm,
    random: &mut impl Random,
) -> bool {
    if flags.has(ItemFlags::BRITTLE) {
        return false;
    }
    if flags.has(ItemFlags::HARDEN) {
        return true;
    }
    let drawn = random.number(1, 20);
    if drawn <= 1 || drawn >= 20 {
        return drawn >= 20;
    }
    let mut drawn = drawn;
    for effect in effects {
        // With these an item protects itself as well.
        if effect.is_on(Saving::Spell.throw()) || effect.is_on(On::SavingThrows) {
            drawn = i64::from(drawn).wrapping_sub(effect.by) as i32;
        }
    }
    if kind.known() != Some(ItemKind::Armor) {
        drawn = drawn.wrapping_add(1);
    }
    drawn > 1 && (drawn >= 20 || drawn >= throw(kind, by))
}

/// What is the matter with a thing now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harmed {
    Nothing,
    /// Armor and weapons only: somebody reads of it, and nothing comes of it.
    Scratched,
    Destroyed,
}

/// So often a weapon or armor is tried at most.
pub const MOST_TRIES: usize = 76;

/// `DamagedByAttack`. Armor and weapons are tried until they withstand it, and are never destroyed:
/// `DamageItem` does nothing.
pub fn harms(
    kind: Coded<ItemKind>,
    flags: ItemFlags,
    effects: &[Effect],
    by: Harm,
    tries: usize,
    random: &mut impl Random,
) -> Harmed {
    if withstands(kind, flags, effects, by, random) {
        return Harmed::Nothing;
    }
    if !matches!(kind.known(), Some(ItemKind::Armor | ItemKind::Weapon)) {
        return Harmed::Destroyed;
    }
    for _ in 1..tries {
        if withstands(kind, flags, effects, by, random) {
            break;
        }
    }
    Harmed::Scratched
}

// ---- What becomes of the things ----

/// Somebody was hurt, and what they have may break: `DamageStuff` and `DamageAllStuff`.
pub fn falls_on(scene: &mut impl Making, who: CharacterId, with: Means, damage: i32) {
    match suffers(with, damage, scene.random()) {
        Some(Suffers::At(slot)) => {
            at(scene, who, slot, Harm::Blow);
        }
        Some(Suffers::All(by)) => {
            for item in scene.world().belongings(who) {
                let is = scene.world().item(item);
                // Something restored without its missing kind keeps the
                // old number for the next save but has no real entry.
                if is.is_some_and(|is| is.entry().has_place()) {
                    tries(scene, who, item, by);
                }
            }
        }
        None => {}
    }
}

/// A blow or a rust monster reaches this part of the body. Whether anything
/// was there, even if it withstood the damage.
pub(crate) fn at(scene: &mut impl Making, who: CharacterId, slot: Slot, by: Harm) -> bool {
    let Some(item) = scene.world().worn(who, slot) else {
        return false;
    };
    tries(scene, who, item, by);
    true
}

/// A thing that somebody has may break now, and then it does: `DamageOneItem` and `MakeScrap`. Whether it
/// has.
fn tries(scene: &mut impl Making, who: CharacterId, item: ItemId, by: Harm) -> bool {
    let world = scene.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    let is_arena = room.is_some_and(|room| room.flags.has(RoomFlags::ARENA));
    let Some(is) = world.item(item) else {
        return false;
    };
    if is_arena || world.is_free_for_all() || is.kind == ItemKind::SpellBook.into() {
        return false;
    }
    let (kind, flags, effects) = (is.kind, is.flags, is.effects);
    let mut text = is.short_description.as_bytes().to_vec();
    let harmed = harms(kind, flags, &effects, by, MOST_TRIES, scene.random());
    if harmed == Harmed::Nothing {
        return false;
    }
    text.extend(format!(" is {}.\n\r", by.done()).as_bytes());
    scene.tell(who, &text);
    let is_destroyed = harmed == Harmed::Destroyed;
    if is_destroyed {
        breaks(scene, who, item, by);
    }
    is_destroyed
}

/// Whoever has it and all others in the room see it, if they see the thing.
fn is_seen(scene: &mut impl Making, text: &'static str, who: CharacterId, item: ItemId) {
    let act = Act::new(text, who).with(item).hidden();
    scene.act(&act, To::Actor);
    scene.act(&act, To::Room);
}

/// For so many hours scraps lie there: `MAX_SCRAP_TIME`.
const HOURS: i32 = 15;
/// `SCRAP_ITEM`, in the last of the four values.
const IS_SCRAP: i32 = 5;

/// Something breaks that somebody has, and scraps lie there: `unequip_char` and `MakeScrap`. What was in
/// it may break, too, and else falls to the ground.
pub fn breaks(scene: &mut impl Making, who: CharacterId, item: ItemId, by: Harm) {
    let Some(room) = scene.world().room_of(who) else {
        return;
    };
    if let Some(Place::Worn(_, slot)) = scene.world().place(item) {
        scene.world_mut().take_off(who, &[slot]);
    }
    let is = scene.world().item(item);
    let is_container = is.is_some_and(|is| is.kind == ItemKind::Container.into());
    let inside: Vec<_> = scene.world().items_in(Place::Inside(item)).collect();
    if is_container && !inside.is_empty() {
        is_seen(scene, "The contents of $p spill out.", who, item);
        for one in inside {
            let _ = scene.world_mut().put(one, Place::Carried(who));
            if !tries(scene, who, one, by) {
                is_seen(scene, "$p falls to the ground.", who, one);
                let _ = scene.world_mut().put(one, Place::Room(room));
            }
        }
    }
    is_seen(scene, "$p falls to the ground in scraps.", who, item);

    let mut parts = scene.parts();
    let Some(mut scraps) = making::scraps(parts.world, parts.random) else {
        all_gods_read(scene, &newcomers::missing_kind(making::SCRAPS));
        return;
    };
    let Some(broken) = parts.world.remove_item(item) else {
        return;
    };
    let short = broken.short_description.as_bytes();
    scraps.description = Some([short, b" scraps lie here."].concat().into());
    scraps.values[3] = IS_SCRAP;
    if let Ok(scraps) = newcomers::known_item(scraps, Place::Room(room), &mut parts) {
        let begins = decay::begin(scraps, How::FallsApart, HOURS, parts.world);
        debug_assert!(begins, "scraps that have just been made perish once");
    }
}
