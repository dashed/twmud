//! Somebody runs against a door, until it gives way or they do: `do_doorbash` in skills.c. It is for a way
//! and not for somebody, so it is not in the table of feats.

use super::feats::BY_ONE_DRAW;
use super::table::Skill;
use super::user::Played;
use super::using::{Draw, Drawn, Scene, Trial, ask, learns_by_mistake};
use crate::commands::{Call, first_that_counts};
use crate::doors;
use crate::find::first_letters;
use crate::movement;
use crate::pulse::ROUND;
use crate::random::Random;
use crate::telling::{Act, Phrase, Telling, To};
use crate::world::code::Sector;
use crate::world::flags::{AffectFlags, DoorFlags};
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::Direction;
use crate::world::template::Exit;

const TRIAL: Trial = Trial {
    draw: Draw::KnownOfAHundred,
    ..BY_ONE_DRAW
};

/// Somebody types `doorbash`, and what comes of it happens.
pub(super) fn bash(stage: &mut impl Played, call: Call) {
    let me = stage.player();
    let Some(able) = ask(stage, call) else {
        return;
    };
    if let Some(why) = holds_back(stage.world(), me) {
        return stage.tell(me, why);
    }
    let (what, rest) = first_that_counts(able.argument());
    let (direction, _) = first_that_counts(rest);
    let way = match doors::find(stage.world(), me, &what, &direction) {
        Ok(way) => way,
        Err(why) => {
            stage.tell(me, &why.text(&what));
            return stage.act(&Act::new("$n looks around, bewildered.", me), To::Room);
        }
    };
    let Some(before) = Before::see(stage, me, way) else {
        return stage.tell(me, "Alas, you cannot go that way...\n\r");
    };
    if before.is_in_the_air && !flies(stage.world(), me) {
        return stage.tell(me, "You have no way of getting there!\n\r");
    }
    let text = Phrase::from("$n charges ").words(way.name().as_bytes());
    stage.act(&Act::new(text.then("wards."), me), To::Room);
    stage.tell(me, &format!("You charge {}wards.\n\r", way.name()));
    if !before.is_closed {
        return falls_into(stage, me, way, before.behind, 20);
    }
    stage.world_mut().pay_movement(me, 10);
    if before.holds {
        return is_stopped(stage, me, &before.wall);
    }
    match able.draw(stage, &TRIAL) {
        Drawn::Well => bursts(stage, me, way, &before),
        Drawn::Badly => {
            is_stopped(stage, me, &before.wall);
            learns_by_mistake(stage, me, Skill::DoorBash);
        }
    }
}

fn holds_back(world: &World, me: CharacterId) -> Option<&'static str> {
    let has = world.character(me)?.energy().movement();
    if has < 10 {
        Some("You don't have enough mobility to doorbash.\n\r")
    } else {
        world.mount(me).map(|_| "Yeah right... while mounted.\n\r")
    }
}

fn flies(world: &World, me: CharacterId) -> bool {
    let flags = world.flags_of(me).unwrap_or_default();
    flags.affected.has(AffectFlags::FLYING)
}

/// What is in this direction for whoever runs there.
struct Before {
    behind: RoomId,
    is_in_the_air: bool,
    is_closed: bool,
    /// Nothing opens it.
    holds: bool,
    /// What it is called while it is a door, and what it is for whoever runs into it in vain.
    door: Vec<u8>,
    wall: Vec<u8>,
}

impl Before {
    /// None if there is no room, or it is not for them.
    fn see(stage: &impl Played, me: CharacterId, way: Direction) -> Option<Before> {
        let world = stage.world();
        let exit = { world.room(world.room_of(me)?)? }.exits[way].as_ref()?;
        let behind = world.find_room(exit.to)?;
        if !movement::may_be_in(stage, me, behind) {
            return None;
        }
        let is_air = world.room(behind)?.sector.known() == Some(Sector::Air);
        let is = |flag| exit.flags.has(flag);
        Some(Before {
            behind,
            is_in_the_air: way == Direction::Up && is_air,
            is_closed: is(DoorFlags::CLOSED),
            holds: is(DoorFlags::LOCKED) && is(DoorFlags::PICKPROOF),
            door: doors::name(exit).to_vec(),
            wall: wall(exit).to_vec(),
        })
    }
}

/// Nobody learns from it that there is a door which is hidden.
fn wall(exit: &Exit) -> &[u8] {
    match first_letters(exit.keyword.as_bytes()) {
        b"" => b"barrier",
        b"secret" => b"wall",
        _ if exit.flags.has(DoorFlags::SECRET) => b"wall",
        name => name,
    }
}

fn is_stopped(stage: &mut impl Played, me: CharacterId, wall: &[u8]) {
    let own = [b"You slam against the ", wall, b" with no effect\n\r"].concat();
    stage.tell(me, &own);
    stage.tell(me, "OUCH!  That REALLY Hurt!\n\r");
    let text = Phrase::from("$n crashes against the ").words(wall);
    let text = text.then(" with no effect\n\r");
    stage.act(&Act::new(text, me), To::Room);
    let by = stage.random().number(1, 10) * 2;
    is_hurt(stage, me, by);
    stage.world_mut().stun(me);
}

/// It opens. Whoever is not quick enough to stop is in the next room.
fn bursts(stage: &mut impl Played, me: CharacterId, way: Direction, before: &Before) {
    let text = Phrase::from("$n slams into the ").words(&before.door);
    let text = text.then(", and it bursts open!");
    stage.act(&Act::new(text, me), To::Room);
    let own = [
        b"You slam into the ",
        &before.door[..],
        b", and it bursts open!\n\r",
    ]
    .concat();
    stage.tell(me, &own);
    doors::burst(stage, me, way);
    let by = stage.random().number(1, 5);
    is_hurt(stage, me, by);
    let quick = stage.world().abilities_of(me);
    let quick = quick.map_or(0, |abilities| i32::from(abilities.dexterity()));
    if stage.random().number(1, 20) > quick {
        return falls_into(stage, me, way, before.behind, 10);
    }
    stage.waits(ROUND);
    stage.world_mut().pay_movement(me, 5);
}

/// `costs` is what movement they have not paid yet. Whoever dies there does not.
fn falls_into(
    stage: &mut impl Played,
    me: CharacterId,
    way: Direction,
    behind: RoomId,
    costs: i32,
) {
    if movement::bursts_into(stage, me, way, behind) {
        stage.waits(3 * ROUND);
        stage.world_mut().pay_movement(me, costs);
    }
}

/// No door kills anybody: they keep 0 hit points at least.
fn is_hurt(stage: &mut impl Played, me: CharacterId, by: i32) {
    let world = stage.world_mut();
    let has = world.character(me).map_or(0, |me| me.life().hit_points());
    let death = world.hurt(me, by.min(has));
    debug_assert!(death.is_none(), "nobody dies who has a hit point or 0 left");
}
