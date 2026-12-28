//! What monsters do by themselves: they help each other, hunt, wander, flee, attack, and are heard.
//! `check_mobile_activity` in mobact.c, with [`Phase::Monsters`](crate::pulse::Phase::Monsters).
//!
//! A monster has a turn every 30 pulses, a third of them at a time, and the first thing that it finds
//! to do is all that it does in it. Only a hunt is no turn of its own: whoever is on one goes a room
//! farther every 10 pulses.

use crate::channels::log::all_gods_read;
use crate::fight::aims::weapon_kind;
use crate::fight::{Blow, Flees};
use crate::hunt;
use crate::pulse::Tick;
use crate::random::Random;
use crate::recovery;
use crate::sight::{View, can_see};
use crate::sounds;
use crate::telling::{Act, Telling, To};
use crate::world::flags::{DoorFlags, MonsterFlags, PlayerFlags, RoomFlags};
use crate::world::live::{Character, CharacterId, Feeling, Gone, Here, Kind, Place, World};
use crate::world::number::Direction;
use rules::position::Position;

use prey::Prey;
use procedures::Compiled;

pub mod abilities;
pub mod blockers;
mod delivery;
pub mod dungeon;
pub mod fighter;
pub mod guard;
mod guards;
mod habits;
mod juggling;
mod labyrinth;
pub mod lattimore;
mod mage;
pub mod mallune;
pub mod mayor;
pub mod mending;
mod nudge;
pub mod palm;
pub mod prey;
pub mod procedures;
mod recovering;
mod scavengers;
mod thieves;
mod trapper;
mod trogs;
pub mod wraiths;

/// The Tormentor stops commands from mortal monsters, including a step on a walk,
/// even when a god has borrowed their body. See tormentor in spec_mobs.c.
pub fn torments(world: &World, who: CharacterId) -> bool {
    world
        .character(who)
        .is_some_and(|is| !is.is_player() && !is.is_immortal())
}

/// So many pulses are between two of them: `PULSE_MOBILE`.
const PULSES: u16 = 10;

/// Every so many times it is the turn of the same ones: `MOB_DIVISOR`.
const PARTS: u16 = 3;

/// The kinds of blows of the weapons that a monster puts into somebody's back.
const STABS: [i32; 3] = [1, 10, 11];

/// What other parts of the game do for a monster that has its turn. It may be somewhere else after
/// that, or gone, which is the end of its turn.
pub trait Scene: hunt::Scene + recovery::Scene + Flees {
    /// The procedure that is compiled in for its kind, if there is one, has its turn.
    fn procedure(&mut self, who: CharacterId) -> Result<Procedure, Gone>;
    /// Those of its programs that run by chance: `mprog_random_trigger` and `mprog_random_trigger2`.
    fn runs_programs(&mut self, who: CharacterId) -> Result<Here, Gone>;
    /// Its programs for what it has seen since its last turn: `mprog_run_acts`.
    fn remembers(&mut self, who: CharacterId) -> Result<Here, Gone>;
}

/// What the procedure of a monster that is still there has done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Procedure {
    /// There is none for its kind.
    Missing,
    /// All that the monster does in this turn.
    Everything(Here),
    /// The rest of the turn is as that of others.
    GoesOn(Here),
}

/// Whether there is something left of a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Over,
    GoesOn,
}

/// How often there have been turns in this hour. Items and rooms count their programs by it, too.
pub fn round(now: Tick) -> u16 {
    now.of_the_hour().number() / PULSES
}

/// All monsters whose turn it is have one, whoever came last into the world first, and all others that
/// hunt go on with that.
pub fn turns(scene: &mut impl Scene, now: Tick) {
    let part = round(now) % PARTS;
    let mut next = scene.world().characters().next().map(|(who, _)| who);
    while let Some(who) = next {
        // Whoever is gone by it has had their turn, and the walk goes on without them.
        let _: Result<(), Gone> = match is_due(scene.world(), who, part) {
            Some(true) => turn(scene, who),
            Some(false) => hunt::turn(scene, who).map(|_| ()),
            None => Ok(()),
        };
        next = scene.world().character_before(who);
    }
}

/// None for a player, who has no turns.
fn is_due(world: &World, who: CharacterId, part: u16) -> Option<bool> {
    let is = world.character(who)?;
    (is.kind() != Kind::Player).then(|| u16::from(is.traits().beat) % PARTS == part)
}

/// `mobile_activity`
fn turn(scene: &mut impl Scene, who: CharacterId) -> Result<(), Gone> {
    // A player in the shape of a monster does what they want. But a cocoon heals them.
    if scene
        .world()
        .character(who)
        .is_some_and(Character::is_shape)
    {
        if procedures::of(scene.world(), who) == Some(Compiled::CocoonProc) {
            let _: Procedure = scene.procedure(who)?;
        }
        return Ok(());
    }
    if procedures::asked(scene.world(), who) && scene.world().opponent(who).is_none() {
        match scene.procedure(who)? {
            Procedure::Everything(_) => return Ok(()),
            Procedure::GoesOn(_) => {}
            Procedure::Missing => has_no_procedure(scene, who),
        }
    }
    let world = scene.world();
    if world.is_awake(who) && world.opponent(who).is_none() && acts(scene, who)? == Turn::Over {
        return Ok(());
    }
    for heard in sounds::by_itself(who, scene) {
        scene.tell(heard.by, &heard.text);
    }
    Ok(())
}

fn is(scene: &impl View, who: CharacterId, way: MonsterFlags) -> bool {
    let who = scene.world().character(who);
    who.is_some_and(|who| who.traits().flags.has(way))
}

fn has_no_procedure(scene: &mut impl Scene, who: CharacterId) {
    let Some(is) = scene.world().character(who) else {
        return;
    };
    let number = match is.kind() {
        Kind::Monster(number) => number.0,
        Kind::Player => return,
    };
    let before = "Attempting to call a non-existing MOB func. ".as_bytes();
    let after = format!(" Vnum: {number}");
    let text = [before, is.name(), after.as_bytes()].concat();
    all_gods_read(scene, &text);
    scene.world_mut().leaves_off(who, MonsterFlags::SPEC);
}

/// It does the first of these that it can, and that is its turn.
fn acts(scene: &mut impl Scene, who: CharacterId) -> Result<Turn, Gone> {
    scene.runs_programs(who)?;
    if scene.world().room_of(who).is_none() {
        return Ok(Turn::Over);
    }
    scene.remembers(who)?;
    if helps(scene, who)? {
        return Ok(Turn::Over);
    }
    if is(scene, who, MonsterFlags::SCAVENGER) {
        rummages(scene, who);
    }
    hunt::turn(scene, who)?;
    let is_over = !is(scene, who, MonsterFlags::SENTINEL) && wanders(scene, who)?
        || is_afraid(scene, who) && is_healthy(scene, who) && runs_away(scene, who)?
        || takes_revenge(scene, who)?
        || scene.world().opponent(who).is_none() && is_afraid(scene, who) && runs_away(scene, who)?
        || attacks(scene, who, Prey::Players)?
        || attacks(scene, who, Prey::OtherRaces)?
        || guards(scene, who)?;
    Ok(if is_over { Turn::Over } else { Turn::GoesOn })
}

/// Whoever fights in its room and is a friend of it gets help: `AssistFriend`.
fn helps(scene: &mut impl Scene, who: CharacterId) -> Result<bool, Gone> {
    if scene.is_peaceful_around(who) || is(scene, who, MonsterFlags::WIMPY) {
        return Ok(false);
    }
    let world = scene.world();
    let Some(here) = world.room_of(who) else {
        return Ok(false);
    };
    let enemy = world.people(here).find_map(|friend| {
        let enemy = world.opponent(friend)?;
        (can_see(scene, who, friend) && is_friend(world, who, friend)).then_some(enemy)
    });
    let is_there = |enemy: &CharacterId| {
        let is_master = world.is_charmed(who) && world.leader(who) == Some(*enemy);
        world.room_of(*enemy) == Some(here) && !is_master
    };
    let Some(enemy) = enemy.filter(is_there) else {
        return Ok(false);
    };
    scene.strikes(who, enemy, Blow::Plain)?;
    Ok(true)
}

/// The good are friends of the good of their sort, and all others of all monsters of theirs: `MobFriend`.
fn is_friend(world: &World, who: CharacterId, other: CharacterId) -> bool {
    let is_monster = |who| {
        world
            .character(who)
            .is_some_and(|is| is.kind() != Kind::Player)
    };
    is_like(world, who, other)
        && match is_good(world, who) {
            true => is_good(world, other),
            false => is_monster(other),
        }
}

/// They are of one kind, of one race or of one group: `SameRace`.
pub fn is_like(world: &World, who: CharacterId, other: CharacterId) -> bool {
    let (Some(is), Some(others)) = (world.character(who), world.character(other)) else {
        return false;
    };
    is.kind() != Kind::Player && is.kind() == others.kind()
        || is.traits().race == others.traits().race
        || world.are_grouped(who, other)
}

/// `IS_GOOD`
fn is_good(world: &World, who: CharacterId) -> bool {
    let who = world.character(who);
    who.is_some_and(|who| who.traits().alignment >= 350)
}

/// It looks at what lies there once in a while, and takes nothing of it, in the old game too: no item has
/// a number that `MobScavenge` allows.
fn rummages(scene: &mut impl Scene, who: CharacterId) {
    let world = scene.world();
    let here = world.room_of(who).map(Place::Room);
    if here.is_some_and(|here| world.items_in(here).next().is_some()) {
        scene.random().number(0, 5);
    }
}

/// It may go to a room next door, or open the door there: `mobile_wander`.
fn wanders(scene: &mut impl Scene, who: CharacterId) -> Result<bool, Gone> {
    let is = scene.world().character(who);
    if is.map(|is| is.life().position()) != Some(Position::Standing.into()) {
        return Ok(false);
    }
    let Some(way) = Direction::from_number(scene.random().number(0, 15).into()) else {
        return Ok(false);
    };
    let world = scene.world();
    let here = world.room_of(who).and_then(|room| world.room(room));
    let exit = here.and_then(|room| room.exits[way].as_ref());
    let there = exit.and_then(|exit| world.room(world.find_room(exit.to)?));
    let is = world.character(who);
    let (Some(is), Some(here), Some(exit), Some(there)) = (is, here, exit, there) else {
        return Ok(false);
    };
    let stops = match is.is_humanoid() {
        true => DoorFlags::LOCKED,
        false => DoorFlags::CLOSED,
    };
    let shuns = RoomFlags::NO_MOB.with(RoomFlags::DEATH);
    if there.flags.has(shuns) || exit.flags.has(stops) {
        return Ok(false);
    }
    let is_home = here.zone == there.zone || !is.traits().flags.has(MonsterFlags::STAY_ZONE);
    if scene.world_mut().went_there(who, way) || !is_home {
        return Ok(false);
    }
    scene.world_mut().goes_there(who, way);
    hunt::go(scene, who, way)?;
    Ok(true)
}

/// Check this before the hit limit, as in mobile_activity. The limit reads worn items.
fn is_afraid(scene: &impl View, who: CharacterId) -> bool {
    is(scene, who, MonsterFlags::AFRAID)
}

fn is_healthy(scene: &impl Scene, who: CharacterId) -> bool {
    let is = scene.world().character(who);
    is.is_some_and(|is| is.life().hit_points() > recovery::most_hit_points(scene, who) / 2)
}

/// It flees if it sees somebody of whom it is afraid.
fn runs_away(scene: &mut impl Scene, who: CharacterId) -> Result<bool, Gone> {
    let flees = about_whom(scene, who, Feeling::Fear).any(|whom| whom != who);
    if flees {
        scene.flees(who)?;
    }
    Ok(flees)
}

/// It strikes the first one whom it sees and hates.
fn takes_revenge(scene: &mut impl Scene, who: CharacterId) -> Result<bool, Gone> {
    if !is(scene, who, MonsterFlags::HATEFUL) {
        return Ok(false);
    }
    let Some(whom) = about_whom(scene, who, Feeling::Hate).next() else {
        return Ok(false);
    };
    if whom == who {
        // It is of a kind that it hates, or was told to hate itself.
        scene.world_mut().stops_feeling(Feeling::Hate, who, who);
        return Ok(false);
    }
    hunt::attack(scene, who, whom)?;
    Ok(true)
}

/// Those around it whom it sees and about whom it feels this: `FindAHatee` and `FindAFearee`.
fn about_whom(
    scene: &impl Scene,
    who: CharacterId,
    feeling: Feeling,
) -> impl Iterator<Item = CharacterId> {
    let world = scene.world();
    let here = world.room_of(who).into_iter();
    let people = here.flat_map(|here| world.people(here));
    people.filter(move |whom| world.feels(feeling, who, *whom) && can_see(scene, who, *whom))
}

/// It attacks somebody because that is how it is, or is attacked by whoever wants that.
fn attacks(scene: &mut impl Scene, who: CharacterId, prey: Prey) -> Result<bool, Gone> {
    let Some(whom) = prey.find(scene, who) else {
        return Ok(false);
    };
    if scene.is_peaceful_around(who) {
        scene.tell(
            who,
            "You can't seem to exercise your violent tendencies.\n\r",
        );
        scene.act(&Act::new("$n growls impotently", who).hidden(), To::Room);
        return Ok(true);
    }
    let world = scene.world();
    let is_first = world.has_chosen(whom, PlayerFlags::AGGR)
        && world.opponent(whom).is_none()
        && (prey == Prey::OtherRaces || can_see(scene, whom, who));
    if is_first {
        let attack = |text| Act::new(text, whom).towards(who);
        let shown = "$n fumes with rage and attacks $N for no reason!";
        scene.act(&attack(shown).hidden(), To::Room);
        let told = "You fume with rage and heroicly attack $N!";
        scene.act(&attack(told), To::Actor);
        let world = scene.world();
        if prey::is_paladin(world, whom) && is_good(world, whom) && is_good(world, who) {
            scene.world_mut().becomes_neutral(who);
        }
        let _: Result<Here, Gone> = scene.strikes(whom, who, Blow::Plain);
    } else {
        let weapon = weapon_kind(world, who);
        let blow = match weapon.is_some_and(|kind| STABS.contains(&kind)) {
            true => Blow::Backstab,
            false => Blow::Plain,
        };
        scene.strikes(who, whom, blow)?;
    }
    Ok(true)
}

/// It strikes whomever its master fights, if that one is there: `mobile_guardian`.
fn guards(scene: &mut impl Scene, who: CharacterId) -> Result<bool, Gone> {
    let world = scene.world();
    if !is(scene, who, MonsterFlags::GUARDIAN) {
        return Ok(false);
    }
    let Some(master) = world.obeys(who) else {
        return Ok(false);
    };
    let Some(enemy) = world.opponent(master) else {
        return Ok(false);
    };
    if is_like(world, enemy, who) {
        return Ok(false);
    }
    let is_humanoid = world.character(who).is_some_and(|is| is.is_humanoid());
    let text = match is_humanoid {
        true => "$n screams 'I must protect my master!'",
        false => "$n growls angrily!",
    };
    scene.act(&Act::new(text, who), To::Room);
    let world = scene.world();
    let reaches = can_see(scene, who, enemy) && world.room_of(who) == world.room_of(master);
    if reaches {
        scene.strikes(who, enemy, Blow::Plain)?;
    }
    Ok(reaches)
}
