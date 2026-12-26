//! Plants grow in the wild: `game::plants` must do as the server's own `GrowPlants`.

use conformance::movement::flag::{BRUJAH_RM, DEATH, GOD_RM, IMMORT_RM};
use conformance::scratch_for_process;
use conformance::shops::Goods;
use game::newcomers::CannotMake;
use game::plants::Grown;

use super::*;

/// All that can grow, and the last of the numbers that the small world has besides those of the land.
const KINDS: [std::ops::RangeInclusive<i64>; 2] = [8716..=8743, 8751..=8754];
const BEFORE: i64 = 33_300;
const GOD: usize = 2;

const CLOSED: [i64; 4] = [DEATH, IMMORT_RM, GOD_RM, BRUJAH_RM];
/// A plant does not mind these.
const OTHERS: [i64; 2] = [DARK, INDOORS];

const WEAPON: i64 = 5;
const OTHER: i64 = 12;

#[derive(Clone, Debug)]
struct Season {
    scene: Scene,
    goods: Goods,
    seed: u32,
    hours: u32,
}

fn some_season(g: &mut Source) -> Season {
    let count = g.int(1..=5);
    let rooms = (0..count).map(|_| Room {
        flags: some_of(g, &CLOSED, 0.15) | some_of(g, &OTHERS, 0.3),
        sector: if g.bool() {
            g.int(2..=5)
        } else {
            g.int(0..=11)
        },
        ..Room::default()
    });
    let mut rooms: Vec<_> = rooms.collect();
    // Somewhere they can grow, or the server looks for such a room without end.
    rooms.push(Room {
        sector: g.int(2..=5),
        ..Room::default()
    });
    let mut characters = ["Ann", "Ben", "Cid"].map(somebody).to_vec();
    for who in &mut characters {
        who.room = Some(g.int(0..rooms.len()));
    }
    characters[GOD].trust = 9;
    characters[GOD].groups |= 1;
    let mut scene = scene(characters);
    scene.land.rooms_before = BEFORE;
    scene.land.rooms = rooms;
    scene.land.items.clear();
    scene.writing = if g.bool_with(0.2) { vec![0] } else { vec![] };

    let mut items = Goods::default().items;
    for kind in KINDS.into_iter().flatten() {
        if g.bool_with(0.1) {
            continue; // no file describes it
        }
        // A weapon can be a special one, which takes more draws.
        let what = *g.pick(&[OTHER, OTHER, WEAPON]);
        items += &format!(
            "#{kind}\nplant~\nplant {kind}~\nA plant.~\n~\n{what} 0 1\n{kind} 1 1 0\n1 1 0\n0 0 0\n"
        );
    }
    Season {
        scene,
        goods: Goods {
            items,
            shops: String::new(),
        },
        seed: g.int(1..=1_000_000),
        hours: g.int(1..=8),
    }
}

/// The dice fall alike in both, so the same grow in the same rooms, and whoever is there reads of it.
#[test]
fn the_same_plants_grow() {
    let mut server = Server::new(program());
    let dir = scratch_for_process("plants");
    let outcomes = [
        "nothing grows",
        "one grows",
        "several grow",
        "two in one room",
        "one is special",
        "somebody reads of it",
        "nobody is there",
        "one that no file describes",
    ];
    reaches(&outcomes, 400, some_season, |case| {
        let case = &case;
        server.lay_out(&case.scene);
        server.stocks(&case.goods, &dir);
        let mut ours = Ours::with_goods(&case.scene, &case.goods);
        listens(&mut ours, &mut server, GOD);
        server.chances(case.seed);
        ours.chances(case.seed);
        // One of the generators begins with the clock, so with the same numbers in each case. Only later
        // hours get to others.
        for _ in 0..case.hours {
            let theirs = server.grow();
            let (harvest, our) = ours.grow();
            with_the_log(GOD, &our, &theirs);
            let [stores, ..] = server.stores();
            assert_eq!(ours.stores()[0], stores);
            assert_eq!(ours.land.world.check(), Vec::<String>::new());

            let grown = harvest.iter().flatten().count();
            cover(grown == 0, "nothing grows");
            cover(grown == 1, "one grows");
            cover(grown > 1, "several grow");
            cover(stores.iter().any(|room| room.len() > 1), "two in one room");
            // The log has its whole name.
            let is_special = |one: &Grown| String::from_utf8_lossy(&one.logged()).contains(" of ");
            cover(harvest.iter().flatten().any(is_special), "one is special");
            let noticed = theirs.iter().any(|event| {
                matches!(event,
                Event::Read(_, line) if line.as_bytes().starts_with(b"You notice "))
            });
            cover(noticed, "somebody reads of it");
            cover(grown > 0 && !noticed, "nobody is there");
            let is_unknown = |one: &Result<_, _>| matches!(one, Err((_, CannotMake::Missing(_))));
            cover(harvest.iter().any(is_unknown), "one that no file describes");
        }
    });
}
