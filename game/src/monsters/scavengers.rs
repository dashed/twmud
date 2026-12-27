//! Monsters that eat the dead or clean up after the living: `fido`, `lone_troll` and `janitor` in spec_mobs.c.

use crate::carrying::Handling;
use crate::decay;
use crate::find::{Asked, Each};
use crate::sight::View;
use crate::sight::can_see;
use crate::telling::{Act, Stage, Telling, To};
use crate::wearing;
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::WearFlags;
use crate::world::live::{CharacterId, Gone, ItemId, Kind, Place, RoomId, World};
use crate::world::number::MonsterNumber;

use super::Procedure;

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
