//! Getting on a mount, staying on it and coming off it: `do_mount` in act.other.c, and `MountEgoCheck`,
//! `RideCheck` and `FallOffMount` in utility.c.
//!
//! Whoever wants to know whether a rider stays up asks [`stays_on`], and a rider falls by [`falls_off`] and
//! by nothing else. What becomes of the two when one of them dies, leaves or goes somewhere is with
//! [`World::ride`], and `spec/riding.spock` says it for any number of them.

use rules::position::Position;

use crate::calendar::{Clock, UnixTime};
use crate::commands::{CommandNumber, whole};
use crate::effects::change::Flags;
use crate::effects::race::DRAGON;
use crate::fight::{Blow, Strikes};
use crate::find::{People, Wanted, person};
use crate::pulse::ROUND;
use crate::random::Random;
use crate::skills::{Skill, learns_by_mistake};
use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::{AffectFlags, MonsterFlags};
use crate::world::live::{Character, CharacterId, Down, World};

#[cfg(kani)]
mod proofs;

/// How much easier it is to get on a mount than to stay on it when it walks.
const TO_GET_ON: i32 = 50;

const DISMOUNT: CommandNumber = CommandNumber(395);

/// Somebody types `mount`, `ride` or `dismount`: `do_mount`.
pub fn rides(
    stage: &mut (impl Strikes + Clock),
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) {
    match command {
        DISMOUNT => dismounts(stage, who),
        _ => mounts(stage, who, argument),
    }
}

/// They get on it, if it lets them.
fn mounts(stage: &mut (impl Strikes + Clock), who: CharacterId, argument: &[u8]) {
    let wanted = Wanted::read(whole(argument));
    let Some(mount) = person(stage, who, wanted, People::Here) else {
        return stage.tell(who, "Mount what?\n\r");
    };
    if let Some(why) = keeps_off(stage.world(), who, mount) {
        return stage.tell(who, why);
    }
    let act = |text| Act::new(text, who).towards(mount);
    match Temper::shown(stage, who, mount) {
        Temper::Attacks => {
            stage.act(&act("$N snarls and attacks!"), To::Actor);
            stage.act(&act("as $n tries to mount $N, $N attacks $n!"), To::Room);
            stage.world_mut().holds_back(who, ROUND);
            // Nothing else comes of it, whoever is still there.
            let _ = stage.strikes(mount, who, Blow::Plain);
        }
        Temper::MovesAway => {
            let text = "$N moves out of the way, and you fall on your butt.";
            stage.act(&act(text), To::Actor);
            let text = "As $n tries to mount $N, but $N moves out of the way.";
            stage.act(&act(text), To::Room);
            stage.world_mut().holds_back(who, ROUND);
            stage.world_mut().settles_down(who, Down::Sitting);
        }
        // Nothing that `ride` refuses is left by now.
        Temper::StandsStill
            if stays_on(stage, who, TO_GET_ON) && stage.world_mut().ride(who, mount).is_ok() =>
        {
            stage.act(&act("You hop on $N's back."), To::Actor);
            stage.act(&act("$n hops on $N's back."), To::Room);
            stage.act(&act("$n hops on your back!"), To::Other);
            if let Some(mut effects) = stage.world_mut().effects_mut(who) {
                effects.clear(Flags::affected(AffectFlags::SNEAK));
            }
        }
        Temper::StandsStill => {
            let text = "You try to ride $N, but falls on $s butt.";
            stage.act(&act(text), To::Actor);
            let text = "$n tries to ride $N, but falls on $s butt.";
            stage.act(&act(text), To::Room);
            let text = "$n tries to ride you, but falls on $s butt.";
            stage.act(&act(text), To::Other);
            stage.world_mut().settles_down(who, Down::Sitting);
            stage.world_mut().holds_back(who, 2 * ROUND);
        }
    }
}

/// Why nobody tries this at all.
fn keeps_off(world: &World, who: CharacterId, mount: CharacterId) -> Option<&'static str> {
    let (rider, is) = (world.character(who)?, world.character(mount)?);
    if !rider.is_humanoid() {
        Some("You can't ride things!\n\r")
    } else if !is.traits().flags.has(MonsterFlags::STEED) {
        Some("You can't ride that!\n\r")
    } else if is.life().position().is_below(Position::Standing) {
        Some("Your mount must be standing.\n\r")
    } else if world.rider(mount).is_some() {
        Some("This beast is already ridden.\n\r")
    } else {
        world
            .mount(who)
            .map(|_| "This creature is already riding.\n\r")
    }
}

/// They stand beside it.
fn dismounts(stage: &mut impl Stage, who: CharacterId) {
    // Whoever is in the saddle has a mount, and the command is for nobody else.
    let Some(mount) = stage.world().mount(who) else {
        return;
    };
    let act = |text| Act::new(text, who).towards(mount);
    stage.act(&act("You dismount from $N."), To::Actor);
    stage.act(&act("$n dismounts from $N."), To::Room);
    stage.act(&act("$n dismounts from you"), To::Other);
    stage.world_mut().dismount(who, Position::Standing);
}

/// Whether a rider stays up, who is that much better or worse at it now, and learns from it if not:
/// `RideCheck`. A monster that was taught nothing never does.
#[must_use = "whoever does not stay on falls off"]
pub(crate) fn stays_on(stage: &mut impl Stage, rider: CharacterId, by: i32) -> bool {
    if !stage.world().can_know(rider) {
        return false;
    }
    let known = stage.world().skill_of(rider, Skill::Ride).unwrap_or(0);
    let stays = stage.random().number(1, 101) <= i32::from(known).saturating_add(by);
    if !stays {
        learns_by_mistake(stage, rider, Skill::Ride);
    }
    stays
}

/// A rider falls off, and sits there: `FallOffMount`, and `Dismount` in act.other.c.
pub(crate) fn falls_off(stage: &mut impl Stage, rider: CharacterId) {
    let Some(mount) = stage.world().mount(rider) else {
        return;
    };
    let act = |text| Act::new(text, rider).towards(mount);
    stage.act(&act("$n loses control and falls off of $N"), To::Room);
    stage.act(&act("$n loses control and falls off of you"), To::Other);
    stage.act(&act("You lose control and fall off of $N"), To::Actor);
    knocked_down(stage.world_mut(), rider);
}

/// A fall or a blow to the ground ends a ride as well.
pub(crate) fn knocked_down(world: &mut World, who: CharacterId) {
    if world.dismount(who, Position::Sitting).is_none() {
        world.goes_down(who, Down::Sitting);
    }
}

/// What a mount does with somebody who comes to get on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Temper {
    StandsStill,
    MovesAway,
    Attacks,
}

impl Temper {
    /// By how much its will is stronger than theirs.
    fn of(difference: i64) -> Temper {
        match difference {
            6.. => Temper::Attacks,
            0..=5 => Temper::MovesAway,
            _ => Temper::StandsStill,
        }
    }

    /// `MountEgoCheck`
    fn shown(stage: &mut (impl Stage + Clock), who: CharacterId, mount: CharacterId) -> Temper {
        let (world, now) = (stage.world(), stage.now());
        let beast = Beast::see(world, mount, now);
        // To whoever has learned nothing at all it does nothing, but they will fall.
        if !world.can_know(who) {
            return Temper::of(-i64::from(beast.level));
        }
        let difference = difference(&beast, &Rider::see(world, who, now));
        let most = if beast.is_dragon { 10 } else { 5 };
        let random = stage.random();
        let (its, theirs) = (random.number(1, most), random.number(1, 10));
        Temper::of(difference + i64::from(its) - i64::from(theirs))
    }
}

/// How much weaker somebody's will is for their wounds: as often as what they have left goes into all that
/// they can have. Whoever has nothing left has no will.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Wounds(Option<i32>);

impl Wounds {
    fn see(world: &World, who: CharacterId, now: UnixTime) -> Wounds {
        let has = world.character(who).map_or(0, |is| is.life().hit_points());
        Wounds((has > 0).then(|| world.most_hit_points(who, now) / has))
    }

    fn weaken(self, will: i64) -> i64 {
        self.0.map_or(0, |weaker| will - i64::from(weaker))
    }
}

/// What counts of a mount.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Beast {
    level: u8,
    is_dragon: bool,
    is_wild: bool,
    alignment: i32,
    wounds: Wounds,
}

impl Beast {
    fn see(world: &World, mount: CharacterId, now: UnixTime) -> Beast {
        let traits = world.character(mount).map(Character::traits);
        let is = |flag| traits.is_some_and(|traits| traits.flags.has(flag));
        Beast {
            level: world.level_of(mount),
            is_dragon: traits.is_some_and(|traits| traits.race == DRAGON),
            is_wild: is(MonsterFlags::AGGRESSIVE) || is(MonsterFlags::META_AGG),
            alignment: traits.map_or(0, |traits| traits.alignment),
            wounds: Wounds::see(world, mount, now),
        }
    }
}

/// What counts of whoever wants to ride.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Rider {
    /// How well they ride, in percent.
    known: u8,
    level: u8,
    intelligence: u8,
    wisdom: u8,
    alignment: i32,
    wounds: Wounds,
}

impl Rider {
    fn see(world: &World, who: CharacterId, now: UnixTime) -> Rider {
        let abilities = world.abilities_of(who);
        let is = world.character(who);
        Rider {
            known: world.skill_of(who, Skill::Ride).unwrap_or(0),
            level: world.level_of(who),
            intelligence: abilities.map_or(0, |is| is.intelligence()),
            wisdom: abilities.map_or(0, |is| is.wisdom()),
            alignment: is.map_or(0, |is| is.traits().alignment),
            wounds: Wounds::see(world, who, now),
        }
    }
}

/// By how much the will of the mount is stronger than theirs. A dragon looks at what they are like and at
/// the wounds of both. Any other beast only looks at how much they know.
fn difference(beast: &Beast, rider: &Rider) -> i64 {
    let [its, level, known] = [beast.level, rider.level, rider.known / 10].map(i64::from);
    let wits = i64::from(rider.intelligence) + i64::from(rider.wisdom);
    if !beast.is_dragon {
        let its = if its > 15 { its * 2 } else { its };
        return its - (known + level + wits);
    }
    let apart = i64::from(rider.alignment) - i64::from(beast.alignment);
    let fierce = if beast.is_wild { 3 } else { 2 };
    let its = its * fierce + apart.abs() / 100 - 5;
    beast.wounds.weaken(its) - rider.wounds.weaken(known + level / 2 + wits / 2)
}
