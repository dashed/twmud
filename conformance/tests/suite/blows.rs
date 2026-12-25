//! The numbers of a blow, in `rules::blows` and in the C++ server (`drive/combat.c`).

mod death;
mod killed;
mod round;
mod tables;
mod whole;
mod whom;

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::blow::plays_deaths;
use conformance::combat::number::{
    ACT_ISNPC, ACT_POLYSELF, AFF_BLIND, AFF_SANCTUARY, AFF2_HASTE, AFF2_SLOW, AFF2_TOLERANCE,
    ITEM_WEAPON, TYPE_HIT, WIELD,
};
use conformance::combat::{Answer, Event, Server};
use conformance::compile::{Build, driver};
use ephyra::Source;
use rules::blows::{
    Harm, Landing, Pace, Sight, Skin, Striker, Struck, Wards, With, arrives, blows_of_a_monster,
    blows_of_a_player, chance_to_hit, is_desperate, is_exhausted, of_the_desperate,
    of_the_exhausted, resisted,
};
use rules::flags::{Immunities, Immunity};

use crate::{cover, reaches};

fn server() -> Server {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    let mut server = Server::new(PROGRAM.get_or_init(|| driver("combat", Build::Normal)));
    plays_deaths(&mut server);
    server
}

const ON_LAND: i64 = 1;
const UNDER_WATER: i64 = 9;
const SKILL_BLIND_FIGHTING: i64 = 328;
/// `TYPE_UNDEFINED`: nothing is known of it, and nothing helps against it.
const OF_NO_KIND: i64 = -1;

/// Two people, 0 and 1, in a room.
fn two_people(server: &mut Server, sector: i64) {
    for request in [
        "new",
        &format!("room 0 {sector}"),
        "character 0",
        "character 0",
    ] {
        server.set(request);
    }
}

fn immune(server: &mut Server, who: usize, to: &Immunity) {
    server.set(format_args!("be {who} immune {}", to.immune.0));
    server.set(format_args!("be {who} resists {}", to.resistant.0));
    server.set(format_args!("be {who} suffers {}", to.susceptible.0));
}

/// Every number that a weapon, a spell or a skill can have, and some that none has, against
/// somebody who is immune to one thing, and who swims or not.
#[test]
fn everything_does_the_harm_that_it_does_in_the_server() {
    const DAMAGE: i32 = 2_000;
    let mut server = server();
    let mut known = 0;
    for (sector, under_water) in [(ON_LAND, false), (UNDER_WATER, true)] {
        two_people(&mut server, sector);
        for bit in 0..Immunities::BARD.0.trailing_zeros() {
            let to = Immunity {
                immune: Immunities(1 << bit),
                ..Immunity::default()
            };
            immune(&mut server, 0, &to);
            for number in -1..=520 {
                let harm = Harm::of(number);
                known += usize::from(harm.is_some());
                let there = server
                    .does(format_args!("resist 0 {DAMAGE} {number}"))
                    .answer;
                let here = arrives(DAMAGE, harm, under_water, &to);
                assert_eq!(i64::from(here), there, "{number} {to:?} {under_water}");
            }
        }
    }
    assert_eq!(known, 2 * 18 * 60);
}

/// Up to so much damage nothing overflows in the server. The most that a blow does is far below.
const MOST: i32 = 100_000_000;

/// Often one that is just at the end of what a rule tells apart, and often a small one.
fn damage(g: &mut Source) -> i32 {
    match g.int(0..4) {
        0 => g.int(0..=3),
        1 => g.int(0..=100),
        2 => g.int(0..=2_000),
        _ => g.int(0..=MOST),
    }
}

fn immunities(g: &mut Source) -> Immunities {
    let all = Immunities::BARD.0 * 2 - 1;
    match g.int(0..3) {
        0 => Immunities(0),
        1 => Immunities(1 << g.int(0..=18)),
        _ => Immunities(g.int(0..=all)),
    }
}

/// How much somebody has left of what they can have.
#[derive(Clone, Copy, Debug)]
enum Left {
    /// 15% of it, and so many more.
    AtTheEnd(i64),
    /// This much, if they can have that.
    Number(i64),
}

impl Left {
    fn of(self, most: i64) -> i64 {
        match self {
            Left::AtTheEnd(more) => most * 15 / 100 + more,
            Left::Number(number) => number.min(most),
        }
    }
}

fn left(g: &mut Source) -> Left {
    match g.int(0..3) {
        0 => Left::AtTheEnd(g.int(-1..=1)),
        1 => Left::Number(g.int(99..=102)),
        _ => Left::Number(g.int(1..=2_000)),
    }
}

#[derive(Clone, Debug)]
struct Protected {
    damage: i32,
    number: i64,
    immunity: Immunity,
    wards: Wards,
    is_player: bool,
    under_water: bool,
    /// Of whoever strikes.
    movement: Left,
    hit_points: Left,
    /// How many hit points they can have, but for what their age adds.
    most: i64,
    with: With,
}

fn protected(g: &mut Source) -> Protected {
    let with = match g.int(0..4) {
        0 => With::Magic,
        1 => With::Nature {
            level: g.int(1..=20),
        },
        2 => With::Hands,
        _ => With::Weapon {
            hit_bonus: g.int(-1..=6),
        },
    };
    let number = match with {
        With::Magic => g.int(-1..TYPE_HIT),
        With::Nature { .. } => g.int(TYPE_HIT..=TYPE_HIT + 13),
        With::Hands => TYPE_HIT,
        With::Weapon { .. } => g.int(TYPE_HIT + 1..=TYPE_HIT + 13),
    };
    Protected {
        damage: damage(g),
        number,
        immunity: Immunity {
            resistant: immunities(g),
            immune: immunities(g),
            susceptible: immunities(g),
        },
        wards: Wards {
            sanctuary: g.bool(),
            tolerance: g.bool(),
        },
        is_player: g.bool(),
        under_water: g.int(0..4) == 0,
        movement: left(g),
        hit_points: left(g),
        most: g.int(1..=2_000),
        with,
    }
}

/// The first of the two is somebody who strikes so.
fn strikes_with(server: &mut Server, with: With) {
    match with {
        With::Nature { level } => {
            server.set(format_args!("be 0 body {ACT_ISNPC}"));
            server.set(format_args!("be 0 level_2 {level}"));
        }
        With::Weapon { hit_bonus } => {
            server.set(format_args!("item {ITEM_WEAPON} 0 1 1 1 0 0 1"));
            // APPLY_HITROLL and APPLY_HITNDAM, and one that does not count.
            server.set(format_args!("apply 0 18 {}", hit_bonus - 1));
            server.set("apply 0 40 1");
            server.set("apply 0 19 5");
            server.set(format_args!("wear 0 0 {WIELD}"));
        }
        With::Magic | With::Hands => {}
    }
}

const WARDED: &str = "they have a ward, and are immune or resist";
const EXHAUSTED: &str = "whoever strikes is exhausted";
const DESPERATE: &str = "whoever strikes is desperate";
const AS_USUAL: &str = "whoever strikes has just as much as makes them neither";
const THROUGH: &str = "a weapon gets through a skin";
const STOPPED: &str = "a weapon does not get through a skin";
const NOTHING_LEFT: &str = "nothing is left of it";

/// What is left of damage to somebody, one step after the other: what guards them, how whoever
/// strikes feels, what they are immune to, and whether it gets through their skin.
#[test]
fn as_much_damage_is_left_as_in_the_server() {
    let mut server = server();
    let outcomes = [
        WARDED,
        EXHAUSTED,
        DESPERATE,
        AS_USUAL,
        THROUGH,
        STOPPED,
        NOTHING_LEFT,
    ];
    reaches(&outcomes, 400, protected, |case| {
        let sector = if case.under_water {
            UNDER_WATER
        } else {
            ON_LAND
        };
        two_people(&mut server, sector);
        immune(&mut server, 1, &case.immunity);
        let affected = i64::from(case.wards.sanctuary) * AFF_SANCTUARY;
        server.set(format_args!("be 1 affected {affected}"));
        let affected = i64::from(case.wards.tolerance) * AFF2_TOLERANCE;
        server.set(format_args!("be 1 affected2 {affected}"));
        if !case.is_player {
            server.set(format_args!("be 1 body {ACT_ISNPC}"));
        }
        // No blow here is the end of them.
        server.set(format_args!("be 1 hit {}", i32::MAX));
        strikes_with(&mut server, case.with);
        server.set(format_args!("be 0 max_hit {}", case.most));
        let most = server.does("see").seen.body(0).clone();
        let hit_points = case.hit_points.of(most.most_hit_points);
        let movement = case.movement.of(most.most_movement);
        server.set(format_args!("be 0 hit {hit_points}"));
        server.set(format_args!("be 0 move {movement}"));

        let (movement, most_movement) = (movement as i16, most.most_movement as i32);
        let (hit_points, most_hit_points) = (hit_points as i32, most.most_hit_points as i32);
        let exhausted = is_exhausted(movement, most_movement);
        let desperate = is_desperate(hit_points, most_hit_points);
        let mut expected = case.wards.soften(case.damage, case.is_player);
        if exhausted {
            expected = of_the_exhausted(expected);
        }
        if desperate {
            expected = of_the_desperate(expected);
        }
        let harm = Harm::of(case.number as i32);
        expected = arrives(expected, harm, case.under_water, &case.immunity);
        let skin = Skin::of(case.immunity.immune);
        let felt = expected;
        if let Some(skin) = skin {
            expected = skin.let_through(expected, case.with);
        }

        let answer = server.does(format_args!("trivia 0 1 {} {}", case.damage, case.number));
        assert_eq!(answer.answer, i64::from(expected));
        // Whether it tells them is drawn.
        let is_coin =
            |event: &&Event| matches!(event, Event::Drew(how, [1, 2], _) if how == "number");
        let coins = usize::from(exhausted) + usize::from(desperate);
        assert_eq!(answer.events.iter().filter(is_coin).count(), coins);

        let immunity = harm.map(Harm::immunity).unwrap_or_default();
        let spared = case.immunity.immune.with(case.immunity.resistant);
        let warded = case.wards.sanctuary || case.wards.tolerance;
        let by_weapon = felt > 0 && skin.is_some() && matches!(case.with, With::Weapon { .. });
        cover(warded && spared.has(immunity), WARDED);
        cover(exhausted, EXHAUSTED);
        cover(desperate, DESPERATE);
        let at_the_end = |left| matches!(left, Left::AtTheEnd(0));
        cover(at_the_end(case.movement) && !exhausted, AS_USUAL);
        cover(by_weapon && expected == felt, THROUGH);
        cover(by_weapon && expected < felt, STOPPED);
        cover(case.damage > 0 && expected == 0, NOTHING_LEFT);
    });
}

/// What comes from a shield of fire and the like, to somebody with wards.
#[test]
fn a_shield_hurts_as_much_as_in_the_server() {
    const SOFTENED: &str = "a ward makes it less";
    const ONE: &str = "a ward leaves 1 of nothing";
    let mut server = server();
    let inputs = |g: &mut Source| {
        let wards = Wards {
            sanctuary: g.bool(),
            tolerance: g.bool(),
        };
        let immunity = Immunity {
            resistant: immunities(g),
            immune: immunities(g),
            susceptible: immunities(g),
        };
        (damage(g), wards, immunity, Immunities(1 << g.int(0..=12)))
    };
    reaches(
        &[SOFTENED, ONE],
        400,
        inputs,
        |(damage, wards, to, harm)| {
            two_people(&mut server, ON_LAND);
            immune(&mut server, 0, &to);
            let affected = i64::from(wards.sanctuary) * AFF_SANCTUARY;
            server.set(format_args!("be 0 affected {affected}"));
            let affected = i64::from(wards.tolerance) * AFF2_TOLERANCE;
            server.set(format_args!("be 0 affected2 {affected}"));
            let softened = wards.soften_shield(damage);
            let there = server.does(format_args!("ward 0 {damage} {}", harm.0));
            assert_eq!(i64::from(resisted(softened, harm, &to)), there.answer);
            cover(softened < damage, SOFTENED);
            cover(softened > damage, ONE);
        },
    );
}

fn hits(answer: &Answer) -> bool {
    let damages = |event: &Event| matches!(event, Event::Drew(how, [1, 1], _) if how == "dice");
    answer.events.iter().any(damages)
}

/// The number just below the chance hits, and the chance itself misses.
#[test]
fn a_blow_hits_as_often_as_in_the_server() {
    const SELDOM: &str = "it hits with a 1 only";
    const ALWAYS: &str = "it always hits";
    const IN_THE_DARK: &str = "whoever strikes is blind, and it makes a difference";
    const FEELS: &str = "their skill helps the blind";
    const CROWD: &str = "ten or more fight the same one";
    const NO_MORTAL: &str = "a level above those of mortals counts";
    let mut server = server();
    let inputs = |g: &mut Source| {
        let level = |g: &mut Source| match g.int(0..4) {
            0 => g.int(1..=20),
            1 => g.int(120..=200),
            _ => g.int(1..=125),
        };
        let striker = Striker {
            level: level(g),
            hit_bonus: g.int(-20..=150),
            dexterity: g.int(1..=25),
            sight: *g.pick(&[Sight::Sees, Sight::Blind, Sight::Feels]),
        };
        let struck = Struck {
            level: level(g),
            armor: match g.int(0..3) {
                0 => g.int(-250..=-190),
                1 => g.int(-200..=200),
                _ => g.int(0..=100),
            },
            dexterity: g.int(1..=25),
            attackers: g.int(0..=20),
        };
        // Whether the blind know how to fight so. It then depends on a draw.
        (striker, struck, g.bool())
    };
    let outcomes = [SELDOM, ALWAYS, IN_THE_DARK, FEELS, CROWD, NO_MORTAL];
    reaches(&outcomes, 400, inputs, |(striker, struck, knows)| {
        let chance = chance_to_hit(striker, struck);
        // The numbers that are drawn, the lowest of which is 0.
        let mut skill = Vec::new();
        let mut hits_with = |number: i64| {
            two_people(&mut server, ON_LAND);
            for who in 0..2 {
                server.set(format_args!("be {who} body {ACT_ISNPC}"));
            }
            server.set(format_args!("be 0 level_2 {}", striker.level));
            server.set(format_args!("be 0 to_hit {}", striker.hit_bonus));
            server.set(format_args!("be 0 dexterity {}", striker.dexterity));
            server.set("be 0 dice 1");
            server.set("be 0 sides 1");
            server.set(format_args!("be 1 level_2 {}", struck.level));
            server.set(format_args!("be 1 armor {}", struck.armor));
            server.set(format_args!("be 1 dexterity {}", struck.dexterity));
            server.set(format_args!("be 1 attackers {}", struck.attackers));
            if striker.sight != Sight::Sees {
                server.set(format_args!("be 0 affected {AFF_BLIND}"));
            }
            skill.clear();
            match striker.sight {
                Sight::Feels => skill.push(49),
                Sight::Blind if knows => skill.push(50),
                Sight::Sees | Sight::Blind => {}
            }
            if !skill.is_empty() {
                server.set(format_args!("be 0 skill_{SKILL_BLIND_FIGHTING} 50"));
            }
            let choices: Vec<String> = skill.iter().map(|n: &i64| n.to_string()).collect();
            server.set(format_args!("choices {} {}", choices.join(" "), number - 1));
            hits(&server.does("blow 0 1 -1"))
        };
        let last = i64::from(chance - 1).min(100);
        assert!(hits_with(last), "{last} hits, for the chance is {chance}");
        if chance <= 100 {
            let first = i64::from(chance);
            assert!(!hits_with(first), "{first} misses");
        }

        let with = |striker: Striker, struck: Struck| chance_to_hit(striker, struck);
        let seeing = Striker {
            sight: Sight::Sees,
            ..striker
        };
        let sees = with(seeing, struck);
        cover(chance == 2, SELDOM);
        cover(chance > 100, ALWAYS);
        cover(chance < sees, IN_THE_DARK);
        cover(striker.sight == Sight::Feels && chance > 3, FEELS);
        cover(struck.attackers >= 10, CROWD);
        cover(striker.level > 125 || struck.level > 125, NO_MORTAL);
    });
}

/// Every skin, against monsters of every level around the ones that get through it, and against
/// weapons that are a little better or worse than it.
#[test]
fn a_skin_lets_through_as_much_as_in_the_server() {
    const DAMAGE: i32 = 100;
    let mut server = server();
    let monsters = (1..=20).map(|level| With::Nature { level });
    let weapons = (-1..=6).map(|hit_bonus| With::Weapon { hit_bonus });
    let all: Vec<_> = monsters.chain(weapons).chain([With::Hands]).collect();
    for immune in [
        Immunities::NONMAG,
        Immunities::PLUS1,
        Immunities::PLUS2,
        Immunities::PLUS3,
        Immunities::PLUS4,
    ] {
        let skin = Skin::of(immune).expect("a skin");
        for with in &all {
            two_people(&mut server, ON_LAND);
            let immunity = Immunity {
                resistant: Immunities(0),
                immune,
                susceptible: Immunities(0),
            };
            crate::blows::immune(&mut server, 1, &immunity);
            strikes_with(&mut server, *with);
            // They are not exhausted, which would count as well.
            server.set("be 0 move 1000");
            server.set("be 1 hit 1000");
            // A number that makes no blow worse.
            server.set("choices 0");
            // Of bare hands the server knows by the kind of the blow.
            let number = match with {
                With::Weapon { .. } => TYPE_HIT + 1,
                _ => TYPE_HIT,
            };
            let after = server.does(format_args!("damage 0 1 {DAMAGE} {number}"));
            let lost = 1000 - after.seen.body(1).hit;
            let expected = skin.let_through(DAMAGE, *with);
            assert_eq!(lost, i64::from(expected), "{immune:?}, {with:?}");
        }
    }
}

/// Two of the sixty numbers make a blow worse, if it does anything.
#[test]
fn blows_land_as_in_the_server() {
    let mut server = server();
    for damage in [0, 1, 2, 7, 50] {
        for number in 1..=60 {
            two_people(&mut server, ON_LAND);
            for who in 0..2 {
                server.set(format_args!("be {who} body {ACT_ISNPC}"));
            }
            server.set("be 1 hit 1000");
            server.set(format_args!("choices {}", number - 1));
            let after = server.does(format_args!("damage 0 1 {damage} {OF_NO_KIND}"));
            let landing = Landing::drawn(number, damage);
            let lost = 1000 - after.seen.body(1).hit;
            assert_eq!(
                lost,
                i64::from(landing.damage(damage)),
                "{damage}, {number}"
            );
            let said = |what: &str| {
                let is_it =
                    |event: &Event| matches!(event, Event::Act { text, .. } if text.contains(what));
                after.events.iter().any(is_it)
            };
            let read = match (said("double damage"), said("$CRcritical")) {
                (false, false) => Landing::Plain,
                (false, true) => Landing::Critical,
                (true, false) => Landing::Severe,
                (true, true) => panic!("both at once: {damage}, {number}"),
            };
            assert_eq!(read, landing, "{damage}, {number}");
        }
    }
}

/// Monsters, players, and players in the shape of a monster, who are hasty or slow or both.
#[test]
fn everybody_has_as_many_blows_as_in_the_server() {
    // SKILL_MELEE1 to 11
    const MELEE: [i64; 11] = [193, 194, 195, 198, 215, 216, 217, 218, 219, 220, 221];
    let mut server = server();
    let mut ask = |body: i64, own: i64, bonus: i64, pace: i64, skills: i64| {
        two_people(&mut server, ON_LAND);
        server.set(format_args!("be 0 body {body}"));
        server.set(format_args!("be 0 attacks {own}"));
        server.set(format_args!("be 0 bonus {bonus}"));
        server.set(format_args!("be 0 affected2 {pace}"));
        for (place, skill) in MELEE.into_iter().enumerate() {
            // As good as sure, or not learned at all.
            let learned = if (place as i64) < skills { 200 } else { 0 };
            server.set(format_args!("be 0 skill_{skill} {learned}"));
        }
        server.does("attacks 0").answer
    };
    for bonus in -2..=12 {
        for own in -1..=12 {
            for (pace, hasty, slow) in [
                (0, false, false),
                (AFF2_HASTE, true, false),
                (AFF2_SLOW, false, true),
                (AFF2_HASTE | AFF2_SLOW, true, true),
            ] {
                let there = ask(ACT_ISNPC, own, bonus, pace, 0);
                let here = blows_of_a_monster(own as i16, bonus as i16);
                assert_eq!(i64::from(here), there, "a monster: {own} {bonus}");
                let pace_here = Pace {
                    bonus: bonus as i32,
                    hasty,
                    slow,
                };
                let here = blows_of_a_player(own as i32, pace_here);
                let there = ask(ACT_ISNPC | ACT_POLYSELF, own, bonus, pace, 0);
                assert_eq!(i64::from(here), there, "a shape: {own} {pace_here:?}");
                if own >= 1 {
                    let there = ask(0, 0, bonus, pace, own - 1);
                    assert_eq!(i64::from(here), there, "a player: {own} {pace_here:?}");
                }
            }
        }
    }
}
