//! Faults of the original in what effects and worn items do to a character, each step by step in the
//! server's own functions (`drive/effects.c`).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::effects::Server;

/// Pulses after which an effect counts down: `next_pulse(-1)` in events.c.
const HOUR: u32 = 299;

// AFF_* in structs.h.
const INFRAVISION: u64 = 1 << 15;
const FLYING: u64 = 1 << 11;
const CHARM: u64 = 1 << 22;
const PARALYSIS: u64 = 1 << 14;

pub fn program() -> &'static Path {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("effects", Build::Normal))
}

/// Between 18 and 19 there are ten steps, but a strong monster has none of their percents, and a
/// player has one of them after a remort. What changes their strength leaves nothing behind.
#[test]
fn strength_comes_back() {
    let mut server = Server::new(program());
    let mut seen_with = |points: i64, percent: i64, by: i64| {
        server.ask("monster 0 0 0 0 0");
        server.ask(&format!("set strength {points}"));
        let own = server.ask(&format!("set more {percent}"));
        let changed = server.ask(&format!("effect 59 5 {by} 1 0 0 0 0 0"));
        // Something else on top of it, which goes first.
        server.ask(&format!("wear 5 11 0 1 1 {by}"));
        assert_eq!(server.ask("take 5").numbers, changed.numbers);
        let after = server.ask("end 0");
        assert_eq!(after.numbers, own.numbers, "{points}/{percent} by {by}");
        [changed.numbers[0], changed.numbers[1]]
    };
    for points in 1..=25 {
        for by in -12..=12 {
            for percent in [0, 1, 100] {
                seen_with(points, percent, by);
            }
        }
    }
    // While it lasts it does what it always did.
    assert_eq!(seen_with(19, 0, -3), [16, 0]);
    assert_eq!(seen_with(9, 1, 10), [18, 11]);
    assert_eq!(seen_with(17, 0, 3), [18, 20]);
}

/// A strength that is set while something changes it is the new one.
#[test]
fn a_strength_that_is_set_counts() {
    let mut server = Server::new(program());
    server.ask("monster 0 0 0 0 0");
    server.ask("effect 59 5 -3 1 0 0 0 0 0");
    server.ask("set strength 12");
    assert_eq!(server.ask("end 0").numbers[..2], [15, 0]);
}

/// What changes the sex does nothing to whoever is neither male nor female.
#[test]
fn who_is_neither_stays_so() {
    let mut server = Server::new(program());
    for (sex, seen) in [(0, 0), (1, 2), (2, 1), (3, 3)] {
        server.ask("monster 0 0 0 0 0");
        server.ask(&format!("set sex {sex}"));
        assert_eq!(server.ask("wear 5 11 0 1 6 2").numbers[7], seen);
        assert_eq!(server.ask("take 5").numbers[7], sex);
    }
}

/// Whatever was in memory before, poison and the sleep of a trap last as long as they say, and
/// not one hour more.
#[test]
fn poison_and_a_trap_wear_off() {
    let mut server = Server::new(program());
    // (what, the hours that it says)
    for (what, hours) in [
        ("drink", 9),
        ("eat", 200),
        ("sip", 3),
        ("taste", 2),
        ("trap", 12),
    ] {
        server.ask("player 0");
        let state = server.ask(what);
        let [effect] = &state.effects[..] else {
            panic!("{what}: {state:?}");
        };
        assert_eq!((effect.hours, effect.until_ended), (hours, false), "{what}");
        assert_eq!((effect.bonus, effect.caster), (0, false), "{what}");
        let before = server.ask(&format!("pulses {}", HOUR * hours as u32 + 1));
        assert_eq!(before.effects.len(), 1, "{what}: too early");
        assert_eq!(before.effects[0].hours, 0, "{what}");
        let after = server.ask(&format!("pulses {HOUR}"));
        assert_eq!((after.effects.len(), after.flags), (0, [0; 5]), "{what}");
    }
}

/// A player in another shape saves: their effects are what they were, and go on.
#[test]
fn a_save_in_another_shape_leaves_every_effect_alone() {
    let mut server = Server::new(program());
    server.ask("player 58");
    // Two effects of one spell on the same thing, one that costs mana, and a stun.
    server.ask("effect 3 6 1 18 0 0 0 0 0");
    server.ask("effect 3 4 2 18 0 0 0 0 0");
    server.ask("effect 69 0 0 0 2048 5 0 1 0");
    server.ask("stun 51");
    let before = server.ask("pulses 8");
    assert_eq!(before.effects.len(), 4);
    assert_eq!(before.effects[0].due, 4, "a stun counts rounds");
    assert_eq!(server.ask("shape"), before);

    // The effects end when they would, and are paid for, however often one saves.
    let mut paid = Vec::new();
    for _ in 0..12 {
        server.ask("pulses 150");
        let state = server.ask("shape");
        paid.push(before.mana - state.mana);
    }
    assert_eq!(paid, [0, 5, 5, 10, 10, 15, 15, 20, 20, 25, 25, 30]);
    let state = server.ask("pulses 300");
    let left: Vec<_> = state.effects.iter().map(|e| (e.of, e.hours)).collect();
    assert_eq!(left, [(69, 0)], "seven hours have passed");
    assert_eq!(state.flags[0] & PARALYSIS, 0);
}

/// Somebody who enters the game for the first time is of their race at once.
#[test]
fn a_new_character_has_the_flags_of_the_race() {
    let mut server = Server::new(program());
    for (race, flags) in [(0, 0), (58, FLYING), (2, INFRAVISION), (55, 1 << 27)] {
        server.ask(&format!("player {race}"));
        let new = server.ask("start");
        assert_eq!(new.flags, [flags, 0, 0, 0, 0], "race {race}");
        assert_eq!(server.ask("login").flags, new.flags, "race {race}");
    }
}

/// Whatever charmed somebody: when it ends, nothing is left of it.
#[test]
fn a_charm_that_ends_leaves_nothing() {
    let mut server = Server::new(program());
    // Charm, hypnosis, and the phantasm of a psionicist.
    for charm in [7, 130, 140] {
        server.ask("monster 0 0 0 0 0");
        let charmed = server.ask(&format!("charm {charm}"));
        assert_eq!((charmed.effects.len(), charmed.flags[0]), (1, CHARM));
        server.ask("set mana 0");
        // Its save is asked once in an hour, and no luck saves for ever.
        let free = server.ask("pulses 90000");
        assert_eq!((free.effects.len(), free.flags[0]), (0, 0), "{charm}");

        // They leave before: nobody pays for it any more.
        server.ask("monster 0 0 0 0 0");
        server.ask(&format!("charm {charm}"));
        let left = server.ask("free");
        assert_eq!((left.effects.len(), left.flags[0]), (0, 0), "{charm}");
        assert_eq!(server.ask("pulses 1000").mana, left.mana, "{charm}");
    }
    // A follower without a level costs no mana. The hour and the save then
    // treat the charm as an ordinary effect, even while the leader is near.
    for (level, trick) in [(0, 7), (1, 7), (0, 130), (1, 130)] {
        use conformance::effects::rust::{somebody, world};
        use conformance::arrivals::login;
        use game::class::{Class, Levels};
        use game::effects::lasting::Caster;
        use game::effects::saved;
        use game::skills::Skill;
        use game::world::live::Life;
        use game::world::live::player::Player;
        use rules::position::Position;

        server.ask("player 0");
        server.ask(&format!("set holder_level {level}"));
        server.ask("set level 1");
        let before = server.ask(&format!("charm {trick}"));
        let hour = server.ask("pulses 300");
        let login_again = server.ask("login");
        assert_eq!(before.effects[0].hours, 2);
        assert_eq!(before.effects[0].mana, i32::from(level));
        assert_eq!(hour.effects[0].hours, if level == 0 { 1 } else { 2 });
        assert_eq!(login_again.effects.len(), usize::from(level == 0));

        let mut world = world();
        let mut enter = |name, rank| {
            let mut one = somebody(&mut world);
            let classes = Levels::one(Class::Warrior, rank);
            one.life = Life::new(100, Position::Standing.into(), 0, classes);
            world.enter_player(login(name), one, Player::default())
        };
        let who = enter("Hero", level);
        let leader = enter("Other", 1);
        let skill = if trick == 7 {
            Skill::Charm
        } else {
            Skill::Hypnosis
        };
        let bond = game::following::by_magic(&world, who, leader, skill, 0).unwrap();
        world.charm(who, leader, bond).unwrap();
        let mut effects = world.character(who).unwrap().causes().effects().clone();
        let (id, one) = effects.list()[0];
        assert_eq!(one.left, before.effects[0].hours);
        let caster = Caster {
            mana: 200,
            is_near: true,
        };
        let after = effects.passes(id, Some(caster), false).unwrap();
        let (back, lost) = saved::of_save(&saved::in_save(&effects));
        assert!(lost.is_empty());
        let got = back
            .list()
            .first()
            .map(|(_, e)| (e.of, e.left, e.change.flags));
        let read = login_again
            .effects
            .first()
            .map(|e| (e.of, e.hours, e.flags));
        assert_eq!(
            (after.effect.left, i64::from(after.paid), got),
            (hour.effects[0].hours, before.mana - hour.mana, read),
            "{skill:?} at level {level}"
        );
    }
    // Neither when nobody is followed any more, or the flag was taken away.
    server.ask("monster 0 0 0 0 0");
    server.ask("charm 7");
    server.ask("set mana 0");
    server.ask(&format!("set off {CHARM}"));
    assert_eq!(server.ask("pulses 90000").effects, []);
    server.ask("monster 0 0 0 0 0");
    server.ask(&format!("effect 7 1 0 0 {CHARM} 0 0 0 0"));
    let free = server.ask("pulses 1000");
    assert_eq!((free.effects.len(), free.flags[0]), (0, 0));
}
