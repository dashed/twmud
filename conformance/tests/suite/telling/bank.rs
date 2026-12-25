//! Whoever puts gold into the bank, takes some out and asks for their balance: `game::bank` must say,
//! move and save what the server's own `bank` does.

use conformance::bank::{Purses, Visit};
use conformance::land::Own;
use conformance::world::NOW;

use super::socials::server;
use super::*;
use crate::shapes::{takes_shape, waits};

const DEPOSIT: u16 = 219;
const WITHDRAW: u16 = 220;
const BALANCE: u16 = 221;

const PLR_PKILLER: i64 = 1 << 3;

/// Both play their own bodies, or the second one has a shape and their body waits. Without them it is
/// a monster. The god hears of the hunters.
const CUSTOMERS: [usize; 2] = [0, 1];
const SHAPE: usize = 2;
const GOD: usize = 3;

const FULL: i64 = i32::MAX as i64;
const LEVEL: i64 = 1_800_000;
const HANDS: i64 = 2_000_000;

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    visits: Vec<(Visit, u32)>,
}

/// A number near one of these.
fn near(g: &mut Source, all: &[i64]) -> i64 {
    let number = *g.pick(all) + *g.pick(&[-1, 0, 0, 0, 1, 1_000]);
    number.clamp(0, FULL)
}

/// How much somebody wants to move, and how they type it.
fn some_sum(g: &mut Source, level: i64, [hand, bank]: Purses) -> String {
    let room = level * LEVEL - bank;
    let sum = match g.int(0..10) {
        0..4 => near(g, &[hand, bank, room, FULL - hand]),
        4..7 => g.int(1..=200_000),
        7 => 1,
        8 => 0,
        _ => -near(g, &[1, hand, bank]),
    };
    match g.int(0..12) {
        0 => (*g.pick(&[
            "",
            " ",
            " all",
            " x5",
            " 4294967297",
            " 99999999999999999999",
        ]))
        .to_owned(),
        1 => format!(" {sum}coins"),
        2 => format!("   +{} coins", sum.max(0)),
        _ => format!(" {sum}"),
    }
}

fn some_case(g: &mut Source) -> Case {
    let levels: Vec<i64> = (0..4).map(|_| *g.pick(&[1, 2, 10, 50, 51, 125])).collect();
    let mut somebody_with = |name: &str, level: i64| {
        let hand = near(g, &[0, 5_000, HANDS, HANDS, FULL]);
        let bank = near(
            g,
            &[
                0,
                40_000,
                level * LEVEL,
                level * LEVEL,
                level * LEVEL + 70_000,
                FULL,
            ],
        );
        Character {
            words: name.to_lowercase().as_str().into(),
            flags: some_of(g, &[PLR_PKILLER], 0.12) | some_of(g, &[PLR_COLOR], 0.5),
            affected: some_of(g, &[AFF_INVISIBLE], 0.2) | some_of(g, &[AFF_BLIND], 0.05),
            trust: *g.pick(&[0, 0, 0, 0, 3, 4, 9]),
            level,
            own: Some(Own {
                gold: [hand, bank].map(|gold| gold as i32),
                since: NOW.0,
                ..Own::default()
            }),
            ..somebody(name)
        }
    };
    let mut characters = vec![
        somebody_with("Ann", levels[0]),
        somebody_with("Ben", levels[1]),
        somebody_with("Cid", levels[2]),
        somebody_with("Gee", 125),
    ];
    characters[SHAPE].body = ACT_ISNPC;
    characters[SHAPE].own = None;
    characters[SHAPE].trust = 0;
    characters[GOD].trust = 9;
    let is_shape = g.bool();
    if is_shape {
        takes_shape(&mut characters, CUSTOMERS[1], SHAPE, None);
    }
    let mut scene = scene(characters);
    scene.land.items.clear();
    scene.land.ask_monsters();
    let play = (0..4).filter(|who| !is_shape || *who != CUSTOMERS[1]);
    scene.connections = play.map(Some).collect();
    let gold = |who: usize| {
        let own = scene.land.characters[who].own.as_ref();
        own.map_or([0; 2], |own| own.gold.map(i64::from))
    };
    let visits = (0..12).map(|_| {
        let who = match g.bool_with(0.06) {
            true => SHAPE,
            false if is_shape => CUSTOMERS[0],
            false => *g.pick(&CUSTOMERS),
        };
        let command = *g.pick(&[
            DEPOSIT, DEPOSIT, DEPOSIT, DEPOSIT, WITHDRAW, WITHDRAW, WITHDRAW, WITHDRAW, BALANCE,
            218, 222,
        ]);
        let argument = some_sum(g, levels[who], gold(who));
        let visit = Visit {
            who,
            command,
            argument,
        };
        (visit, g.int(0..100_000))
    });
    Case {
        visits: visits.collect(),
        scene,
    }
}

const SEEN: [&str; 15] = [
    "a deposit",
    "a god above the limit",
    "a hunter",
    "a poster",
    "a withdrawal",
    "all of it",
    "hands too full",
    "more than the bank holds",
    "no monsters",
    "not enough in hand",
    "not enough in the bank",
    "not for the bank",
    "nothing to move",
    "somebody in another shape",
    "the bank gives back",
];

#[test]
fn the_bank_keeps_gold_as_the_servers_does() {
    let mut server = server();
    reaches(&SEEN, 1500, some_case, |case| {
        server.lay_out(&case.scene);
        server.hears(GOD);
        let mut ours = Ours::new(&case.scene);
        ours.hears = Some(GOD);
        // The gold of whoever has a shape is with the shape. The server leaves a copy of the number in
        // the body that waits, and writes over it when they come back.
        let purses = |server: &mut Server| {
            let mut purses = server.purses();
            for (who, purse) in purses.iter_mut().enumerate() {
                if waits(&case.scene.land.characters, who) {
                    purse[0] = 0;
                }
            }
            purses
        };
        let mut had = purses(&mut server);
        assert_eq!(ours.purses(), had, "before anybody comes");
        for (visit, seed) in &case.visits {
            server.chances(*seed);
            ours.chances(*seed);
            let (theirs, took) = server.banks(visit);
            assert_eq!(ours.banks(visit), (theirs.clone(), took), "{visit:?}");
            let has = purses(&mut server);
            assert_eq!(ours.purses(), has, "{visit:?}, after {theirs:?}");
            assert_eq!(ours.land.world.check(), Vec::<String>::new());
            for (had, has) in had.iter().zip(&has) {
                assert_eq!(had.iter().sum::<i64>(), has.iter().sum::<i64>(), "a coin");
            }
            let trust = case.scene.land.characters[visit.who].trust;
            note(visit, took, trust, &theirs, had[visit.who], has[visit.who]);
            let is_shape = case.scene.land.characters[visit.who].shape_of.is_some();
            cover(is_shape && took, "somebody in another shape");
            had = has;
        }
    });
}

fn note(visit: &Visit, took: bool, trust: i64, events: &[Event], had: Purses, has: Purses) {
    let read = events.iter().filter_map(|event| match event {
        Event::Read(who, text) if *who == visit.who || *who == GOD => {
            Some(String::from_utf8_lossy(text.as_bytes()).into_owned())
        }
        _ => None,
    });
    let read = read.collect::<String>();
    let is_done = read.contains("Thank you");
    let saved = events.contains(&Event::Saved(visit.who));
    assert_eq!(saved, is_done && visit.command == DEPOSIT, "{visit:?}");
    cover(saved, "a deposit");
    cover(is_done && !saved, "a withdrawal");
    cover(
        is_done && !saved && had[0] >= HANDS && trust > 3,
        "a god above the limit",
    );
    cover(read.contains("No guard hall"), "a hunter");
    cover(read.contains("a poster on the wall"), "a poster");
    cover(is_done && has.contains(&0), "all of it");
    cover(read.contains("possibly carry"), "hands too full");
    cover(read.contains("Regulations"), "more than the bank holds");
    cover(read.contains("deal with monsters"), "no monsters");
    cover(read.contains("enough for that"), "not enough in hand");
    cover(
        read.contains("enough in the bank"),
        "not enough in the bank",
    );
    cover(!took && read.is_empty(), "not for the bank");
    cover(read.contains("Go away"), "nothing to move");
    cover(read.contains("no longer hold"), "the bank gives back");
}
