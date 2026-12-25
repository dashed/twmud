//! A round: everybody who fights has one turn, and then all who charge arrive. `perform_violence`.
//!
//! Whoever began to fight last has the first turn. Anybody can begin, stop, die or leave while it goes
//! on, and the [`World`](crate::world::live::World) says whose turn is next, so nobody has two.

use rules::blows::{OffHand, Pace, TwoHands, blows_of_a_monster, blows_of_a_player};
use rules::flags::MoreAffectFlags;
use rules::position::Position;

use super::blow::{Blow, strike};
use super::{Means, Scene, damage, gets_up, stop, whom};
use crate::class::Class;
use crate::feelings;
use crate::hunt;
use crate::random::Random;
use crate::skills::Skill;
use crate::slot::Slot;
use crate::telling::{Act, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::RoomFlags;
use crate::world::live::{CharacterId, Feeling, Turn, World};

/// Nobody turns to somebody whom so many attack already.
const CROWD: usize = 6;

const MELEE: [Skill; 11] = [
    Skill::Melee1,
    Skill::Melee2,
    Skill::Melee3,
    Skill::Melee4,
    Skill::Melee5,
    Skill::Melee6,
    Skill::Melee7,
    Skill::Melee8,
    Skill::Melee9,
    Skill::Melee10,
    Skill::Melee11,
];

/// What comes in a turn after the blows, in this order, as long as somebody is there to fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Besides {
    /// The special procedure of a monster: `SPEC_FIGHT`.
    Special,
    /// The program of a monster for when it is weak: `mprog_health_trigger`.
    Health,
    /// Its program for a fight, of the older kind: `mprog_fight_trigger`.
    Program,
    /// The same of the newer kind: `mprog_fight_trigger2`.
    Script,
    /// The programs of what somebody has on: `oprog_fight_trigger`.
    Items,
}

impl Besides {
    /// A monster that is [held back](World::is_held_back) does none of these.
    const OF_A_MONSTER: [Besides; 4] = [
        Besides::Special,
        Besides::Health,
        Besides::Program,
        Besides::Script,
    ];
}

/// One round for all.
pub fn round(scene: &mut impl Scene) {
    scene.world_mut().start_round();
    while let Some(turn) = scene.world_mut().next_turn() {
        let (Turn::Strikes(who, whom) | Turn::Apart(who, whom)) = turn;
        let is_apart = matches!(turn, Turn::Apart(..));
        let world = scene.world();
        let room = world.room_of(who).and_then(|room| world.room(room));
        if room.is_some_and(|room| room.flags.has(RoomFlags::PEACEFUL)) {
            stop(scene, who);
        } else if world.captive(who).is_some() {
            if is_apart || !world.is_awake(who) {
                scene.world_mut().releases(who);
            }
        } else if world.captor(who).is_some() {
            if is_apart {
                scene.world_mut().releases(who);
            } else {
                struggles(scene, who, whom);
            }
        } else {
            fights(scene, who, whom, is_apart);
        }
    }
    scene.world_mut().start_charges();
    while let Some(who) = scene.world_mut().next_charger() {
        arrives(scene, who);
    }
}

/// Somebody tries to get out of the grip of whom they fight: `pv_binded_by`.
fn struggles(scene: &mut impl Scene, who: CharacterId, captor: CharacterId) {
    if !scene.world().is_awake(who) {
        let act = Act::new("$n is completely immobilized...", who);
        return scene.act(&act.hidden(), To::Room);
    }
    let act = |text| Act::new(text, captor).towards(who);
    if scene.struggles_free(who, captor) {
        for (text, to) in [
            (
                "You are thrown to the ground as $N struggles free!",
                To::Actor,
            ),
            (
                "$n is thrown to the ground as you struggle free!",
                To::Other,
            ),
        ] {
            scene.act(&act(text), to);
        }
        let text = "$n is thrown to the ground as $N struggles free!";
        scene.act(&act(text).hidden(), To::Room);
        let world = scene.world_mut();
        world.take_position(captor, Position::Sitting);
        world.releases(who);
        return;
    }
    for (text, to) in [
        (
            "$N thrashes violently to free $Mself from you...",
            To::Actor,
        ),
        (
            "You thrash violently to free yourself from $n...",
            To::Other,
        ),
    ] {
        scene.act(&act(text), to);
    }
    let text = "$N thrashes violently to free $Mself from $n...";
    scene.act(&act(text).hidden(), To::Room);
    let level = level_of(scene.world(), who);
    let points = scene.random().dice(3, level);
    let _ = damage(scene, who, captor, points, Means::Struggle);
}

/// The turn of somebody whom nobody holds: `pv_is_fighting`.
fn fights(scene: &mut impl Scene, who: CharacterId, whom: CharacterId, is_apart: bool) {
    if !is_played(scene.world(), who) {
        gets_angry(scene, who, whom);
    }
    if is_apart || !scene.world().is_awake(who) {
        stop(scene, who);
    } else {
        blows(scene, who);
    }
    let is_free = !scene.world().is_held_back(who);
    let of_a_monster = Besides::OF_A_MONSTER.iter().filter(|_| is_free);
    for besides in of_a_monster.chain(&[Besides::Items]) {
        // Each of them can end the fight, or one of the two.
        let Some(whom) = scene.world().opponent(who) else {
            return;
        };
        scene.does(who, *besides, whom);
    }
}

/// A monster hates whom it fights: `DevelopHatred`. The server means to ask how patient it is and how
/// different the two are, and draws a number for that. But whatever comes of it, it hates them.
fn gets_angry(scene: &mut impl Scene, who: CharacterId, whom: CharacterId) {
    if !scene.world().feels(Feeling::Hate, who, whom) {
        scene.random().number(1, 40);
        feelings::begin(scene, Feeling::Hate, who, whom);
    }
}

/// All blows of a turn, with both hands.
fn blows(scene: &mut impl Scene, who: CharacterId) {
    let count = count(scene, who);
    let mut off_hand = off_hand(scene.world(), who, count);
    for _ in 0..count {
        let Some(whom) = scene.world().opponent(who).or_else(|| another(scene, who)) else {
            return;
        };
        strike(scene, who, whom, Blow::Plain);
        let opponent = scene.world().opponent(who);
        let Some(whom) = opponent.filter(|_| off_hand.is_ready()) else {
            continue;
        };
        let strikes = scene.random().number(1, 100) < off_hand.chance();
        off_hand = off_hand.after(strikes);
        if strikes {
            strike(scene, who, whom, Blow::OffHand);
        }
    }
}

/// Whom somebody turns to whose opponent is gone.
fn another(scene: &impl Scene, who: CharacterId) -> Option<CharacterId> {
    let has_room = |whom: &CharacterId| scene.world().attackers(*whom).count() < CROWD;
    let hated = whom::hated(scene, who).filter(has_room);
    hated.or_else(|| whom::attacker(scene.world(), who).filter(has_room))
}

/// So many blows somebody has in this turn, which is drawn for players: `get_attack_count`.
fn count(scene: &mut impl Scene, who: CharacterId) -> i32 {
    let bonus = scene.world_mut().takes_blows(who);
    let world = scene.world();
    let Some(is) = world.character(who) else {
        return 0;
    };
    let own = is.traits().attacks;
    if !is.is_player() {
        return blows_of_a_monster(own, bonus);
    }
    let in_own_body = is.player().is_some();
    let effects = is.causes().effects();
    let has_limbs = effects.any_of(Skill::Limb.number() as i16);
    let shifter = is.life().levels().of(Class::Shifter);
    let learned = |skill| i32::from(world.skill_of(who, skill).unwrap_or(0));
    let limb = learned(Skill::Limb);
    let melee = MELEE.map(learned);
    let flags = world.flags_of(who).unwrap_or_default().more;

    let mut bonus = i32::from(bonus);
    if has_limbs {
        for (level, part) in [(0, 1), (50, 2), (100, 3)] {
            if shifter >= level && scene.random().number(1, 101) < limb / part {
                bonus += 1;
            }
        }
    }
    let mut own = if in_own_body { 1 } else { i32::from(own) };
    if in_own_body {
        for learned in melee {
            if scene.random().number(1, 101) < learned {
                own += 1;
            }
        }
    }
    blows_of_a_player(
        own,
        Pace {
            bonus,
            hasty: flags.has(MoreAffectFlags::HASTE),
            slow: flags.has(MoreAffectFlags::SLOW),
        },
    )
}

/// What the other hand does in a turn with so many blows. It needs a skill, no shield, and nothing
/// but a weapon in it.
fn off_hand(world: &World, who: CharacterId, blows: i32) -> OffHand {
    let learned = world.skill_of(who, Skill::DualWield).unwrap_or(0);
    let held = world.worn(who, Slot::Held);
    let is_weapon = |item| {
        let item = world.item(item);
        item.is_some_and(|item| item.kind == ItemKind::Weapon.into())
    };
    let can = is_played(world, who)
        && learned > 0
        && world.worn(who, Slot::Shield).is_none()
        && held.is_none_or(is_weapon);
    let (Some(abilities), true) = (world.abilities_of(who), can) else {
        return OffHand::NONE;
    };
    OffHand::of(
        blows,
        TwoHands {
            learned,
            dexterity: abilities.dexterity(),
            is_pure: world.classes_of(who).unwrap_or_default().is_pure(),
            is_empty: held.is_none(),
        },
    )
}

/// Whoever charges goes one room further, and strikes if they are there, or else begins to hunt. If
/// something keeps them from it now, they forget it.
fn arrives(scene: &mut impl Scene, who: CharacterId) {
    let direction = scene.world().charges_to(who);
    if let Some(direction) = direction.filter(|_| can_charge(scene.world(), who)) {
        gets_up(scene, who);
        scene.rushes(who, direction);
    }
    // On the way one of the two can have died or left.
    let world = scene.world_mut();
    let Some(whom) = world.stop_charge(who) else {
        return;
    };
    if !can_charge(world, who) {
        return;
    }
    let act = |text| Act::new(text, who).towards(whom).hidden();
    if world.room_of(who) == world.room_of(whom) {
        scene.act(&act("$n sees $N, and attacks!"), To::Room);
        scene.act(&act("$n sees you, and attacks!"), To::Other);
        strike(scene, who, whom, Blow::Plain);
    } else {
        let text = "$n growls and starts searching for $N.";
        scene.act(&act(text), To::Room);
        hunt::begin(scene, who, whom);
    }
}

/// Not if they have fallen since they began, sleep, or are held.
fn can_charge(world: &World, who: CharacterId) -> bool {
    world.is_awake(who) && world.captor(who).is_none()
}

/// A player, in whatever shape: `IS_PC`.
fn is_played(world: &World, who: CharacterId) -> bool {
    world.character(who).is_some_and(|is| is.is_player())
}

fn level_of(world: &World, who: CharacterId) -> i32 {
    world
        .character(who)
        .map_or(0, |is| is.life().level().into())
}
