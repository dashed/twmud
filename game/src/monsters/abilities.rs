//! What a monster can do in its turn besides walking and blows: spells and skills, as a player has them.
//! It is `do_abilities` in engine.c, on which 37 of the procedures that are compiled in rest.
//!
//! Each of them is only a table of [`Abilities`]. [`turn`] goes through its sets, asks of each thing
//! in them how much [use](judging) it is now, and does the best one. Whether a spell comes off
//! is chance, and it costs mana either way.
//!
//! A turn does one thing at most: it ends with the first set in which anything is of use. Some that sits
//! or rests has to stand up first, and that is all that it does then.

use crate::calendar::Clock;
use crate::channels::Listening;
use crate::class::Class;
use crate::fight::{Most, gets_up};
use crate::peace::Peace;
use crate::random::Random;
use crate::recovery::amounts::{most_mana, most_movement};
use crate::sight::View;
use crate::skills::{Known, NOBODY, Skill, Targets};
use crate::sounds::is_deaf;
use crate::spells::working::{Magic, is_god};
use crate::world::flags::{AffectFlags, RoomFlags};
use crate::world::live::{CharacterId, Gone, World};
use rules::position::Position;

use super::Procedure;
use super::prey::Prey;
use choice::Merit;

mod choice;
mod doing;
mod judging;
mod reckoning;
pub mod table;

pub use doing::{NotHere, goes_off};
pub use judging::worth;
pub use table::{Abilities, Start};

/// What a monster asks of the rest of the game to do all this.
pub trait Scene: Magic + Peace + Listening + Clock {
    fn most(&self, who: CharacterId) -> Most;
    /// It does this now, and what it is for may be itself: [`goes_off`] with it as the one who acts. That
    /// takes what a skill costs, and for a spell nothing yet.
    fn sets_off(&mut self, who: CharacterId, what: Skill, on: CharacterId);
}

/// What a monster of this kind begins with, as it is made: `init_atts` and `init_skills`.
pub fn begins(world: &mut World, who: CharacterId, with: Start) {
    let Some(is) = world.character(who) else {
        return;
    };
    let (level, flags, race) = (is.life().level(), is.traits().flags, is.traits().race);
    world.grants_energy(who, with.mana.at(level), with.movement.at(level));
    let numbers = world.numbers_of(who).unwrap_or_default();
    // It has no class yet, so it has less mana than there is room for a moment later.
    let mana = most_mana(
        &world.classes_of(who).unwrap_or_default(),
        numbers.more_mana,
    );
    let more = numbers.more_movement;
    let movement = most_movement(more.into(), more, flags, race);
    world.mana_comes_back(who, u32::MAX, mana);
    world.movement_comes_back(who, u32::MAX, movement);
    for class in with.classes {
        world.takes_up(who, *class, |what| knows(*class, level, what));
    }
}

/// How well a monster of this class and level can do something, if it can.
fn knows(class: Class, level: u8, what: Skill) -> Option<Known> {
    let terms = what.terms();
    let known = Known(if is_spell(what) { 90 } else { 95 });
    (level >= terms.levels.of(class)).then_some(known)
}

/// What it does in its turn. [`Procedure::GoesOn`] if there is nothing of use.
pub fn turn(scene: &mut impl Scene, who: CharacterId, with: &Abilities) -> Result<Procedure, Gone> {
    let does = !is_kept_from_it(scene.world(), who) && does_something(scene, who, with);
    let here = scene.world().still_there(who)?;
    Ok(if does {
        Procedure::Everything(here)
    } else {
        Procedure::GoesOn(here)
    })
}

/// It obeys somebody, lies there or cannot move.
fn is_kept_from_it(world: &World, who: CharacterId) -> bool {
    let is = world.character(who);
    let flags = world.flags_of(who).unwrap_or_default();
    is.is_none_or(|is| is.life().position().number() < Position::Resting as i8)
        || flags
            .affected
            .has(AffectFlags::CHARM.with(AffectFlags::PARALYSIS))
}

/// Whether it has done anything.
fn does_something(scene: &mut impl Scene, who: CharacterId, with: &Abilities) -> bool {
    let enemy = enemy_of(scene, who);
    let sets = match enemy {
        Some(_) if stands_up(scene, who) => return true,
        Some(_) => with.in_fight,
        // A hunt goes on instead.
        None if scene.world().hunt_of(who).is_some() => return false,
        None => with.in_peace,
    };
    for set in sets {
        let (able, merits) = of_use(scene, who, enemy, set);
        if able.is_empty() {
            continue;
        }
        if !stands_up(scene, who)
            && let Some(place) = choice::best(&merits, scene.random())
        {
            tries(scene, who, able[place], enemy);
        }
        return true;
    }
    enemy.is_none() && stands_up(scene, who)
}

/// Whom it fights, or would attack if it could: `FindVictim`.
pub fn enemy_of(scene: &impl View, who: CharacterId) -> Option<CharacterId> {
    let opponent = scene.world().opponent(who);
    opponent.or_else(|| Prey::Players.find(scene, who))
}

/// Whether it was sitting or resting, and is up now.
fn stands_up(scene: &mut impl Scene, who: CharacterId) -> bool {
    let is = scene.world().character(who);
    let sits = is.is_some_and(|is| is.life().position().number() < Position::Fighting as i8);
    if sits {
        gets_up(scene, who);
    }
    sits
}

/// What it can do of a set, as far as that is of use now, and how good each of it is.
fn of_use(
    scene: &mut impl Scene,
    who: CharacterId,
    enemy: Option<CharacterId>,
    set: &[Skill],
) -> (Vec<Skill>, Vec<Merit>) {
    if set.contains(&Skill::Disarm) {
        begins_to_disarm(scene, who, enemy);
    }
    let can = |what: Skill| {
        let worth = if is_able(scene, who, what) {
            worth(scene, who, enemy, what)
        } else {
            0
        };
        Some((what, Merit::new(worth, least_level(what))?))
    };
    set.iter().copied().filter_map(can).unzip()
}

/// A monster that sees a weapon in the hand of its enemy knows from then on how to strike it away,
/// whatever its level is, and no better than this: `logic_disarm`.
fn begins_to_disarm(scene: &mut impl Scene, who: CharacterId, enemy: Option<CharacterId>) {
    let could = is_able(scene, who, Skill::Disarm)
        && enemy.is_some_and(|enemy| judging::could_disarm(scene.world(), who, enemy));
    if could {
        scene.world_mut().is_given(who, Skill::Disarm, Known(90));
    }
}

/// Whether nothing keeps it from this here: enough mana, the room, and for a player in this shape what
/// they have learned. A monster can do all that its table has.
fn is_able(scene: &impl Scene, who: CharacterId, what: Skill) -> bool {
    let world = scene.world();
    let Some(is) = world.character(who) else {
        return false;
    };
    let is_kept_by_the_room = || {
        let room = world.room_of(who).and_then(|room| world.room(room));
        let has_no_magic = room.is_some_and(|room| room.flags.has(RoomFlags::NO_MAGIC));
        is_deaf(world, who) || has_no_magic && !is_god(scene, who)
    };
    let terms = what.terms();
    i32::from(is.energy().mana()) >= terms.mana.into()
        && !(terms.targets.has(Targets::VIOLENT) && scene.is_peaceful_around(who))
        && !(is_spell(what) && is_kept_by_the_room())
        && !(is.is_player() && known(world, who, what) == 0)
}

/// The lowest level at which any class learns it: `bestlevel` in engine.c.
pub(super) fn least_level(what: Skill) -> u8 {
    let levels = what.terms().levels.0;
    levels.into_iter().fold(NOBODY, u8::min)
}

/// A spell may fail, and costs half of its mana then.
fn tries(scene: &mut impl Scene, who: CharacterId, what: Skill, enemy: Option<CharacterId>) {
    let on = match enemy {
        Some(enemy) if is_for_the_enemy(what) => enemy,
        _ => who,
    };
    let mana = i32::from(what.terms().mana);
    if !is_spell(what) {
        scene.sets_off(who, what, on);
    } else if scene.random().number(1, 101) <= known(scene.world(), who, what).into() {
        scene.sets_off(who, what, on);
        scene.world_mut().pay_mana(who, mana);
    } else {
        scene.world_mut().pay_mana(who, mana / 2);
    }
}

fn is_for_the_enemy(what: Skill) -> bool {
    what.terms().targets.has(Targets::VIOLENT) || what == Skill::DispelMagic
}

fn known(world: &World, who: CharacterId, what: Skill) -> u8 {
    world.skill_of(who, what).unwrap_or(0)
}

fn is_spell(what: Skill) -> bool {
    !what.terms().targets.has(Targets::SKILL)
}
