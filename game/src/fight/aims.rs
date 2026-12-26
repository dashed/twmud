//! Whom somebody fights, when somebody else has a hand in it: whoever takes the place of a friend, makes
//! two others fight each other, or comes from behind. What is read of it stands with the skills, in
//! `skills::fighters`, but for whoever is told by [`begin`](super::begin) and [`stop`].
//!
//! Each of the two is out of the fight that they had before they are in the new one. So nobody is
//! left who fights somebody and is counted twice, or not at all, among those who attack that one.

use std::ops::RangeInclusive;

use super::behind::{Stab, infuriates};
use super::stop;
use crate::pulse::ROUND;
use crate::sight::can_see;
use crate::skills::Skill;
use crate::slot::Slot;
use crate::spells::working::Magic;
use crate::world::flags::Immunities;
use crate::world::live::{CharacterId, Gone, Here, World};

/// What a weapon does with which one can stab somebody from behind.
pub(crate) const STABS: RangeInclusive<i32> = 5..=9;

/// The kind of blows of the weapon in their hand.
pub(crate) fn weapon_kind(world: &World, who: CharacterId) -> Option<i32> {
    let weapon = world.item(world.worn(who, Slot::Wielded)?)?;
    Some(weapon.values[3])
}

/// Whether somebody holds a weapon for that.
pub(crate) fn can_stab(world: &World, who: CharacterId) -> bool {
    weapon_kind(world, who).is_some_and(|kind| STABS.contains(&kind))
}

/// All in the room of somebody, and themselves. Whoever came last is first.
pub(crate) fn people_around(world: &World, who: CharacterId) -> impl Iterator<Item = CharacterId> {
    let room = world.room_of(who).into_iter();
    room.flat_map(|room| world.people(room))
}

/// The first one in the room of the actor who fights somebody.
pub(crate) fn attacker(
    world: &World,
    actor: CharacterId,
    whom: CharacterId,
) -> Option<CharacterId> {
    people_around(world, actor).find(|one| world.opponent(*one) == Some(whom))
}

/// Somebody fights somebody from now on, whomever they fought before.
pub(crate) fn faces(stage: &mut impl Magic, who: CharacterId, whom: CharacterId) {
    out_of_it(stage, who);
    stage.attacks(who, whom);
}

/// Somebody is to fight somebody. Whoever fights already goes on with that, as if they had not been
/// asked: whoever runs the server reads that something is wrong, as in the server in C++.
pub(crate) fn provokes(stage: &mut impl Magic, whom: CharacterId, by: CharacterId) {
    stage.attacks(whom, by);
}

/// Who fights nobody is not told to stop: whoever sits or sleeps would get up by that.
fn out_of_it(stage: &mut impl Magic, who: CharacterId) {
    if stage.world().opponent(who).is_some() {
        stop(stage, who);
    }
}

/// Somebody takes the place of a friend against the first who fights them here: `do_rescue`.
pub(crate) fn relieves(stage: &mut impl Magic, actor: CharacterId, friend: CharacterId) {
    let Some(enemy) = attacker(stage.world(), actor, friend) else {
        return;
    };
    if stage.world().opponent(friend) == Some(enemy) {
        stop(stage, friend);
    }
    out_of_it(stage, enemy);
    out_of_it(stage, actor);
    stage.attacks(actor, enemy);
    stage.attacks(enemy, actor);
}

/// Whoever fights somebody of the actor's group here fights the actor from now on, who does not
/// strike back by it. Each time the actor is a bit more like those whom they help, and less like those
/// whom they help against: `do_heroic_rescue`.
pub(crate) fn relieves_all<S: Magic>(
    stage: &mut S,
    actor: CharacterId,
    mut tells: impl FnMut(&mut S, CharacterId),
) {
    let all: Vec<_> = people_around(stage.world(), actor).collect();
    for enemy in all {
        let world = stage.world();
        let Some(friend) = world.opponent(enemy) else {
            continue;
        };
        let is_ours = |who| world.are_grouped(actor, who);
        if friend == actor || is_ours(enemy) || !is_ours(friend) {
            continue;
        }
        tells(stage, friend);
        stop(stage, friend);
        stop(stage, enemy);
        stage.attacks(enemy, actor);
        let world = stage.world_mut();
        let stands = |who| world.character(who).map_or(0, |is| is.traits().alignment);
        let by = (stands(friend) - stands(enemy) / 2) / 50;
        world.leans(actor, by);
        world.holds_back(friend, 2 * ROUND);
    }
}

/// Whomever somebody fights is made to fight another one, and the one who has done that is out of it:
/// `do_divert`. Each of the two goes on with a fight that they have already.
pub(crate) fn diverts(stage: &mut impl Magic, actor: CharacterId, to: CharacterId) {
    let Some(enemy) = stage.world().opponent(actor) else {
        return;
    };
    if stage.world().opponent(enemy) == Some(actor) {
        stop(stage, enemy);
    }
    stop(stage, actor);
    stage.attacks(to, enemy);
    stage.attacks(enemy, to);
}

/// Somebody has come behind whom they stab, and perhaps `circles` around them in a fight: `do_backstab`.
pub(crate) fn stabs(stage: &mut impl Magic, who: CharacterId, whom: CharacterId, circles: bool) {
    // Both are as they were before the fight, in which nobody hides.
    let is_busy = stage.world().opponent(whom).is_some();
    let sees_them = can_see(stage, whom, who);
    faces(stage, who, whom);

    let world = stage.world();
    let stab = Stab {
        circles,
        has_learned: world.skill_of(who, Skill::Backstab).unwrap_or(0) > 0,
        is_awake: world.is_awake(whom),
        is_busy,
        sees_them,
    };
    let attackers = world.attackers(whom).count() as i32;
    let comes = stab.comes_to(attackers, |by, more| is_safe(stage, whom, who, by, more));
    let Some((blow, tires)) = comes else {
        return;
    };
    stage.world_mut().pay_movement(who, tires);
    // Either may be gone by it. Whatever comes next asks who fights whom.
    let _: Result<Here, Gone> = stage.strikes(who, whom, blow);
}

fn is_safe(
    stage: &mut impl Magic,
    whom: CharacterId,
    who: CharacterId,
    by: Skill,
    bonus: i32,
) -> bool {
    let escape = stage
        .world()
        .escape(whom, who, by, bonus, Immunities::default());
    escape.comes(stage.random())
}

/// Whether somebody who was struck from behind turns on whoever did it. Nobody can who is held.
pub(crate) fn is_infuriated(stage: &mut impl Magic, who: CharacterId) -> bool {
    let world = stage.world();
    let attackers = world.attackers(who).count() as i32;
    world.captor(who).is_none() && infuriates(attackers, stage.random())
}
