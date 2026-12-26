//! `throw` and `fire`: `do_throw` and `do_fire` in skills.c, and `throw_weapon` in act.obj1.c, which lets
//! something fly from room to room.
//!
//! What it does to whom it reaches is in the fight: [`Strikes::reaches`](crate::fight::Strikes::reaches).
//! What is thrown stays with whoever has thrown it until it comes down, so it has one place all the time,
//! whoever dies or leaves on the way.

use super::user::Played;
use super::using::{Able, Cost, Draw, Drawn, Mana, Trial};
use crate::channels::log::all_gods_read;
use crate::class::Class;
use crate::commands::halves;
use crate::fight::Missile;
use crate::find::far::{Distance, Spotted, in_sight, in_sight_there, rooms_ahead};
use crate::find::{self, Things, Wanted};
use crate::movement::origin;
use crate::peace::Peace;
use crate::random::Random;
use crate::slot::Slot;
use crate::telling::{Act, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::WearFlags;
use crate::world::live::{CharacterId, ItemId, Place, RoomId, World};
use crate::world::number::{Direction, RoomNumber};

/// Whoever fails drops it.
const TRIAL: Trial = Trial {
    draw: Draw::OnceLess,
    well: COST,
    badly: COST,
};

const COST: Cost = Cost {
    mana: Mana::Nothing,
    rounds: 1,
};

/// Somebody throws something that they carry. It goes at most one room.
pub(super) fn throw(stage: &mut (impl Played + Peace), able: Able<'_>) {
    let me = stage.player();
    let (what, rest) = halves(able.argument());
    let (whom, way) = halves(rest);
    let way = Direction::typed(way);
    if what.is_empty() || whom.is_empty() {
        return stage.tell(me, "Throw what at whom?\n\r");
    }
    let Some(item) = find::item(stage, me, Wanted::read(what), Things::Carried) else {
        return stage.tell(me, "You can't throw what you don't have.\n\r");
    };
    let Some(target) = sees(stage, me, whom, way) else {
        return stage.tell(
            me,
            match way {
                None => "There's nobody around by that name.\n\r",
                Some(_) => "There's noboody around by that name.\n\r",
            },
        );
    };
    let way = match target.there {
        Distance::Ahead { way, between: 0 } => way,
        _ if stage.world().has_class(me, Class::Warrior) => {
            return stage.tell(me, "You can only throw into adjacent rooms.\n\r");
        }
        // get_char_linear starts with direction zero.
        Distance::Here => Direction::North,
        Distance::Ahead { way, .. } => way,
    };
    let is_made_for_it = |item| stage.world().item(item).map(|item| item.wear);
    if !is_made_for_it(item).is_some_and(|wear| wear.has(WearFlags::THROW)) {
        return stage.tell(me, "You cant throw that.\n\r");
    }
    if stage.is_peaceful_around(target.who) {
        return stage.tell(me, "You can't throw into a peaceful room.\n\r");
    }

    let act = |text| Act::new(text, me).with(item);
    able.before_cost(stage, &TRIAL, |stage, drawn| match drawn {
        Drawn::Well => {
            stage.act(&act("You throw $p!"), To::Actor);
            stage.act(&act("$n throws $p!").hidden(), To::Room);
            let flight = Flight {
                item,
                way,
                shot_range: None,
            };
            flies(stage, me, target.who, flight);
        }
        Drawn::Badly => {
            let read = act("You try to throw $p but clumsily drop it.");
            stage.act(&read, To::Actor);
            let read = act("$n tries to throw $p but clumsily drops it.");
            stage.act(&read.hidden(), To::Room);
            falls_here(stage, me, item);
        }
    });
}

/// Somebody fires what is on their bow, or in another weapon of the kind, at somebody in sight.
pub(super) fn fire(stage: &mut (impl Played + Peace), able: Able<'_>) {
    let me = stage.player();
    let (whom, way) = halves(able.argument());
    if whom.is_empty() {
        return stage.tell(me, "Fire at whom?\n\r");
    }
    let world = stage.world();
    let bow = world.worn(me, Slot::Wielded).and_then(|item| {
        let is = world.item(item)?;
        (is.kind == ItemKind::FireWeapon.into()).then_some((item, is.values[2]))
    });
    let Some((bow, reach)) = bow else {
        let text = "You must be using a projectile weapon to fire.\n\r";
        return stage.tell(me, text);
    };
    let Some(item) = world.worn(me, Slot::Loaded) else {
        let read = Act::new("$p is not loaded.", me).with(bow).hidden();
        return stage.act(&read, To::Actor);
    };
    let Some(target) = sees(stage, me, whom, Direction::typed(way)) else {
        return stage.tell(me, "There's nobody around by that name.\n\r");
    };
    let Distance::Ahead { way, .. } = target.there else {
        return stage.tell(me, "You can only fire at distant targets.\n\r");
    };
    if stage.is_peaceful_around(target.who) {
        return stage.tell(me, "You can't fire into a peaceful room.\n\r");
    }

    // It gives them nothing any more.
    stage.world_mut().take_off(me, &[Slot::Loaded]);
    able.before_cost(stage, &TRIAL, |stage, drawn| match drawn {
        Drawn::Well => {
            let act = |text| Act::new(text, me).with(bow);
            stage.act(&act("You fire $p!"), To::Actor);
            stage.act(&act("$n fires $p!").hidden(), To::Room);
            let flight = Flight {
                item,
                way,
                shot_range: Some(usize::try_from(reach).unwrap_or(0)),
            };
            flies(stage, me, target.who, flight);
        }
        Drawn::Badly => {
            let act = |text| Act::new(text, me).with(item);
            let read = act("You try to fire but clumsily drop $p.");
            stage.act(&read, To::Actor);
            let read = act("$n tries to fire but clumsily drops $p.");
            stage.act(&read.hidden(), To::Room);
            falls_here(stage, me, item);
        }
    });
}

fn sees(
    stage: &impl Played,
    me: CharacterId,
    name: &[u8],
    way: Option<Direction>,
) -> Option<Spotted> {
    let wanted = Wanted::read(name);
    match way {
        None => in_sight(stage, me, wanted),
        Some(way) => in_sight_there(stage, me, wanted, way),
    }
}

fn falls_here(stage: &mut impl Played, me: CharacterId, item: ItemId) {
    if let Some(here) = stage.world().room_of(me) {
        // Both are there.
        let _ = stage.world_mut().put(item, Place::Room(here));
    }
}

/// Something that flies to somebody in sight.
struct Flight {
    item: ItemId,
    way: Direction,
    /// A shot has the range of its weapon. A hand throw only takes the first exit.
    shot_range: Option<usize>,
}

/// Whoever fires has already seen each room along the way. A throw at somebody here follows
/// the first exit as it is, even through a closed door. There may be no room at the other end.
fn path(world: &World, here: RoomId, flight: &Flight) -> Result<Vec<RoomId>, RoomNumber> {
    if let Some(reach) = flight.shot_range {
        let ahead = rooms_ahead(world, here, flight.way);
        return Ok(ahead.take(reach).collect());
    }
    let exit = world
        .room(here)
        .and_then(|room| room.exits[flight.way].as_ref());
    let Some(exit) = exit else {
        return Ok(Vec::new());
    };
    world.find_room(exit.to).map(|id| vec![id]).ok_or(exit.to)
}

/// obj_to_room sends what would be nowhere to room 4. With no room to receive it, it falls
/// at the thrower's feet. There is nobody at the end of the exit to hear it land.
fn falls_out_of_sight(stage: &mut impl Played, me: CharacterId, item: ItemId, to: RoomNumber) {
    let to = match to {
        RoomNumber::NOWHERE => RoomNumber(4),
        _ => to,
    };
    if let Some(room) = stage.world().find_room(to) {
        let _ = stage.world_mut().put(item, Place::Room(room));
    } else {
        all_gods_read(stage, &format!("obj_to_room: room doesn't exist: {to}"));
        falls_here(stage, me, item);
    }
}

fn flies(stage: &mut impl Played, me: CharacterId, whom: CharacterId, flight: Flight) {
    let world = stage.world();
    let (Some(here), Some(there), Some(item)) = (
        world.room_of(me),
        world.room_of(whom),
        world.item(flight.item),
    ) else {
        return;
    };
    let name = item.short_description.as_bytes().to_vec();
    let breaks_below = item.values[0];
    // Even when a name matched on the next lap, it stops the first time it enters that room.
    let path = path(world, here, &flight);
    let ahead = path.as_deref().unwrap_or_default();
    let from = origin(flight.way);
    // As it comes "from the south" in one, the server says "from from the south".
    let line = |how: &str| [&name[..], b" from ", from.as_bytes(), how.as_bytes()].concat();
    for (between, &room) in ahead.iter().enumerate() {
        if room == there {
            let missile = Missile {
                item: flight.item,
                way: flight.way,
                rooms: between as i32 + 1,
            };
            return stage.reaches(me, whom, missile);
        }
        stage.tell_room(room, &line(" flies by!\n\r"), &[]);
    }

    let text = "Your attempt falls short of your target.\n\r";
    stage.tell(me, text);
    let text = "$n's attempt falls short of $s target.\n\r";
    stage.act(&Act::new(text, me).hidden(), To::Room);
    if let Err(number) = path {
        return falls_out_of_sight(stage, me, flight.item, number);
    }
    let room = ahead.last().copied().unwrap_or(here);
    let snaps = flight.shot_range.is_some() && stage.random().number(1, 100) < breaks_below;
    let how = match snaps {
        true => {
            stage.world_mut().remove_item(flight.item);
            " hits the ground and snaps.\n\r"
        }
        false => {
            // Both are there.
            let _ = stage.world_mut().put(flight.item, Place::Room(room));
            " hits the ground.\n\r"
        }
    };
    stage.tell_room(room, &line(how), &[]);
}
