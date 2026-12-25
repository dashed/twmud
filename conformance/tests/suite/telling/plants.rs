//! Plants grow in the wild: `game::plants` must do as the server's own `GrowPlants`.

use conformance::scratch_for_process;
use conformance::shops::Goods;

use super::*;

/// All that can grow, and the last of the numbers that the small world has besides those of the land.
const KINDS: [std::ops::RangeInclusive<i64>; 2] = [8716..=8743, 8751..=8754];
const BEFORE: i64 = 33_300;

const DEATH: i64 = 1;
const IMMORT_RM: i64 = 1 << 12;
const GOD_RM: i64 = 1 << 13;
const BRUJAH_RM: i64 = 1 << 18;
const CLOSED: [i64; 4] = [DEATH, IMMORT_RM, GOD_RM, BRUJAH_RM];
/// Indoors, and no sound: a plant does not mind.
const OTHERS: [i64; 2] = [1 << 3, 1 << 5];

const WEAPON: i64 = 5;
const OTHER: i64 = 12;

#[derive(Clone, Debug)]
struct Hour {
    scene: Scene,
    goods: Goods,
    /// How many kinds the files do not have.
    unknown: usize,
    seed: u32,
}

fn some_hour(g: &mut Source) -> Hour {
    let count = g.int(1..=5);
    let rooms = (0..count).map(|_| Room {
        flags: some_of(g, &CLOSED, 0.15) | some_of(g, &OTHERS, 0.3),
        sector: *g.pick(&[0, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 10, 11]),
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
    let mut scene = scene(characters);
    scene.land.rooms_before = BEFORE;
    scene.land.rooms = rooms;
    scene.land.items.clear();
    scene.writing = if g.bool_with(0.2) { vec![0] } else { vec![] };

    let mut unknown = 0;
    let mut items = Goods::default().items;
    for kind in KINDS.into_iter().flatten() {
        if g.bool_with(0.1) {
            unknown += 1;
            continue;
        }
        // A weapon can be a special one, which takes more draws.
        let what = *g.pick(&[OTHER, OTHER, WEAPON]);
        items += &format!(
            "#{kind}\nplant~\nplant {kind}~\nA plant.~\n~\n{what} 0 1\n{kind} 1 1 0\n1 1 0\n0 0 0\n"
        );
    }
    Hour {
        scene,
        goods: Goods {
            items,
            shops: String::new(),
        },
        unknown,
        seed: g.int(1..=1_000_000),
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
    reaches(&outcomes, 1_000, some_hour, |case| {
        let case = &case;
        server.lay_out(&case.scene);
        server.stocks(&case.goods, &dir);
        let mut ours = Ours::with_goods(&case.scene, &case.goods);
        server.chances(case.seed);
        ours.chances(case.seed);
        let theirs = server.grow();
        // What the C++ server tells its log is compared in the stories.
        let is_log = |event: &Event| matches!(event, Event::Log(_));
        let (logged, our): (Vec<_>, Vec<_>) = ours.grow().into_iter().partition(is_log);
        assert_eq!(our, theirs);
        let [stores, ..] = server.stores();
        assert_eq!(ours.stores()[0], stores);
        assert_eq!(ours.land.world.check(), Vec::<String>::new());

        let grown: usize = stores.iter().map(Vec::len).sum();
        cover(grown == 0, "nothing grows");
        cover(grown == 1, "one grows");
        cover(grown > 1, "several grow");
        cover(stores.iter().any(|room| room.len() > 1), "two in one room");
        let is_special = |event: &Event| match event {
            Event::Log(text) => String::from_utf8_lossy(text.as_bytes()).contains(" of "),
            _ => false,
        };
        cover(logged.iter().any(is_special), "one is special");
        cover(!theirs.is_empty(), "somebody reads of it");
        cover(grown > 0 && theirs.is_empty(), "nobody is there");
        cover(
            case.unknown > 0 && logged.len() > grown,
            "one that no file describes",
        );
    });
}
