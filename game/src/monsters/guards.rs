//! Monsters that keep the peace of a town, and those who call for them: `citizen`, `SultanGuard`, `MordGuard`
//! and `cityguard` in spec_mobs.c. Those fight as a warrior does. The guards of Rivendell are paladins.
//! Troglodytes fight differently, and want no such peace.

use crate::channels::{self, Channel};
use crate::effects::race::{TROGLODYTE, UNDEAD};
use crate::fight::{Blow, gets_up};
use crate::hunt;
use crate::random::Random;
use crate::sight::can_see;
use crate::skills::{Known, Played, Skill};
use crate::sounds::is_deaf;
use crate::spells::working::is_god;
use crate::telling::{Act, Telling, To};
use crate::world::flags::PlayerFlags;
use crate::world::live::trail::Quarry;
use crate::world::live::{CharacterId, Gone, Kind};
use crate::world::number::MonsterNumber;
use rules::position::Position;

use super::Procedure;
use super::abilities::{self, Scene, table};
use super::procedures::Compiled;

pub(super) mod outpost;

/// A bounty hunter's idle turn, before the usual Alkian abilities.
/// The first killer in the room takes precedence over any trail. A hunt
/// at a distance has a level limit, but the strike in the room has none.
pub(super) fn bounty(scene: &mut impl Scene, who: CharacterId) -> Option<Result<Procedure, Gone>> {
    let world = scene.world();
    let room = world.room_of(who)?;
    let marked = |other: &CharacterId| world.has_chosen(*other, PlayerFlags::PKILLER);
    let convict = world.people(room).find(marked);
    if let Some(whom) = convict {
        let words = "$n screams 'Murder! Scum of the earth!'";
        scene.act(&Act::new(words, who).towards(whom), To::Room);
        let hit = scene.strikes(who, whom, Blow::Plain);
        hunt::end(scene.world_mut(), who, hunt::End::Trail);
        return Some(hit.map(Procedure::Everything));
    }

    if let Some(hunt) = world.hunt_of(who) {
        // A program can send a monster to a room, with no person to check.
        if let Quarry::Somebody(whom) = hunt.trail().goal().quarry
            && !marked(&whom)
        {
            let words = "You sense $N has changed their evil ways";
            scene.act(&Act::new(words, who).towards(whom).hidden(), To::Actor);
            scene.act(&Act::new("$n spits in disgust.", who).hidden(), To::Room);
            hunt::end(scene.world_mut(), who, hunt::End::Trail);
        }
        // Even if the trail ended just now, do not start a new one yet.
        return None;
    }

    let level = world.character(who)?.life().level();
    // EACH_CHARACTER, newest first. Even a failed search sets ROAM.
    let mut next = world.characters().next().map(|(id, _)| id);
    while let Some(whom) = next {
        let world = scene.world();
        next = world.character_before(whom);
        let within_reach = world
            .character(whom)
            .is_some_and(|is| is.is_player() && is.life().level() <= level);
        if within_reach && world.has_chosen(whom, PlayerFlags::PKILLER) {
            hunt::begin(scene, who, whom);
            if scene.world().hunt_of(who).is_some() {
                let own = Act::new("You go in search of $N", who)
                    .towards(whom)
                    .hidden();
                scene.act(&own, To::Actor);
                let look = Act::new("$n gets a determined look on his face", who)
                    .towards(whom)
                    .hidden();
                scene.act(&look, To::Room);
                return Some(scene.world().still_there(who).map(Procedure::Everything));
            }
        }
    }
    None
}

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
    cries_out(scene, &Act::new(says, who));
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

fn cries_out(scene: &mut impl Scene, cry: &Act<'_>) {
    if !is_deaf(scene.world(), cry.actor) {
        scene.act(cry, To::Room);
    }
}

/// `attack_evil`. On an idle turn a guard of Rivendell looks for trouble
/// first. None leaves the whole turn for its usual abilities.
pub(super) fn attacks_evil(
    scene: &mut impl Scene,
    who: CharacterId,
) -> Option<Result<Procedure, Gone>> {
    let world = scene.world();
    let position = world.character(who)?.life().position().number();
    if !world.is_awake(who) || position == Position::Fighting as i8 {
        return None;
    }
    let mut blame = Blame::Nobody;
    for other in world.people(world.room_of(who)?) {
        let Some(is) = world.character(other) else {
            continue;
        };
        let kills = world.has_chosen(other, PlayerFlags::PKILLER);
        let alignment = is.traits().alignment;
        let seen = !is_god(scene, other) && can_see(scene, who, other);
        blame = blame.considers(other, kills, alignment, seen);
        if matches!(blame, Blame::Murderer(_)) {
            break;
        }
    }
    let whom = match blame {
        Blame::Nobody => return None,
        // The guard calls out even in a peaceful room. The blow itself
        // still has all the ordinary checks.
        Blame::Murderer(other) => {
            let cry = "$n screams 'Thou art a murderer and must be DESTROYED!'";
            cries_out(scene, &Act::new(cry, who));
            other
        }
        Blame::Evil(other, _) => {
            if scene.is_peaceful_around(who) {
                return None;
            }
            if position < Position::Fighting as i8 {
                gets_up(scene, who);
                return Some(scene.world().still_there(who).map(Procedure::Everything));
            }
            // Only the bystanders hear this one. Their programs also see whom it concerns.
            let cry = "$n screams 'Thy heart is EVIL! Thou must be DESTROYED!'";
            cries_out(scene, &Act::new(cry, who).towards(other));
            other
        }
    };
    Some(
        scene
            .strikes(who, whom, Blow::Plain)
            .map(Procedure::Everything),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Blame<I> {
    Nobody,
    Murderer(I),
    Evil(I, i32),
}

impl<I> Blame<I> {
    /// The first murderer, otherwise the most evil mortal it sees,
    /// the last in room order in a tie.
    fn considers(self, who: I, kills: bool, alignment: i32, seen: bool) -> Self {
        let least = match self {
            Self::Murderer(_) => return self,
            Self::Nobody => -350,
            Self::Evil(_, least) => least,
        };
        if kills {
            Self::Murderer(who)
        } else if alignment <= least && seen {
            Self::Evil(who, alignment)
        } else {
            self
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    #[kani::unwind(5)]
    fn first_of_the_best_mortal_intruders() {
        let visitors: [Visitor; 3] = kani::any();
        let cave: bool = kani::any();
        let watch = if cave { Watch::Cave } else { Watch::Outpost };
        let eligible = |p: Visitor| {
            !p.immortal
                && p.alignment >= -1000
                && if cave {
                    !p.monster || p.race != 37
                } else {
                    p.race >= 4 && !p.stationed
                }
        };
        let mut best = None;
        for i in 0..3 {
            best = visitors[i].challenge(i, best, watch);
        }
        for i in 0..3 {
            match best {
                Some((j, most)) => {
                    assert!(eligible(visitors[j]) && visitors[j].alignment == most);
                    if eligible(visitors[i]) {
                        assert!(visitors[i].alignment <= most);
                        assert!(i >= j || visitors[i].alignment < most);
                    }
                }
                None => assert!(!eligible(visitors[i])),
            }
        }
        kani::cover!(
            best == Some((0, -1000)) && eligible(visitors[2]) && visitors[2].alignment == -1000,
            "the first of equally evil visitors"
        );
        kani::cover!(
            cave && best == Some((2, 0))
                && visitors[2].race == 37
                && visitors[1].race == 37
                && visitors[1].monster
                && visitors[1].alignment > 0
                && !visitors[1].immortal,
            "the player and the monster of one race"
        );
        kani::cover!(
            !cave
                && best == Some((1, -1000))
                && visitors[0].race == 3
                && !visitors[0].immortal
                && visitors[0].alignment > 0
                && !visitors[1].monster
                && visitors[1].race == 4
                && visitors[2].stationed
                && visitors[2].race == 4
                && !visitors[2].immortal
                && visitors[2].alignment > 0,
            "a player at the outpost"
        );
        kani::cover!(
            best.is_none() && visitors[0].immortal && visitors[1].alignment == -1001,
            "nobody qualifies"
        );
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn the_first_murderer_or_the_last_of_the_worst() {
        let marked: [bool; 3] = kani::any();
        let seen: [bool; 3] = kani::any();
        let alignment: [i32; 3] = kani::any();
        let mut blame = Blame::Nobody;
        for i in 0..3 {
            blame = blame.considers(i, marked[i], alignment[i], seen[i]);
        }
        for i in 0..3 {
            match blame {
                Blame::Murderer(j) => {
                    assert!(marked[j]);
                    assert!(i >= j || !marked[i]);
                }
                Blame::Evil(j, least) => {
                    assert!(least == alignment[j]);
                    assert!(!marked[i] && seen[j] && alignment[j] <= -350);
                    if seen[i] {
                        assert!(alignment[j] <= alignment[i]);
                        assert!(i <= j || alignment[j] < alignment[i]);
                    }
                }
                Blame::Nobody => assert!(!marked[i] && (!seen[i] || alignment[i] > -350)),
            }
        }
        kani::cover!(
            marked[0] && marked[2] && !seen[0] && blame == Blame::Murderer(0),
            "the first killer is hidden"
        );
        kani::cover!(
            seen[0]
                && alignment[0] == -350
                && alignment[2] == -350
                && blame == Blame::Evil(2, -350),
            "the last in a tie just qualifies"
        );
        kani::cover!(
            seen[1] && alignment[1] == -349 && blame == Blame::Nobody,
            "nobody qualifies"
        );
    }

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

fn fights_or_rises(scene: &mut (impl Scene + Played), who: CharacterId) -> Option<()> {
    if scene.world().character(who)?.life().position().number() == Position::Fighting as i8 {
        super::fighter::fights(scene).ok()?;
    } else {
        gets_up(scene, who);
    }
    Some(())
}

/// `troguard`. It stands or fights before calling the others. Even a
/// hidden invader can be the best of those who came into the cave.
pub(super) fn cave(scene: &mut (impl Scene + Played)) -> Option<Result<Procedure, Gone>> {
    let who = scene.player();
    let world = scene.world();
    let here = match world.still_there(who) {
        Ok(here) => here,
        Err(gone) => return Some(Err(gone)),
    };
    if !world.is_awake(who) {
        return Some(Ok(Procedure::GoesOn(here)));
    }
    if world.opponent(who).is_some() {
        fights_or_rises(scene, who)?;
        let world = scene.world();
        if world.character(who).is_some() && !is_deaf(world, who) {
            let cry = "$n shouts 'The enemy is upon us! Help me, my brothers!'";
            scene.act(&Act::new(cry, who).hidden(), To::Room);
            if let Some(enemy) = scene.world().opponent(who) {
                come(
                    scene,
                    who,
                    enemy,
                    [MonsterNumber(21114), MonsterNumber(21118)],
                );
            }
        }
        return Some(scene.world().still_there(who).map(Procedure::Everything));
    }
    if scene.is_peaceful_around(who) {
        return Some(Ok(Procedure::GoesOn(here)));
    }
    let Some(whom) = intruder(scene, who, Watch::Cave) else {
        return Some(Ok(Procedure::GoesOn(here)));
    };
    cries_out(
        scene,
        &Act::new("$n screams 'Die invading scum! Take that!'", who),
    );
    Some(
        scene
            .strikes(who, whom, Blow::Plain)
            .map(Procedure::Everything),
    )
}

#[derive(Clone, Copy)]
enum Watch {
    Cave,
    Outpost,
}

/// Both take the first of the best in the room, visible or hidden.
/// The cave guard knows its own by race, the outpost by procedure.
fn intruder(scene: &impl Scene, who: CharacterId, watch: Watch) -> Option<CharacterId> {
    let world = scene.world();
    let mut best = None;
    for other in world.people(world.room_of(who)?) {
        let Some(is) = world.character(other) else {
            continue;
        };
        let visitor = Visitor {
            alignment: is.traits().alignment,
            immortal: is_god(scene, other),
            monster: is.kind() != Kind::Player,
            race: is.traits().race,
            stationed: matches!(watch, Watch::Outpost)
                && (other == who
                    || matches!(
                        super::procedures::of(world, other),
                        Some(Compiled::Ghostsoldier | Compiled::Keystone)
                    )),
        };
        best = visitor.challenge(other, best, watch);
    }
    best.map(|(other, _)| other)
}

#[derive(Clone, Copy)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Visitor {
    stationed: bool,
    alignment: i32,
    immortal: bool,
    monster: bool,
    race: i16,
}
impl Visitor {
    /// The first in the room order wins a tie. A player in the shape
    /// of a troglodyte counts as one.
    fn challenge<I>(self, who: I, best: Option<(I, i32)>, watch: Watch) -> Option<(I, i32)> {
        let highest = best.as_ref().map_or(-1001, |(_, n)| *n);
        let friend = match watch {
            Watch::Cave => self.monster && self.race == TROGLODYTE,
            Watch::Outpost => self.stationed || self.race < 4,
        };
        if self.alignment > highest && !self.immortal && !friend {
            Some((who, self.alignment))
        } else {
            best
        }
    }
}
