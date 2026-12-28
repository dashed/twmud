//! `tele_event_proc` and `river_event_proc` in db.relate.c.
//! Neither asks whether the way is open to a walker.

use std::collections::{BTreeSet, VecDeque};

use super::{Arrives, come_into, together};
use crate::channels::log::all_gods_read;
use crate::fight;
use crate::random::Random;
use crate::sight::is_immortal;
use crate::telling::Telling;
use crate::world::flags::{AffectFlags, RoomFlags, TeleportFlags};
use crate::world::live::{CharacterId, Place, RoomId, RoomTimer, WhatMoves, World};
use crate::world::number::Direction;

/// The room's timer has gone off. Whoever enters it while this happens
/// still finds it armed. A replacement makes the old timer do nothing.
pub fn carries_on(game: &mut impl Arrives, timer: RoomTimer) {
    let Some((from, what)) = timer.due(game.world()) else {
        return;
    };
    let again = match what {
        WhatMoves::Teleport => sends_on(game, &timer, from),
        WhatMoves::River => river(game, &timer, from),
    };
    game.world_mut().finish_room_timer(timer, again);
}

/// The objects on the ground reach the other side first, one after
/// the other. The one that was on top is then at the bottom.
fn objects(world: &mut World, from: RoomId, to: RoomId) -> Option<()> {
    let items = world.items_in(Place::Room(from)).collect::<Vec<_>>();
    for item in items {
        world.put(item, Place::Room(to)).ok()?;
    }
    Some(())
}

fn sends_on(game: &mut impl Arrives, timer: &RoomTimer, from: RoomId) -> Option<i32> {
    let room = game.world().room(from)?;
    let tele = room.teleport?;
    let Some(to) = game.world().find_room(tele.to) else {
        let line = format!(
            "invalid teleport target ({}) from room {}",
            tele.to,
            room.number()
        );
        all_gods_read(game, &line);
        return None;
    };
    if from == to {
        all_gods_read(game, &format!("invalid teleport to self ({})", tele.to));
        return None;
    }
    let zone = game.world().room(to)?.zone;
    objects(game.world_mut(), from, to)?;
    // A teleport takes the next person at the head of the room. When
    // the other side wakes, its reset can put someone new at the front.
    // Take the list again just that once, skipping anyone already tried
    // even if they came back, or could not leave.
    let mut waiting = game.world().people(from).collect::<VecDeque<_>>();
    let mut before = game.world().is_asleep(zone).then(BTreeSet::new);
    together(game, |game| {
        while let Some(who) = waiting.pop_front() {
            let world = game.world();
            if world.room_of(who) != Some(from) {
                continue;
            }
            timer.due(world)?;
            let target = world.room(from)?.teleport?.to;
            let to = world.find_room(target).filter(|to| *to != from)?;
            let entered = come_into(game, who, to);
            let world = game.world();
            if let Some(sent) = &mut before {
                sent.insert(who);
                if world.is_open(zone) {
                    waiting = world.people(from).filter(|id| !sent.contains(id)).collect();
                    before = None;
                }
            }
            if entered.is_err() {
                continue;
            }
            if timer.due(world).is_some()
                && world.room_of(who) == Some(to)
                && world.room(from)?.teleport?.flags.has(TeleportFlags::LOOK)
            {
                game.look(who);
            }
            let world = game.world();
            if world.room_of(who) == Some(to)
                && world
                    .room(to)
                    .is_some_and(|room| room.flags.has(RoomFlags::DEATH))
                && world
                    .character(who)
                    .is_some_and(|is| !is_immortal(is, &world.rank(who)))
            {
                game.die(who);
            }
        }
        Some(())
    })?;
    timer.due(game.world())?;
    let flags = game.world().room(from)?.teleport?.flags;
    if flags.has(TeleportFlags::RANDOM) {
        Some(game.random().number(1, 10) * 100)
    } else {
        None
    }
}

fn downstream(world: &World, from: RoomId, direction: i8) -> Result<(Direction, RoomId), String> {
    let Some(way) = Direction::from_number(direction.into()) else {
        return Err(format!("bad dir {direction}"));
    };
    let exit = world.room(from).and_then(|room| room.exits[way].as_ref());
    let Some(exit) = exit else {
        return Err(format!("no exit {direction}"));
    };
    let Some(to) = world.find_room(exit.to) else {
        return Err(format!("no destination {}", exit.to));
    };
    if from == to {
        return Err("it flows into itself".to_owned());
    }
    Ok((way, to))
}

/// Whoever flies stays. A rider waits for the mount. When that mount
/// drifts the rider goes with it, even a rider who could fly.
fn drifts(world: &World, who: CharacterId, from: RoomId) -> bool {
    world.room_of(who) == Some(from)
        && world.mount(who).is_none()
        && world
            .flags_of(who)
            .is_some_and(|is| !is.affected.has(AffectFlags::FLYING))
}

fn river(game: &mut impl Arrives, timer: &RoomTimer, from: RoomId) -> Option<i32> {
    let room = game.world().room(from)?;
    let water = room.current().filter(|water| water.speed > 0)?;
    let (way, to) = match downstream(game.world(), from, water.direction) {
        Ok(pair) => pair,
        Err(why) => {
            let line = format!("ILLEGAL RIVER ({}): {why}", room.number());
            all_gods_read(game, &line);
            timer.still_water(game.world_mut());
            return None;
        }
    };
    objects(game.world_mut(), from, to)?;
    let line = format!("You drift {}\n\r", way.name());
    let people = game.world().people(from).collect::<Vec<_>>();
    let mut waiting = people.iter().copied().collect::<BTreeSet<_>>();
    for who in people {
        timer.due(game.world())?;
        if !drifts(game.world(), who, from) {
            continue;
        }
        together(game, |game| {
            let mut next = Some(who);
            // The rider may have come first in the list. A look can
            // part the pair, or bring either of them back.
            while let Some(one) = next {
                let world = game.world();
                if timer.due(world).is_none()
                    || world.room_of(one) != Some(from)
                    || world.room(to).is_none()
                    || !waiting.remove(&one)
                {
                    break;
                }
                if world.opponent(one).is_some() {
                    fight::stop(game, one);
                }
                game.tell(one, &line);
                if come_into(game, one, to).is_err() {
                    break;
                }
                game.look(one);
                if game.world().room_of(one) != Some(to) {
                    break;
                }
                next = game.world().rider(one);
            }
        });
    }
    // Anybody left keeps the river going, even a monster or a flyer.
    let world = game.world();
    timer.due(world)?;
    world.people(from).next()?;
    Some(i32::from(world.room(from)?.river.unwrap_or_default().speed))
}
