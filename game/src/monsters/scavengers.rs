//! Monsters that take things from the dead or the living.

use crate::carrying::Handling;
use crate::decay;
use crate::fight;
use crate::find::{Asked, Each};
use crate::newcomers::Making;
use crate::scraps::{self, Harm};
use crate::sight::can_see;
use crate::slot::Slot;
use crate::spells::company::ZOMBIE;
use crate::telling::{Act, Telling, To};
use crate::wearing;
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::WearFlags;
use crate::world::live::{CharacterId, Gone, ItemId, Kind, Place, RoomId, World};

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

/// The first visible zombie becomes what a dead monster
/// leaves. An animated corpse has become undead, so it leaves dust.
/// Then the dog can eat a corpse, which might be somebody else's.
pub(super) fn turn(scene: &mut impl Making, who: CharacterId) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    let Some(room) = world.room_of(who).filter(|_| world.is_awake(who)) else {
        return Ok(Procedure::GoesOn(here));
    };
    let kind = |id| world.character(id).map(|is| is.kind());
    if let Some(other) = first_zombie(world.people(room), kind, |id| can_see(scene, who, id)) {
        fight::extract_with_remains(scene, other);
    }
    let here = scene.world().still_there(who)?;
    let Some(corpse) = first_corpse(scene.world(), room) else {
        return Ok(Procedure::GoesOn(here));
    };
    scene.act(&Act::new("$n savagely devours a corpse.", who), To::Room);
    decay::leaves_what_is_inside(scene.world_mut(), corpse);
    Ok(Procedure::Everything(here))
}

fn first_zombie<T: Copy>(
    mut people: impl Iterator<Item = T>,
    kind: impl Fn(T) -> Option<Kind>,
    mut seen: impl FnMut(T) -> bool,
) -> Option<T> {
    people.find(|&id| kind(id) == Some(Kind::Monster(ZOMBIE)) && seen(id))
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
    #[kani::unwind(5)]
    fn only_the_first_visible_zombie() {
        use crate::world::number::MonsterNumber;
        let number: [i32; 3] = kani::any();
        let plays: [bool; 3] = kani::any();
        let sees: [bool; 3] = kani::any();
        let kind = |index: usize| {
            Some(if plays[index] {
                Kind::Player
            } else {
                Kind::Monster(MonsterNumber(number[index]))
            })
        };
        let mut asked = [false; 3];
        let first = first_zombie(0..3, kind, |i| {
            assert!(!asked[i]);
            asked[i] = true;
            sees[i]
        });
        let mut found = None;
        for i in 0..3 {
            let pet = !plays[i] && number[i] == 109;
            assert!(asked[i] == (found.is_none() && pet));
            if found.is_none() && pet && sees[i] {
                found = Some(i);
            }
        }
        assert!(first == found);
        kani::cover!(
            first == Some(0) && number[1] == 109 && sees[1] && !plays[1],
            "only one"
        );
        kani::cover!(
            first == Some(2) && asked[0] && !sees[0],
            "another one behind"
        );
        kani::cover!(
            first.is_none() && number[0] == 109 && plays[0] && sees[0],
            "a player"
        );
        kani::cover!(
            first.is_none() && asked[0] && asked[1] && asked[2],
            "all unseen"
        );
    }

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
