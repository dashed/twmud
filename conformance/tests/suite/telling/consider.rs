//! How somebody would do in a fight: `game::fight::consider` must show what `do_consider` in the
//! server's own act.info.c shows.

use conformance::land::Own;
use conformance::movement::flag::{ACT_IMMORTAL, ACT_POLYSELF, AFF_BLIND};
use game::effects::numbers::{Numbers, Strength};
use game::slot::Slot;
use game::world::code::{Code, ItemKind};
use game::world::flags::AffectFlags;

use super::looking::{both, does, shown};
use super::*;
use crate::shapes::takes_shape;

const ACT_SPEC: i64 = 1;
const APPLY_DAMROLL: i64 = 19;

/// What each of the three comparisons can say, and what else there is.
const SEEN: [&str; 40] = [
    "Consider killing who?",
    "Easy! Very easy indeed!",
    "borrow a cross",
    "Too easy to be",
    "Not a problem",
    "Rather easy",
    ":  Easy.",
    "Fairly easy",
    "perfect match",
    "need some luck",
    "a lot of luck!",
    "great equipment",
    "feel lucky",
    "Are you crazy",
    "ARE mad",
    "not have near as many",
    "very little hitpoints",
    "much lower than yours",
    "could use a boost",
    "is catching up.",
    "almost as many",
    "slightly greater hitpoints",
    "a little more hitpoints",
    "quite a few more",
    "much more hitpoints",
    "many more hitpoints",
    "hit points go",
    "MUCH less",
    "a lot less",
    "quite a bit less",
    "not as much as",
    "catching up to",
    "almost the same",
    "slightly greater than",
    "a little bit greater",
    "damage is greater",
    "much greater",
    "kicks your butt",
    "damage blows you",
    "special powers",
];

const FAR_ABOVE: &str = "more than 100 levels above";

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    seed: u32,
    asks: Vec<Say>,
}

fn some_case(g: &mut Source) -> Case {
    let level = *g.pick(&[1, 20, 50, 120]);
    let hit_points = g.int(1..=600);
    let who = Character {
        level,
        trust: *g.pick(&[0, 0, 0, 7]),
        hit_points: Some(hit_points),
        affected: some_of(g, &[AFF_BLIND, AFF_DETECT_INVISIBLE], 0.1)
            | some_of(g, &[AffectFlags::BERSERK.0.cast_signed()], 0.3),
        // Nobody rages without skills, and in the server nobody here has any without this one.
        search: 1,
        own: Some(Own {
            numbers: Numbers {
                strength: Strength {
                    points: g.int(3..=25),
                    percent: 0,
                },
                damage_bonus: g.int(0..=10),
                dice: g.int(0..=4),
                sides: g.int(1..=8),
                ..Numbers::default()
            },
            ..Own::default()
        }),
        ..somebody("Alia")
    };
    let mut characters = vec![who];
    for words in ["guard one", "guard two", "guard three", "guard four"] {
        // Where an answer ends, and where the next one begins.
        let more = *g.pick(&[-10, -5, -3, -2, -1, 0, 1, 2, 3, 5, 10, 60, 100, 130]);
        let more_left = *g.pick(&[-200, -150, -100, -50, -25, 0, 15, 35, 75, 115, 155]);
        let (more, more_left) = (more + g.int(0..=1), more_left + g.int(0..=1));
        characters.push(Character {
            words: words.into(),
            body: ACT_ISNPC | some_of(g, &[ACT_SPEC], 0.5) | some_of(g, &[ACT_IMMORTAL], 0.05),
            level: (level + more).clamp(1, 250),
            hit_points: Some((hit_points + more_left).max(1)),
            affected: some_of(g, &[AFF_INVISIBLE], 0.05),
            ..somebody("a guard")
        });
    }
    // Two more, of whom one is in the shape of a monster.
    let mut borin = Character {
        words: "borin".into(),
        ..somebody("Borin")
    };
    characters.push(borin.clone());
    (borin.words, borin.name) = ("cora".into(), "Cora".into());
    characters.push(borin);
    characters.push(Character {
        words: "wolf".into(),
        body: ACT_ISNPC,
        ..somebody("a wolf")
    });
    takes_shape(&mut characters, 6, 7, None);
    assert!(characters[7].body & ACT_POLYSELF != 0);
    let mut scene = scene(characters);
    // No light, now and then.
    scene.land.rooms[0].night = g.bool_with(0.03);
    scene.special = (1..=4).filter(|_| g.bool_with(0.6)).collect();
    let wields = |g: &mut Source, who| {
        let is_weapon = g.bool_with(0.9);
        let sides = if g.bool_with(0.1) { 0 } else { g.int(1..=20) };
        Thing {
            place: Place::Worn(who, Slot::Wielded as usize),
            kind: (if is_weapon {
                ItemKind::Weapon
            } else {
                ItemKind::Light
            })
            .number()
            .into(),
            values: [0, g.int(0..=8), sides, 3],
            effects: vec![(APPLY_DAMROLL, g.int(-3..=20))],
            ..thing("sword", "a sword")
        }
    };
    let armed = (0..=4).filter(|_| g.bool_with(0.6)).collect::<Vec<_>>();
    scene.land.items = armed.into_iter().map(|who| wields(g, who)).collect();
    scene.land.ask_monsters();
    let asks = ["guard", "2.guard", "three", "4.guard"].map(str::to_owned);
    let others = ["alia", "self", "borin", "wolf", "sword", "", " guard one"];
    let mut asks = asks.to_vec();
    asks.push((*g.pick(&others)).to_owned());
    Case {
        asks: asks.iter().map(|ask| does(0, "consider", ask)).collect(),
        seed: g.int(0..=u32::MAX),
        scene,
    }
}

#[test]
fn a_fight_looks_as_hard_as_the_server_says() {
    let mut server = Server::new(program());
    let outcomes = [&SEEN[..], &[FAR_ABOVE]].concat();
    reaches(&outcomes, 1_000, some_case, |case| {
        let level = |who: usize| case.scene.land.characters[who].level;
        let above: Vec<_> = (1..=4).map(|guard| level(guard) - level(0)).collect();
        // Whoever is mad is so for one of these.
        let far_above = above.iter().all(|more| !(11..=100).contains(more));
        let mut ours = both(&mut server, &case.scene, case.seed);
        for ask in &case.asks {
            for event in shown(&mut server, &mut ours, ask) {
                let Event::Read(0, text) = event else {
                    panic!("nobody else reads anything")
                };
                let read = String::from_utf8_lossy(text.as_bytes());
                for part in SEEN {
                    cover(read.contains(part), part);
                }
                cover(far_above && read.contains("ARE mad"), FAR_ABOVE);
            }
        }
    });
}
