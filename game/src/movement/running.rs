//! Somebody runs: `do_run` in act.move.c.

use super::{Scene, exit, pass, show};
use crate::commands::whole;
use crate::find::far::rooms_ahead;
use crate::telling::{Act, Telling, To};
use crate::world::flags::{AffectFlags, DoorFlags};
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::Direction;

/// Nobody runs on who has only so many movement points left.
const TIRED: i16 = 20;
/// Whoever has no more than this at the end says that they are tired.
const NEARLY_TIRED: i16 = 25;

/// Somebody types `run`, and a direction. They go this way without those who follow them, as far as it is open
/// and they are not tired, and no program greets them. Each step costs them a point more than a walk.
pub fn run(scene: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let way = whole(argument);
    if way.is_empty() {
        let text = "The proper format for this command is RUN <DIRECTION>.\n\r";
        return scene.tell(who, text);
    }
    let Some(way) = Direction::typed(way) else {
        let text = "Sorry, but that isn't a valid direction to run in.\n\r";
        return scene.tell(who, text);
    };
    if left(scene.world(), who) <= TIRED {
        return scene.tell(who, "You feel too tired to run at this moment.\n\r");
    }
    let world = scene.world();
    let Some(here) = world.room_of(who) else {
        return;
    };
    let is_charmed = (world.flags_of(who)).is_some_and(|has| has.affected.has(AffectFlags::CHARM));
    let leader = world.leader(who).filter(|_| is_charmed);
    if let Some(leader) = leader.filter(|leader| world.room_of(*leader) == Some(here)) {
        scene.act(&Act::new("$n bursts into tears.", who), To::Room);
        let text = "You burst into tears at the thought of running away from $N";
        return scene.act(&Act::new(text, who).towards(leader), To::Actor);
    }
    if !is_open(world, here, way) {
        let text = "Do you like to run into things doofus?  Please pick an open direction!";
        return scene.tell(who, text);
    }
    let ahead = rooms_ahead(world, here, way).next();
    if ahead.is_none_or(|ahead| ahead == here) {
        let text = "To run in that direction seems futile.\n\r";
        return scene.tell(who, text);
    }

    scene.tell(who, "You take off, running as fast as you can!\n\r");
    let text = "$n suddenly takes off, running as fast as $e can!";
    scene.act(&Act::new(text, who), To::Room);
    while goes_on(scene.world(), who, way) {
        let Some(from) = pass(scene, who, way) else {
            break;
        };
        show(scene, who, way, from);
        scene.world_mut().pay_movement(who, 1);
    }
    // They have died of what stopped them.
    if scene.world().room_of(who).is_none() {
        return;
    }
    let (others, own) = match left(scene.world(), who) > NEARLY_TIRED {
        true => (
            "$n slows down to a screeching halt, exhausted from their run.",
            "Sorry, but you can not run in this direction any further.\n\r",
        ),
        false => (
            "$n slows down to a screeching halt, panting heavily from their run.",
            "You feel too tired to run any further.\n\r",
        ),
    };
    scene.act(&Act::new(others, who), To::Room);
    scene.tell(who, own);
}

fn goes_on(world: &World, who: CharacterId, way: Direction) -> bool {
    let is_open = |here| is_open(world, here, way);
    left(world, who) > TIRED && world.room_of(who).is_some_and(is_open)
}

/// `CAN_GO`
fn is_open(world: &World, here: RoomId, way: Direction) -> bool {
    exit(world, here, way).is_some_and(|(exit, _)| !exit.flags.has(DoorFlags::CLOSED))
}

fn left(world: &World, who: CharacterId) -> i16 {
    world.character(who).map_or(0, |is| is.energy().movement())
}
