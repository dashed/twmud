//! What an hour does to everybody: hit points, mana and movement come back, and players get hungry,
//! thirsty and sober. It is `give_regens` in periodic.c, with `Phase::Regeneration`.
//!
//! How much comes back is in [`amounts`]. Hit points, mana, movement, and hunger with thirst and
//! drink each have their owner in the world, and change only through it.

use rules::position::Position;

use crate::calendar::{GameHours, Span, UnixTime};
use crate::fight::Most;
use crate::following;
use crate::sight::{self, View};
use crate::skills::Skill;
use crate::telling::{Stage, Telling};
use crate::world::code::{Coded, ItemKind, Sector};
use crate::world::flags::RoomFlags;
use crate::world::live::{CharacterId, Condition, Energy, Kind, Place, RoomId, Slot, Wear, World};
use crate::world::number::ZoneNumber;

use amounts::Body;

pub mod amounts;

const AT_HOME: &str = "Being in your natural environment causes you to feel stronger.\n\r";

/// `TRUST_DEMIGOD`: from here on nobody minds how long somebody does nothing.
const DEMIGOD: i32 = 4;

pub trait Scene: Stage {
    fn now(&self) -> UnixTime;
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
    if leader.is_some_and(|leader| zone_of(game.world(), who) != zone_of(game.world(), leader)) {
        following::stop(game, who);
    }
    let Some(body) = body(game, who, game.now()) else {
        return;
    };
    // Whoever lies there worse than stunned does not recover by themselves.
    if body.position.number() >= Coded::from(Position::Stunned).number() {
        let gain = body.hit_gain(game.random());
        if gain.feels_at_home {
            game.tell(who, AT_HOME);
        }
        let mana = body.mana_gain(game.random());
        let movement = body.movement_gain(game.random());
        let world = game.world_mut();
        world.recover(who, gain.points, body.most_hit_points());
        let most = Energy::new(body.most_mana(), body.most_movement());
        world.recover_energy(who, mana, movement, most);
    }
    if !body.is_played() {
        return;
    }
    wear_down(game.world_mut(), who);
    let is = game.world().character(who);
    if is.is_some_and(|is| sight::trust(is, &game.world().rank(who)) < DEMIGOD) {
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
    body(game, who, game.now()).map_or_else(Most::default, |body| Most {
        hit_points: body.most_hit_points(),
        mana: body.most_mana(),
        movement: body.most_movement(),
    })
}

/// They have all hit points, mana and movement that they can have where they are. Whoever is gone,
/// nowhere or down gets nothing.
pub fn is_well(game: &mut impl Stage, who: CharacterId, now: UnixTime) {
    let Some(body) = body(game, who, now) else {
        return;
    };
    let world = game.world_mut();
    let most = body.most_hit_points();
    world.recover(who, most, most);
    let most = body.most_mana();
    world.mana_comes_back(who, most.unsigned_abs().into(), most);
    let most = body.most_movement();
    world.movement_comes_back(who, most.unsigned_abs().into(), most);
}

/// They have slept for so long in this room, where they are not any more, and recover twice as fast
/// as in the game: `enter_game` in interpreter.c.
pub fn rests(
    game: &mut impl Stage,
    who: CharacterId,
    room: RoomId,
    (from, to): (UnixTime, UnixTime),
) {
    let hours = GameHours::between(from, to).0;
    let body = body_in(game.world(), who, room, to).filter(|_| hours > 0);
    let Some(body) = body else {
        return;
    };
    let body = Body {
        position: Position::Sleeping.into(),
        ..body
    };
    let has = |world: &World| {
        let is = world.character(who)?;
        let (life, energy) = (is.life(), is.energy());
        Some((life.hit_points(), energy.mana(), energy.movement()))
    };
    let before = has(game.world());
    let in_all = |gain: u32| u32::try_from(i64::from(gain) * hours * 2).unwrap_or(u32::MAX);

    let mana = in_all(body.mana_gain(game.random()));
    let most = body.most_mana();
    game.world_mut().mana_comes_back(who, mana, most);
    let gain = body.hit_gain(game.random());
    if gain.feels_at_home {
        game.tell(who, AT_HOME);
    }
    let points = i64::from(gain.points) * hours * 2;
    let points = points.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
    let most = body.most_hit_points();
    game.world_mut().recover(who, points, most);
    let movement = in_all(body.movement_gain(game.random()));
    let most = body.most_movement();
    game.world_mut().movement_comes_back(who, movement, most);

    if has(game.world()) != before {
        game.tell(who, "You recovered while you rested.\n\r");
    }
}

fn zone_of(world: &World, who: CharacterId) -> Option<ZoneNumber> {
    Some(world.room(world.room_of(who)?)?.zone)
}

/// What counts for how they recover, and for the most that they can have. None for whoever is gone or
/// nowhere.
pub fn body(game: &impl View, who: CharacterId, now: UnixTime) -> Option<Body> {
    let world = game.world();
    body_in(world, who, world.room_of(who)?, now)
}

/// As if they were in this room.
fn body_in(world: &World, who: CharacterId, room: RoomId, now: UnixTime) -> Option<Body> {
    let is = world.character(who)?;
    let (affected, numbers) = (world.flags_of(who)?.affected, world.numbers_of(who)?);
    let room = world.room(room)?;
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
        sector: room.sector,
        is_outside: !room.flags.has(RoomFlags::INDOORS),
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
