//! A monster hunts somebody: it follows them through the rooms until it has them, or enough of it.
//! The trail and the patience are the world's: [`World::begins_to_hunt`](crate::world::live::World::begins_to_hunt).
//! mobact.c, track.c.

use crate::doors;
use crate::movement;
use crate::peace::Peace;
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::flags::{DoorFlags, MonsterFlags};
use crate::world::live::trail::{Goal, Quarry, Range, Ways};
use crate::world::live::{CharacterId, Feeling, Trace};
use crate::world::number::Direction;

/// What other parts of the game do for a hunter.
pub trait Scene: movement::Scene + Peace {
    /// `who` strikes `whom`, which begins a fight: `hit`.
    fn strikes(&mut self, who: CharacterId, whom: CharacterId);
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
    if !begins || game.rank(whom).trust == 0 {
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

/// For how many turns a monster hunts somebody. The less it cares for good and evil, the longer.
fn patience(level: u8, alignment: i32) -> i16 {
    let level = u32::from(level);
    let more = level * 1000;
    let more = more.checked_div(alignment.unsigned_abs()).unwrap_or(0);
    // It stops at the most that there is: patch 0180.
    i16::try_from(level + more).unwrap_or(i16::MAX)
}

/// The turn of somebody who may be on a hunt: `MobHunt`. They go one room farther, or open the door
/// that is in their way. If that brings them to whom they hate, they strike.
pub fn turn(scene: &mut impl Scene, who: CharacterId) {
    if !scene.world_mut().hunts_on(who) {
        return;
    }
    let Some((direction, goal)) = look_for_the_trail(scene, who) else {
        return;
    };
    go(scene, who, direction);
    let world = scene.world();
    let there = world.room_of(who).filter(|room| goal.is_in(world, *room));
    if there.is_none() {
        return;
    }
    if let Quarry::Somebody(whom) = goal.quarry
        && world.feels(Feeling::Hate, who, whom)
    {
        attack(scene, who, whom);
    }
    scene.world_mut().stops_hunting(who);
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
fn go(scene: &mut impl Scene, who: CharacterId, direction: Direction) {
    let world = scene.world();
    let here = world.room_of(who).and_then(|room| world.room(room));
    let (Some(is), Some(here)) = (world.character(who), here) else {
        return;
    };
    let Some(exit) = &here.exits[direction] else {
        return;
    };
    if world.opponent(who).is_some() {
        return;
    }
    if !is.is_player() {
        // The end of a trail may have a way out into a room that does not exist.
        let there = world.find_room(exit.to).and_then(|room| world.room(room));
        let Some(there) = there else {
            return;
        };
        if is.traits().flags.has(MonsterFlags::STAY_ZONE) && there.zone != here.zone {
            return;
        }
    }
    if !exit.flags.has(DoorFlags::CLOSED) {
        movement::walk(scene, who, direction);
    } else if is.is_humanoid() && !exit.flags.has(DoorFlags::LOCKED) {
        doors::open(scene, who, direction);
    }
}

/// It sees whom it hates, and strikes, unless the room is peaceful: `FoundHated`.
fn attack(scene: &mut impl Scene, who: CharacterId, whom: CharacterId) {
    if scene.is_peaceful_around(who) {
        return scene.tell(who, "This room is too peaceful to fight in.\n\r");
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
    scene.strikes(who, whom);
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
