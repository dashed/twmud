//! What an hour does to everybody: hit points, mana and movement come back, and players get hungry,
//! thirsty and sober. It is `give_regens` in periodic.c, with `Phase::Regeneration`.
//!
//! How much comes back is in [`amounts`]. Hit points, mana, movement, and hunger with thirst and
//! drink each have their owner in the world, and change only through it.

use rules::position::Position;

use crate::calendar::{Clock, GameHours, Span, UnixTime};
use crate::fight::Most;
use crate::following;
use crate::sight::View;
use crate::skills::Skill;
use crate::telling::{Stage, Telling};
use crate::world::code::{Coded, ItemKind, Sector};
use crate::world::flags::RoomFlags;
use crate::world::live::{CharacterId, Condition, Energy, Kind, Place, RoomId, Slot, Wear, World};
use crate::world::trust;

use amounts::{Body, asleep};

pub mod amounts;

const AT_HOME: &str = "Being in your natural environment causes you to feel stronger.\n\r";

pub trait Scene: Stage + Clock {
    /// One more hour in which this player has not typed anything, as far as this goes: whoever does
    /// starts from 0 again. `check_idling` in comm.c.
    fn idles(&mut self, who: CharacterId);
}

/// An hour has begun, and everybody recovers, the one who came last into the world first.
pub fn hour(game: &mut impl Scene) {
    let mut turn = game.world().characters().next().map(|(who, _)| who);
    while let Some(who) = turn {
        one(game, who);
        turn = game.world().character_before(who);
    }
}

fn one(game: &mut impl Scene, who: CharacterId) {
    let leader = game.world().leader(who);
    if leader.is_some_and(|leader| game.world().zone_of(who) != game.world().zone_of(leader)) {
        following::stop(game, who);
    }
    let Some(body) = body(game, who, game.now()) else {
        return;
    };
    // Whoever lies there worse than stunned does not recover by themselves.
    if body.position.number() >= Coded::from(Position::Stunned).number() {
        recovers(game, who, &body, 1);
    }
    if !body.is_played() {
        return;
    }
    wear_down(game.world_mut(), who);
    if game.world().rank(who).trust < trust::DEMIGOD {
        game.idles(who);
    }
    let world = game.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    if let Some(sector) = room.map(|room| room.sector) {
        for (which, less) in appetite(sector) {
            if let Some(feels) = game.world_mut().gain_condition(who, which, -less) {
                game.tell(who, feels.words());
            }
        }
    }
}

/// The most that they can have: `hit_limit` in limits.c, which is also `GET_MAX_HIT`. 0 for whoever is
/// gone or nowhere.
pub fn most_hit_points(game: &impl Scene, who: CharacterId) -> i32 {
    most(game, who).hit_points
}

/// The most that they can have of each. Nothing for whoever is gone or nowhere.
pub fn most(game: &impl Scene, who: CharacterId) -> Most {
    body(game, who, game.now()).map_or_else(Most::default, |body| body.most())
}

/// They have all hit points, mana and movement that they can have where they are. Whoever is gone,
/// nowhere or down gets nothing.
pub fn is_well(game: &mut impl Stage, who: CharacterId, now: UnixTime) {
    let Some(body) = body(game, who, now) else {
        return;
    };
    let (world, most) = (game.world_mut(), body.most());
    world.recover(who, u64::MAX, most.hit_points);
    world.mana_comes_back(who, u32::MAX, most.mana);
    world.movement_comes_back(who, u32::MAX, most.movement);
}

/// `heal_fully` in fight.c. Mana and movement stay as they are.
pub(crate) fn heal_fully(world: &mut World, who: CharacterId, most: i32) {
    world.heal(who, i32::MAX, most);
}

/// Whatever they lack of this comes back, also to whoever is down, and nobody loses anything by it: `heal_fully`
/// in fight.c with `rest_fully` in limits.c.
pub fn lacks_nothing(world: &mut World, who: CharacterId, most: Most) {
    heal_fully(world, who, most.hit_points);
    world.mana_comes_back(who, u32::MAX, most.mana);
    world.movement_comes_back(who, u32::MAX, most.movement);
}

/// They have slept for so long in this room, where they are not any more, and recover twice as fast
/// as in the game: `enter_game` in interpreter.c.
pub fn rests(
    game: &mut impl Stage,
    who: CharacterId,
    room: RoomId,
    (from, to): (UnixTime, UnixTime),
) {
    let Some(hours) = asleep(GameHours::between(from, to)) else {
        return;
    };
    let Some(body) = body_in(game.world(), who, room, to) else {
        return;
    };
    let body = Body {
        position: Position::Sleeping.into(),
        ..body
    };
    let before = game.world().character(who).map(|is| {
        let (life, energy) = (is.life(), is.energy());
        Most {
            hit_points: life.hit_points(),
            mana: energy.mana(),
            movement: energy.movement(),
        }
    });
    // The server asks for mana first, but whoever sleeps draws only for hit points.
    recovers(game, who, &body, hours);
    if before != Some(body.most()) {
        game.tell(who, "You recovered while you rested.\n\r");
    }
}

fn recovers(game: &mut impl Stage, who: CharacterId, body: &Body, hours: u32) {
    let an_hour = body.an_hour(game.random());
    if an_hour.feels_at_home {
        game.tell(who, AT_HOME);
    }
    let (back, most) = (an_hour.times(hours), body.most());
    let world = game.world_mut();
    world.recover(who, back.hit_points, most.hit_points);
    let most = Energy::new(most.mana, most.movement);
    world.recover_energy(who, back.mana, back.movement, most);
}

/// They have back at once what an hour gives, or so much of it in percent. Unlike an hour, this takes
/// nothing from anybody, and it helps whoever lies there dying.
pub fn heals(game: &mut (impl Stage + Clock), who: CharacterId, percent: u32) {
    let now = game.now();
    let Some(lies) = body(game, who, now) else {
        return;
    };
    let part = |gain: u32| gain.saturating_mul(percent) / 100;
    let gain = lies.hit_gain(game.random());
    if gain.feels_at_home {
        game.tell(who, AT_HOME);
    }
    let points = i32::try_from(part(gain.points)).unwrap_or(i32::MAX);
    game.world_mut().heal(who, points, lies.most_hit_points());
    // They may stand by now, and get less of the rest than lying down.
    let Some(body) = body(game, who, now) else {
        return;
    };
    let mana = part(body.mana_gain(game.random()));
    let movement = part(body.movement_gain(game.random()));
    let world = game.world_mut();
    world.mana_comes_back(who, mana, body.most_mana());
    world.movement_comes_back(who, movement, body.most_movement());
}

/// What counts for how they recover, and for the most that they can have. None for whoever is gone or
/// nowhere.
pub fn body(game: &impl View, who: CharacterId, now: UnixTime) -> Option<Body> {
    let world = game.world();
    body_in(world, who, world.room_of(who)?, now)
}

/// As if they were in this room.
fn body_in(world: &World, who: CharacterId, room: RoomId, now: UnixTime) -> Option<Body> {
    let room = world.room(room)?;
    let mut body = unplaced(world, who, now)?;
    body.sector = room.sector;
    body.is_outside = !room.flags.has(RoomFlags::INDOORS);
    Some(body)
}

/// A client can ask about the limits before a body has reached a room.
pub(crate) fn limits(world: &World, who: CharacterId, now: UnixTime) -> Option<Most> {
    Some(unplaced(world, who, now)?.most())
}

/// Only gains depend on the surroundings. `body_in` fills them in before any gain.
fn unplaced(world: &World, who: CharacterId, now: UnixTime) -> Option<Body> {
    let is = world.character(who)?;
    let (affected, numbers) = (world.flags_of(who)?.affected, world.numbers_of(who)?);
    let has = |which| is.conditions().of(which);
    Some(Body {
        is_player: is.kind() == Kind::Player,
        flags: is.traits().flags,
        affected,
        position: is.life().position(),
        classes: world.classes_of(who)?,
        level: is.life().level(),
        race: is.traits().race,
        age: Span::between(UnixTime(numbers.born), now).years,
        constitution: world.abilities_of(who)?.constitution(),
        meditation: world.skill_of(who, Skill::Meditate).unwrap_or_default(),
        is_hungry: has(Condition::Full) == 0,
        is_thirsty: has(Condition::Quenched) == 0,
        sector: Sector::Inside.into(),
        is_outside: false,
        most_hit_points: numbers.most_hit_points,
        more_mana: numbers.more_mana,
        more_movement: numbers.more_movement,
    })
}

/// How much an hour in such a place takes, in the order in which the server does.
fn appetite(sector: Coded<Sector>) -> Vec<(Condition, i32)> {
    use Condition::{Drunk, Full, Quenched};
    match sector.known() {
        Some(Sector::WaterSwim | Sector::WaterNoSwim) => vec![(Full, 1), (Drunk, 1)],
        Some(Sector::Desert) => vec![(Full, 1), (Drunk, 2), (Quenched, 2)],
        Some(Sector::Mountain | Sector::Hills) => vec![(Full, 2), (Drunk, 2)],
        _ => vec![(Full, 1), (Drunk, 1), (Quenched, 1)],
    }
}

/// The light of a player burns down, and what they have on them gets older: `update_char_objects` in
/// handler.c.
fn wear_down(world: &mut World, who: CharacterId) {
    if let Some(light) = world
        .worn(who, Slot::Light)
        .and_then(|id| world.item_mut(id))
        && light.kind == ItemKind::Light.into()
        && light.values[2] > 0
    {
        light.values[2] -= 1;
    }
    let worn = Slot::ALL
        .into_iter()
        .filter_map(|slot| world.worn(who, slot));
    let worn = worn.map(|item| (item, Wear::Worn));
    let carried = world.items_in(Place::Carried(who));
    let carried = carried.map(|item| (item, Wear::Carried));
    let all: Vec<_> = worn.chain(carried).collect();
    for (item, by) in all {
        for item in world.with_all_inside(item) {
            world.wears(item, by);
        }
    }
}
