//! Monsters that keep the peace of a town, and those who call for them: `citizen`, `SultanGuard`, `MordGuard`
//! and `cityguard` in spec_mobs.c. All of them fight as a warrior does, besides what is here.

use crate::channels::{self, Channel};
use crate::effects::race::UNDEAD;
use crate::fight::Blow;
use crate::hunt;
use crate::random::Random;
use crate::sight::can_see;
use crate::skills::{Known, Skill};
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
    /// It also fights the undead and sometimes tries to rescue a friend.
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
        return Some(watches(scene, who, guard));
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

/// An idle turn of `cityguard` or `guard_idle_action`. A rescue leaves
/// the rest of the turn to the guard as well, however it went.
fn watches(
    scene: &mut (impl Scene + crate::socials::Acting),
    who: CharacterId,
    guard: &Guard,
) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    if guard.watches == Watches::Inn {
        return Ok(if crate::inn::idles(scene, who) {
            Procedure::Everything(here)
        } else {
            Procedure::GoesOn(here)
        });
    }
    let is_on_duty = guard.watches != Watches::Nobody && world.is_awake(who);
    if !is_on_duty || scene.is_peaceful_around(who) {
        return Ok(Procedure::GoesOn(here));
    }
    let hunts_undead = guard.watches == Watches::RoomAndUndead;
    let Some((whom, screams)) = finds(scene, who, hunts_undead) else {
        return Ok(Procedure::GoesOn(here));
    };
    let says = match screams {
        Screams::Evil => "$n screams 'EVIL!!!  BANZAI!  SPOOON!'",
        Screams::Murderer => "$n screams 'MURDERER!!!'",
        Screams::Protects => "$n screams 'PROTECT THE INNOCENT! BANZAI!!! CHARGE!!! SPOON!'",
        Screams::Helps(_) => "$n yells 'There's no need to fear!  A Cityguard is here!'",
    };
    if !is_deaf(scene.world(), who) {
        scene.act(&Act::new(says, who), To::Room);
    }
    if let Screams::Helps(lesson) = screams {
        if scene.world_mut().gets_skill(who, Skill::Rescue, lesson) {
            scene.sets_off(who, Skill::Rescue, whom);
        }
        return scene.world().still_there(who).map(Procedure::GoesOn);
    }
    scene
        .strikes(who, whom, Blow::Plain)
        .map(Procedure::Everything)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screams {
    Evil,
    Murderer,
    Protects,
    Helps(Known),
}

/// Whom it attacks or tries to rescue. A visible undead or a killer
/// takes priority over helping the opponent of the worst fighter.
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
    let guard = world.character(who)?.life();
    Some(defends(
        hunts_undead,
        guard.level(),
        guard.hit_points(),
        evil,
        good,
        friend.life().hit_points(),
        world.attackers(good).count(),
    ))
}

/// Only city guards try the rescue. At exactly three attackers they
/// still learn it and try, though the skill itself then refuses.
fn defends<T>(
    city: bool,
    level: u8,
    guard_hits: i32,
    evil: T,
    friend: T,
    friend_hits: i32,
    attackers: usize,
) -> (T, Screams) {
    if city && friend_hits <= guard_hits && attackers <= 3 {
        let lesson = Known::percent(3 * i32::from(level) + 30);
        (friend, Screams::Helps(lesson))
    } else {
        (evil, Screams::Protects)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    fn only_a_city_guard_tries_the_rescue() {
        let city: bool = kani::any();
        let level: u8 = kani::any();
        let guard: i32 = kani::any();
        let friend: i32 = kani::any();
        let attackers: usize = kani::any();
        let answer = defends(city, level, guard, 0, 1, friend, attackers);
        let attacks = !city || friend > guard || attackers > 3;
        if attacks {
            assert!(answer == (0, Screams::Protects));
        } else {
            let lesson = (u16::from(level) * 3 + 30).min(255);
            assert!(answer == (1, Screams::Helps(Known(lesson as u8))));
        }
        kani::cover!(
            !attacks && attackers == 3 && friend == guard,
            "an attempt even in the crowd"
        );
        kani::cover!(
            city && attacks && attackers == 4 && friend == guard,
            "one more and it hits"
        );
        kani::cover!(
            !city && attackers == 1 && friend == guard,
            "another guard hits"
        );
        kani::cover!(!attacks && level == 74, "knows it at 252");
        kani::cover!(!attacks && level == 75, "knows it at 255");
    }
}
