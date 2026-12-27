//! Monsters that take things from the dead or the living.

use crate::carrying::Handling;
use crate::decay;
use crate::find::{Asked, Each};
use crate::scraps::{self, Harm};
use crate::sight::View;
use crate::sight::can_see;
use crate::slot::Slot;
use crate::telling::{Act, Stage, Telling, To};
use crate::wearing;
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::WearFlags;
use crate::world::live::{CharacterId, Gone, ItemId, Kind, Place, RoomId, World};
use crate::world::number::MonsterNumber;

use super::{Procedure, abilities};

/// RustMonster, in peace and in a fight. An occupied place takes the
/// whole turn, whatever is there and whether or not it breaks.
pub(super) fn rusts(
    scene: &mut impl abilities::Scene,
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let here = scene.world().still_there(who)?;
    if scene.world().is_awake(who)
        && let Some(victim) = abilities::enemy_of(scene, who)
        && reaches_something(|slot| scraps::at(scene, victim, slot, Harm::Acid))
    {
        return Ok(Procedure::Everything(here));
    }
    Ok(Procedure::GoesOn(here))
}

fn reaches_something(mut at: impl FnMut(Slot) -> bool) -> bool {
    for slot in [
        Slot::Wielded,
        Slot::Shield,
        Slot::Body,
        Slot::Legs,
        Slot::Arms,
        Slot::Head,
    ] {
        if at(slot) {
            return true;
        }
    }
    false
}

/// Whoever casts "animate dead" makes one of these: `VMOB_ZOM_PET`.
const ZOMBIE: MonsterNumber = MonsterNumber(109);

/// It has a turn, or a round of its fight, and eats the first corpse that lies there. What was in that stays.
/// None if it sees a zombie, which it makes a corpse again: nothing here can do that yet.
pub(super) fn turn(
    scene: &mut (impl Stage + View),
    who: CharacterId,
) -> Option<Result<Procedure, Gone>> {
    let world = scene.world();
    let here = match world.still_there(who) {
        Ok(here) => here,
        Err(gone) => return Some(Err(gone)),
    };
    let goes_on = Some(Ok(Procedure::GoesOn(here)));
    let Some(room) = world.room_of(who).filter(|_| world.is_awake(who)) else {
        return goes_on;
    };
    let is_zombie = |other: CharacterId| {
        let kind = world.character(other).map(|is| is.kind());
        kind == Some(Kind::Monster(ZOMBIE)) && can_see(scene, who, other)
    };
    if world.people(room).any(is_zombie) {
        return None;
    }
    let Some(corpse) = first_corpse(world, room) else {
        return goes_on;
    };
    scene.act(&Act::new("$n savagely devours a corpse.", who), To::Room);
    decay::leaves_what_is_inside(scene.world_mut(), corpse);
    Some(Ok(Procedure::Everything(here)))
}

fn first_corpse(world: &World, room: RoomId) -> Option<ItemId> {
    world
        .items_in(Place::Room(room))
        .find(|&item| world.item(item).is_some_and(|item| item.corpse().is_some()))
}

/// A lone troll empties the first corpse, trying each thing on as it
/// takes it. Whatever it cannot take goes on the floor.
pub(super) fn troll(scene: &mut impl Handling, who: CharacterId) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    if !world.is_awake(who) || world.opponent(who).is_some() {
        return Ok(Procedure::GoesOn(here));
    }
    let Some(room) = world.room_of(who) else {
        return Ok(Procedure::GoesOn(here));
    };
    let Some(corpse) = first_corpse(world, room) else {
        return Ok(Procedure::GoesOn(here));
    };
    let floor = Place::Room(room);
    let mut inside = Each::of(world, who, Asked::Everything, Place::Inside(corpse));
    let text = "$n plunders a corpse and then hungrily devours it!";
    scene.act(&Act::new(text, who), To::Room);
    // Putting something on can run a program. Keep to this corpse
    // and only while it is still here with the troll.
    while scene.world().place(corpse) == Some(floor)
        && let Some(item) = inside.next(scene)
    {
        let can_take = scene
            .world()
            .item(item)
            .is_some_and(|item| item.wear.has(WearFlags::TAKE));
        if can_take {
            takes(scene, who, item);
        } else {
            let placed = scene.world_mut().put(item, floor);
            debug_assert!(placed.is_ok(), "it is in this room");
        }
    }
    if scene.world().room_of(who) == Some(room) && scene.world().place(corpse) == Some(floor) {
        scene.world_mut().remove_item(corpse);
    }
    scene.world().still_there(who).map(Procedure::Everything)
}

/// One thing a turn, even during a fight. The janitor takes things
/// without looking at them or asking how much it can carry.
pub(super) fn janitor(scene: &mut impl Handling, who: CharacterId) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    let Some(room) = world.room_of(who).filter(|_| world.is_awake(who)) else {
        return Ok(Procedure::GoesOn(here));
    };
    let wants = |&id: &ItemId| {
        world
            .item(id)
            .is_some_and(|item| rubbish(item.wear, item.kind, item.cost))
    };
    let Some(item) = world.items_in(Place::Room(room)).find(wants) else {
        return Ok(Procedure::GoesOn(here));
    };
    scene.act(&Act::new("$n picks up some trash.", who), To::Room);
    takes(scene, who, item);
    scene.world().still_there(who).map(Procedure::Everything)
}

fn rubbish(wear: WearFlags, kind: Coded<ItemKind>, cost: i32) -> bool {
    wear.has(WearFlags::TAKE) && (kind == ItemKind::DrinkContainer.into() || cost <= 10)
}

fn takes(scene: &mut impl Handling, who: CharacterId, item: ItemId) {
    if scene.world_mut().put(item, Place::Carried(who)).is_ok() {
        wearing::tries_on(scene, who, item);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(8)]
    fn only_the_first_exposed_thing() {
        let worn: u32 = kani::any();
        let mut reached = None;
        let tried = reaches_something(|slot| {
            assert!(reached.is_none());
            let n = slot.number();
            if worn & (1 << n) == 0 {
                return false;
            }
            reached = Some(n);
            true
        });
        // WIELD and the WEAR positions in structs.h, in the order of spec_mobs.c.
        let first = [16usize, 11, 5, 7, 10, 6]
            .into_iter()
            .find(|&n| worn & (1 << n) != 0);
        assert!(tried == first.is_some() && reached == first);
        kani::cover!(
            worn == u32::MAX && reached == Some(16),
            "wielding something"
        );
        kani::cover!(reached == Some(11), "a shield");
        kani::cover!(reached == Some(5), "something on their body");
        kani::cover!(reached == Some(7), "leggings");
        kani::cover!(reached == Some(10), "sleeves");
        kani::cover!(reached == Some(6), "a helmet");
        kani::cover!(!tried && worn == (1 << 17), "what is held stays safe");
    }

    /// Against the bits and kind number of structs.h, also for unknown kinds.
    #[kani::proof]
    fn what_the_janitor_picks_up() {
        let flags: i32 = kani::any();
        let kind: i8 = kani::any();
        let cost: i32 = kani::any();
        let takes = rubbish(WearFlags(flags), Coded::from_number(kind), cost);
        if flags & 1 == 0 {
            assert!(!takes);
        } else if cost > 10 {
            assert!(takes == (kind == 17));
        } else {
            assert!(takes);
        }
        kani::cover!(kind == 17 && cost == 500 && takes, "a costly keg");
        kani::cover!(kind == 19 && cost == 10 && takes, "an apple just qualifies");
        kani::cover!(
            kind == 19 && flags == 1 && cost == 11 && !takes,
            "one coin dearer"
        );
        kani::cover!(kind == 17 && cost == 0 && !takes, "a fixed drinking vessel");
    }
}
