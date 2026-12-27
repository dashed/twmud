//! A monster hunts somebody: it follows them through the rooms until it has them, or enough of it.
//! The trail and the patience are the world's: [`World::begins_to_hunt`](crate::world::live::World::begins_to_hunt).
//! mobact.c, track.c.

mod named;
pub(crate) use named::seek;
pub use named::{Tracking, kneel, path};

use crate::commands::whole;
use crate::doors;
use crate::fight::{Blow, Strikes};
use crate::find::{self, People, Things, Wanted};
use crate::movement;
use crate::peace::Peace;
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::flags::{DoorFlags, MonsterFlags};
use crate::world::live::trail::{Goal, Quarry, Range, Ways};
use crate::world::live::{
    Character, CharacterId, Feeling, Gone, Here, ItemId, RoomId, Trace, World,
};
use crate::world::number::{Direction, RoomNumber};
use crate::world::template::{Exit, Room};

/// For how many turns somebody follows a trail on which a program sends them.
const PATIENCE_OF_PROGRAMS: i16 = 250;
/// And if they look for the trail themselves.
const PATIENCE_OF_TRACKERS: i16 = 10_000;
/// `MAX_ROOMS`
const AS_FAR_AS_IT_GETS: i32 = 10_000;

/// What other parts of the game do for a hunter.
pub trait Scene: movement::Scene + Peace + Strikes {}

impl<S: movement::Scene + Peace + Strikes> Scene for S {}

/// do_move once the hunter has chosen a direction. The choice, the
/// door and the room beyond it all belong to go_direction.
pub trait Walks: Stage {
    fn walks(&mut self, who: CharacterId, way: Direction);
}

impl<S: movement::Scene> Walks for S {
    fn walks(&mut self, who: CharacterId, way: Direction) {
        movement::walk(self, who, way);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    FollowsTrail,
    ByItself,
}

/// Replace an earlier trail with the path to this room. The wraith
/// keeps its patience, but takes an ordinary step as in Ringwraith.
pub(crate) fn sets_out(
    scene: &mut impl Walks,
    who: CharacterId,
    there: Option<RoomId>,
    range: Range,
) -> Result<Option<Here>, Gone> {
    let world = scene.world_mut();
    let trail = world.room_of(who).zip(there).and_then(|(from, to)| {
        crate::world::live::trail::Trail::find(world, from, Quarry::Room(to), range)
    });
    let Some(way) = world.follows_trail(who, trail) else {
        return Ok(None);
    };
    go(scene, who, way).map(Some)
}

/// `who` begins to hunt `whom`, if they hunt nobody yet: `SetHunting`. The more different the two are,
/// the farther away it finds them, and twice as far if it hates them.
pub fn begin(game: &mut impl Stage, who: CharacterId, whom: CharacterId) {
    let world = game.world();
    if world.hunt_of(who).is_some() {
        return;
    }
    let (Some(is), Some(them)) = (world.character(who), world.character(whom)) else {
        return;
    };
    let alignment = is.traits().alignment;
    let mut apart = them.traits().alignment.abs_diff(alignment);
    if world.feels(Feeling::Hate, who, whom) {
        apart = apart.saturating_mul(2);
    }
    let range = Range {
        ways: Ways {
            closed_doors: true,
            other_zones: false,
        },
        rooms: i32::try_from(apart).unwrap_or(i32::MAX).max(50),
    };
    let patience = patience(is.life().level(), alignment);
    let world = game.world_mut();
    world.takes_on(who, MonsterFlags::ROAM);
    let begins = world.begins_to_hunt(who, Quarry::Somebody(whom), range, patience);
    if !begins || game.world().rank(whom).trust == 0 {
        return;
    }
    let world = game.world();
    let name = world
        .character(who)
        .map(|is| is.about().short_description.clone());
    let room = world.room_of(who).and_then(|room| world.room(room));
    if let Some((name, room)) = name.zip(room) {
        let (name, room) = (name.as_bytes(), room.name.as_bytes());
        let text = [b">>", name, b" is hunting you from ", room, b"\n\r"].concat();
        game.tell(whom, &text);
    }
}

/// A program sends somebody after `whom`. They look as far as whoever [begins](begin) by themselves,
/// but whatever they hunt, they are as patient as programs have it.
pub fn is_sent_after(game: &mut impl Stage, who: CharacterId, whom: CharacterId) {
    begin(game, who, whom);
    game.world_mut().is_patient(who, PATIENCE_OF_PROGRAMS);
}

/// What a program sends a hunter to find, also through other zones.
pub enum Destination {
    Room(RoomNumber),
    Item(ItemId),
}

/// SetHuntRoom and SetHuntObj give the same number of turns even when
/// the room no longer exists or the item is in no room.
pub fn is_sent_to(world: &mut World, who: CharacterId, to: Destination) {
    let room: Option<RoomId> = match to {
        Destination::Room(number) => world.find_room(number),
        Destination::Item(item) => world.room_around(item),
    };
    let Some(room) = room else {
        return world.is_patient(who, PATIENCE_OF_PROGRAMS);
    };
    room_trail(world, who, room, AS_FAR_AS_IT_GETS, PATIENCE_OF_PROGRAMS);
}

/// A special sends a monster to this room. Even a failed search sets
/// its patience. It keeps an existing trail to the same destination.
pub(crate) fn track_to_room(
    world: &mut World,
    who: CharacterId,
    to: crate::world::number::RoomNumber,
    depth: i16,
) {
    let Some(room) = world.find_room(to) else {
        end(world, who, End::Trail);
        world.is_patient(who, depth);
        return;
    };
    if world
        .hunt_of(who)
        .is_some_and(|hunt| hunt.trail().goal().end == room)
    {
        return;
    }
    room_trail(world, who, room, i32::from(depth), depth);
}

fn room_trail(world: &mut World, who: CharacterId, room: RoomId, rooms: i32, patience: i16) {
    let range = Range {
        ways: Ways {
            closed_doors: true,
            other_zones: true,
        },
        rooms,
    };
    world.begins_to_hunt(who, Quarry::Room(room), range, patience);
}

/// StopTracking is the one end which takes away the remaining turns as well.
pub enum End {
    Trail,
    Tracking,
}

pub fn end(world: &mut World, who: CharacterId, what: End) {
    world.stops_hunting(who);
    if let End::Tracking = what {
        world.is_patient(who, 0);
    }
}

/// What the program of a tracker names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tracked {
    Somebody,
    Something,
}

/// A program has somebody look for a trail, in their own zone: `do_mptrackgo`. Whoever follows one
/// already goes on with that, whatever the name is, and has new patience if none was left. A trail to
/// something leads to the room where it is now.
pub fn track(game: &mut impl Stage, who: CharacterId, tracked: Tracked, argument: &[u8]) {
    if game.world().patience_left(who) == Some(0) {
        game.world_mut().is_patient(who, PATIENCE_OF_TRACKERS);
    }
    if look_for_the_trail(game, who).is_some() {
        return;
    }
    let wanted = Wanted::read(whole(argument));
    let quarry = match tracked {
        Tracked::Somebody => {
            let one = find::person(game, who, wanted, People::HereOrInTheWorld);
            one.map(|one| Some(Quarry::Somebody(one)))
        }
        Tracked::Something => {
            let one = find::item(game, who, wanted, Things::Anywhere);
            one.map(|one| game.world().room_around(one).map(Quarry::Room))
        }
    };
    let Some(quarry) = quarry else {
        return game.tell(who, "You are unable to find traces of one.\n\r");
    };
    let range = Range {
        ways: Ways {
            closed_doors: true,
            other_zones: false,
        },
        rooms: AS_FAR_AS_IT_GETS,
    };
    let world = game.world_mut();
    if let Some(quarry) = quarry {
        world.begins_to_hunt(who, quarry, range, PATIENCE_OF_TRACKERS);
    } else {
        // Even a thing in no room, such as a lot at auction, was found by name.
        world.is_patient(who, PATIENCE_OF_TRACKERS);
    }
}

/// For how many turns a monster hunts somebody. The less it cares for good and evil, the longer.
fn patience(level: u8, alignment: i32) -> i16 {
    let level = u32::from(level);
    let more = level * 1000;
    let more = more.checked_div(alignment.unsigned_abs()).unwrap_or(0);
    // It stops at the most that there is: patch 0180.
    i16::try_from(level + more).unwrap_or(i16::MAX)
}

/// The turn of somebody who may be on a hunt: `MobHunt`. They go one room farther, or open the door
/// that is in their way. If that brings them to whom they hate, they strike. Whether they are still
/// there.
pub fn turn(scene: &mut impl Scene, who: CharacterId) -> Result<Here, Gone> {
    if !scene.world_mut().hunts_on(who) {
        return scene.world().still_there(who);
    }
    let Some((direction, goal)) = look_for_the_trail(scene, who) else {
        return scene.world().still_there(who);
    };
    let here = go_direction(scene, who, direction, Step::FollowsTrail)?;
    let world = scene.world();
    let there = world.room_of(who).filter(|room| goal.is_in(world, *room));
    if there.is_none() {
        return Ok(here);
    }
    if let Quarry::Somebody(whom) = goal.quarry
        && world.feels(Feeling::Hate, who, whom)
    {
        attack(scene, who, whom)?;
    }
    end(scene.world_mut(), who, End::Trail);
    Ok(here)
}

/// Whoever hunts reads which way the trail goes on, or that the hunt is over, and why: `track`.
pub fn look_for_the_trail(game: &mut impl Stage, who: CharacterId) -> Option<(Direction, Goal)> {
    match game.world_mut().looks_for_the_trail(who)? {
        Trace::Found => game.tell(who, "##You have found your target!\n\r"),
        Trace::Lost => game.tell(who, "##You have lost the trail.\n\r"),
        Trace::Leads(direction, goal) => {
            let text = format!("##You see a faint trail to the {}\n\r", direction.name());
            game.tell(who, &text);
            return Some((direction, goal));
        }
    }
    None
}

/// A hunter goes this way, or opens the door there: `go_direction`. Whoever has to stay in their zone
/// does, and whoever fights stays where they are. Only a humanoid opens doors, and none that is locked.
/// Whether they are still there.
pub(crate) fn go(
    scene: &mut impl Walks,
    who: CharacterId,
    direction: Direction,
) -> Result<Here, Gone> {
    go_direction(scene, who, direction, Step::ByItself)
}

/// Only MobHunt can lead a monster into a room closed to monsters.
fn go_direction(
    scene: &mut impl Walks,
    who: CharacterId,
    direction: Direction,
    step: Step,
) -> Result<Here, Gone> {
    let world = scene.world();
    let here = world.room_of(who).and_then(|room| world.room(room));
    let exit = here.and_then(|here| here.exits[direction].as_ref());
    if let (Some(is), Some(here), Some(exit)) = (world.character(who), here, exit)
        && world.opponent(who).is_none()
        && (is.is_player() || stays_near(world, is, here, exit, step))
    {
        if !exit.flags.has(DoorFlags::CLOSED) {
            scene.walks(who, direction);
        } else if is.is_humanoid() && !exit.flags.has(DoorFlags::LOCKED) {
            doors::open(scene, who, direction);
        }
    }
    scene.world().still_there(who)
}

/// A monster goes only to a room that is there, and, if it has to stay in its zone, in no other one. The
/// end of a trail may have a way out into a room that does not exist.
fn stays_near(world: &World, is: &Character, here: &Room, exit: &Exit, step: Step) -> bool {
    let there = world.find_room(exit.to).and_then(|room| world.room(room));
    let stays = is.traits().flags.has(MonsterFlags::STAY_ZONE);
    there.is_some_and(|there| {
        (step == Step::FollowsTrail || !there.flags.has(crate::world::flags::RoomFlags::NO_MOB))
            && (!stays || there.zone == here.zone)
    })
}

/// It sees whom it hates, and strikes, unless the room is peaceful: `FoundHated`. Whether it is still
/// there.
pub(crate) fn attack(
    scene: &mut impl Scene,
    who: CharacterId,
    whom: CharacterId,
) -> Result<Here, Gone> {
    if scene.is_peaceful_around(who) {
        scene.tell(who, "This room is too peaceful to fight in.\n\r");
        return scene.world().still_there(who);
    }
    let is_humanoid = scene
        .world()
        .character(who)
        .is_some_and(|is| is.is_humanoid());
    let texts = match is_humanoid {
        true => [
            "You see $N and fumes with rage...",
            "$n sees $N and fumes with rage...",
            "$n sees you and fumes with rage...",
        ],
        false => [
            "You growl ferociously at $N...",
            "$n growls ferociously at $N...",
            "$n growls ferociously at you...",
        ],
    };
    for (text, to) in texts.into_iter().zip([To::Actor, To::Room, To::Other]) {
        let act = Act::new(Phrase::from(text), who).towards(whom).hidden();
        scene.act(&act, to);
    }
    scene.strikes(who, whom, Blow::Plain)
}

#[cfg(kani)]
mod proofs {
    use super::patience;

    #[kani::proof]
    fn a_hunt_lasts_a_turn_for_each_level() {
        let (level, alignment) = (kani::any(), kani::any());
        let turns = patience(level, alignment);
        kani::cover!(turns == i16::MAX, "more than there can be");
        kani::cover!(turns == level.into() && level > 0, "one who cares");
        assert!(turns >= level.into());
    }
}
