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
use conformance::combat::number::{ACT_ISNPC, AFF_BLIND};
use conformance::combat::{Answer, Event, Server};
use conformance::compile::{Build, driver};
use ephyra::Source;
use rules::blows::{Landing, Sight, Striker, Struck, chance_to_hit};

use crate::{cover, reaches};

fn server() -> Server {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    let mut server = Server::new(PROGRAM.get_or_init(|| driver("combat", Build::Normal)));
    plays_deaths(&mut server);
    server
}

const SKILL_BLIND_FIGHTING: i64 = 328;
/// `TYPE_UNDEFINED`: nothing is known of it, and nothing helps against it.
const OF_NO_KIND: i64 = -1;

/// Two people, 0 and 1, in a room.
fn two_people(server: &mut Server) {
    // The room is a street.
    for request in ["new", "room 0 1", "character 0", "character 0"] {
        server.set(request);
    }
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
            two_people(&mut server);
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

/// Two of the sixty numbers make a blow worse, if it does anything.
#[test]
fn blows_land_as_in_the_server() {
    let mut server = server();
    for damage in [0, 1, 2, 7, 50] {
        for number in 1..=60 {
            two_people(&mut server);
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
