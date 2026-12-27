//! Monsters that keep the peace of a town, and those who call for them: `citizen`, `SultanGuard`, `MordGuard`
//! and `cityguard` in spec_mobs.c. All of them fight as a warrior does, besides what is here.

use crate::channels::{self, Channel};
use crate::effects::race::UNDEAD;
use crate::fight::Blow;
use crate::hunt;
use crate::random::Random;
use crate::sight::can_see;
use crate::sounds::is_deaf;
use crate::telling::{Act, Telling, To};
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, Gone, Kind};
use crate::world::number::MonsterNumber;

use super::Procedure;
use super::abilities::{self, Scene, table};
use super::procedures::Compiled;

/// What one of these does before it fights, and while nobody fights it.
pub(super) struct Guard {
    cry: Cry,
    /// Who hears it, and comes from anywhere in the world, one in six of them each time.
    fellows: Option<[MonsterNumber; 2]>,
    watches: Watches,
}

struct Cry {
    /// One in so many times everybody hears it who listens to that channel, and else the room.
    one_in: i32,
    hollers: &'static str,
    shouts: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Watches {
    Nobody,
    /// A receptionist passes the time with a social.
    Inn,
    /// Killers of players, and whoever does harm to the good.
    Room,
    /// The undead before all others. It helps the good only if they are in need.
    RoomAndUndead,
}

const CITIZEN: Cry = Cry {
    one_in: 19,
    hollers: "Guards! Help me! Please!",
    shouts: "$n shouts 'Guards!  Help me! Please!'",
};

const GUARD: Cry = Cry {
    one_in: 21,
    hollers: "To me, my fellows! I am in need of thy aid!",
    shouts: "$n shouts 'To me, my fellows! I need thy aid!'",
};

const OF_SANCTUARY: [MonsterNumber; 2] = [MonsterNumber(3060), MonsterNumber(3069)];
const OF_THE_SULTAN: [MonsterNumber; 2] = [MonsterNumber(3661), MonsterNumber(3682)];

/// None if this procedure is no such thing.
pub(super) const fn of(procedure: Compiled) -> Option<Guard> {
    Some(match procedure {
        Compiled::ShopKeeper => Guard {
            cry: CITIZEN,
            fellows: None,
            watches: Watches::Nobody,
        },
        Compiled::Receptionist => Guard {
            cry: CITIZEN,
            fellows: None,
            watches: Watches::Inn,
        },
        Compiled::SultanGuard => Guard {
            cry: GUARD,
            fellows: Some(OF_THE_SULTAN),
            watches: Watches::Room,
        },
        // The server knows no guards of Mordilnia, and takes those of Sanctuary: CallForGuard.
        Compiled::MordGuard => Guard {
            cry: GUARD,
            fellows: Some(OF_SANCTUARY),
            watches: Watches::Room,
        },
        Compiled::Cityguard => Guard {
            cry: GUARD,
            fellows: Some(OF_SANCTUARY),
            watches: Watches::RoomAndUndead,
        },
        _ => return None,
    })
}

/// It has a turn, or a round of its fight. None if nothing here can do yet what it does then.
pub(super) fn turn(
    scene: &mut (impl Scene + crate::socials::Acting),
    who: CharacterId,
    guard: &Guard,
) -> Option<Result<Procedure, Gone>> {
    if scene.world().opponent(who).is_none() {
        return watches(scene, who, guard);
    }
    calls(scene, who, guard);
    table::of(Compiled::GenericWarrior).map(|warrior| abilities::turn(scene, who, warrior))
}

/// It is in a fight, and calls for help. Nothing is heard where there is no sound, and nobody comes then.
fn calls(scene: &mut impl Scene, who: CharacterId, guard: &Guard) {
    if is_deaf(scene.world(), who) {
        return;
    }
    if scene.random().number(0, guard.cry.one_in - 1) == 0 {
        // semguard: -commands-through-interpret -- nobody typed it: the server calls `do_comm` here as well
        channels::speak(scene, who, Channel::Holler, guard.cry.hollers.as_bytes());
    } else {
        scene.act(&Act::new(guard.cry.shouts, who).hidden(), To::Room);
    }
    let enemy = scene.world().opponent(who);
    if let (Some(fellows), Some(enemy)) = (guard.fellows, enemy) {
        come(scene, who, enemy, fellows);
    }
}

/// `CallForGuard`
fn come(scene: &mut impl Scene, who: CharacterId, enemy: CharacterId, fellows: [MonsterNumber; 2]) {
    let all: Vec<CharacterId> = scene.world().characters().map(|(id, _)| id).collect();
    for other in all {
        let world = scene.world();
        let is_one = world.character(other).is_some_and(|is| {
            !is.is_player() && matches!(is.kind(), Kind::Monster(kind) if fellows.contains(&kind))
        });
        let is_free = world.opponent(other).is_none() && world.hunt_of(other).is_none();
        if is_one && other != who && is_free && scene.random().number(1, 6) == 1 {
            hunt::begin(scene, other, enemy);
        }
    }
}

/// It has a turn in peace. None if it would save somebody from a fight, which nothing here can do yet.
/// `guard_idle_action`
fn watches(
    scene: &mut (impl Scene + crate::socials::Acting),
    who: CharacterId,
    guard: &Guard,
) -> Option<Result<Procedure, Gone>> {
    let world = scene.world();
    let here = match world.still_there(who) {
        Ok(here) => here,
        Err(gone) => return Some(Err(gone)),
    };
    if guard.watches == Watches::Inn {
        return Some(Ok(if crate::inn::idles(scene, who) {
            Procedure::Everything(here)
        } else {
            Procedure::GoesOn(here)
        }));
    }
    let is_on_duty = guard.watches != Watches::Nobody && world.is_awake(who);
    if !is_on_duty || scene.is_peaceful_around(who) {
        return Some(Ok(Procedure::GoesOn(here)));
    }
    let hunts_undead = guard.watches == Watches::RoomAndUndead;
    let Some((whom, screams)) = finds(scene, who, hunts_undead) else {
        return Some(Ok(Procedure::GoesOn(here)));
    };
    let says = match screams {
        Screams::Evil => "$n screams 'EVIL!!!  BANZAI!  SPOOON!'",
        Screams::Murderer => "$n screams 'MURDERER!!!'",
        Screams::Protects => "$n screams 'PROTECT THE INNOCENT! BANZAI!!! CHARGE!!! SPOON!'",
        Screams::Helps => "$n yells 'There's no need to fear!  A Cityguard is here!'",
    };
    if !is_deaf(scene.world(), who) {
        scene.act(&Act::new(says, who), To::Room);
    }
    if screams == Screams::Helps {
        return None;
    }
    Some(
        scene
            .strikes(who, whom, Blow::Plain)
            .map(Procedure::Everything),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screams {
    Evil,
    Murderer,
    Protects,
    Helps,
}

/// Whom it goes for, and for which reason. Whoever comes first in the room and is undead or a killer, or
/// else the worst of those who fight, if they fight somebody who is not evil.
fn finds(
    scene: &impl Scene,
    who: CharacterId,
    hunts_undead: bool,
) -> Option<(CharacterId, Screams)> {
    let world = scene.world();
    let mut worst: Option<(CharacterId, CharacterId, i32)> = None;
    for other in world.people(world.room_of(who)?) {
        let Some(is) = world.character(other) else {
            continue;
        };
        let is_monster = is.kind() != Kind::Player;
        let is_undead = is_monster && is.traits().race == UNDEAD;
        if hunts_undead && is_undead && can_see(scene, who, other) {
            return Some((other, Screams::Evil));
        }
        if world.has_chosen(other, PlayerFlags::PKILLER) {
            return Some((other, Screams::Murderer));
        }
        let Some(enemy) = world.opponent(other) else {
            continue;
        };
        let fights_a_monster = world
            .character(enemy)
            .is_some_and(|enemy| enemy.kind() != Kind::Player);
        let alignment = is.traits().alignment;
        if alignment < worst.map_or(1000, |(.., least)| least) && (is_monster || fights_a_monster) {
            worst = Some((other, enemy, alignment));
        }
    }
    let (evil, good, _) = worst?;
    let friend = world.character(good)?;
    if friend.traits().alignment < 0 {
        return None;
    }
    let own = world.character(who)?.life().hit_points();
    let is_in_need = friend.life().hit_points() > own || world.attackers(good).count() > 3;
    let screams = match hunts_undead && !is_in_need {
        true => Screams::Helps,
        false => Screams::Protects,
    };
    Some((evil, screams))
}
