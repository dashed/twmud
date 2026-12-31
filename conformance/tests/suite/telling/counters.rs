//! Whoever pawns something, buys a corpse back or throws something away: `game::pawnshop`, `game::morgue` and
//! `game::dump` must say, take and give what the server's own `pawnshop`, `morgue_shops` and `dump` do.

use conformance::counters::{Counter, Visit};
use conformance::scratch_for_process;
use conformance::shops::{Goods, Ware};

use super::looking::both;
use super::socials::server;
use super::*;
use crate::shapes::{takes_shape, waits};

const BUY: u16 = 56;
const SELL: u16 = 57;
const VALUE: u16 = 58;
const LIST: u16 = 59;
const DROP: u16 = 60;

const ITEM_INVISIBLE: u64 = 1 << 5;
const ITEM_NODROP: u64 = 1 << 7;

const VISITORS: [usize; 2] = [0, 1];
const SHAPE: usize = 2;

/// Around the numbers of what players make, which brings only a few coins.
const NUMBERS: [i32; 11] = [
    1, 3_049, 3_050, 3_051, 3_052, 3_056, 3_057, 6_640, 6_641, 6_648, 6_649,
];

fn goods() -> Goods {
    let item = |number: &i32| {
        format!(
            "#{number}\nlamp thing~\na lamp~\nIt lies here.~\n~\n12 0 1\n0 0 0 0\n1 1 0\n0 0 0\n"
        )
    };
    Goods {
        items: NUMBERS.iter().map(item).collect(),
        ..Goods::default()
    }
}

/// Ann and Ben, and perhaps Ben has a shape.
fn some_visitors(g: &mut Source) -> (Vec<Character>, Vec<usize>) {
    let visitor = |g: &mut Source, name: &str| Character {
        words: name.to_lowercase().as_str().into(),
        flags: some_of(g, &[PLR_COLOR], 0.5),
        affected: some_of(g, &[AFF_BLIND, AFF_INVISIBLE], 0.1),
        ..somebody(name)
    };
    let mut characters = vec![visitor(g, "Ann"), visitor(g, "Ben")];
    if g.bool_with(0.3) {
        characters.push(Character {
            words: "cat".into(),
            body: conformance::movement::flag::ACT_ISNPC,
            ..somebody("The cat")
        });
        takes_shape(&mut characters, VISITORS[1], SHAPE, None);
        return (characters, vec![VISITORS[0], SHAPE]);
    }
    (characters, VISITORS.to_vec())
}

#[derive(Clone, Debug)]
struct Pawning {
    scene: Scene,
    wares: Vec<(usize, Ware)>,
    coins: Vec<(usize, u32)>,
    visits: Vec<Visit>,
}

fn some_pawning(g: &mut Source) -> Pawning {
    let (characters, plays) = some_visitors(g);
    let mut scene = scene(characters);
    scene.connections = plays.iter().copied().map(Some).collect();
    // With a kind of its own nothing has anything in it.
    scene.land.items = vec![
        Thing {
            place: Place::Carried(*g.pick(&plays)),
            ..thing("bag", "a bag")
        },
        Thing {
            place: Place::Inside(0),
            ..thing("rag", "a rag")
        },
    ];
    let ware = |g: &mut Source| Ware {
        number: *g.pick(&NUMBERS),
        cost: *g.pick(&[
            0,
            1,
            6,
            7,
            19,
            20,
            99,
            333,
            5_000,
            1_333_333,
            4_000_000,
            100_000_000,
        ]),
        weight: g.int(0..=5),
        kind: *g.pick(&[1, 2, 10, 12]),
        level: *g.pick(&[0, 1, 2, 20, 50, 100, 125, 127]),
        flags: some_of(g, &[ITEM_INVISIBLE as i64, ITEM_NODROP as i64], 0.12) as u64,
        values: [0; 4],
    };
    let wares = (0..g.int(4..=12)).map(|_| (*g.pick(&plays), ware(g)));
    let wares = wares.collect();
    let has = |g: &mut Source| *g.pick(&[0, 5, 1_999_999, 2_000_000, 2_000_001]);
    let coins = plays.iter().map(|who| (*who, has(g))).collect();
    let visits = (0..12).map(|_| Visit {
        counter: Counter::Pawnshop,
        who: *g.pick(&plays),
        command: *g.pick(&[SELL, SELL, SELL, SELL, VALUE, VALUE, VALUE, BUY, LIST]),
        argument: (*g.pick(&[
            " lamp", " lamp", " lamp", " 2.lamp", "  thing", " bag", " crown", "", " a lamp",
        ]))
        .to_owned(),
    });
    let visits = visits.collect();
    Pawning {
        scene,
        wares,
        coins,
        visits,
    }
}

const PAWNED: [&str; 13] = [
    "a few coins for what players make",
    "a price that players make",
    "a price",
    "cursed",
    "no more than for its level",
    "not carried",
    "not taken",
    "nothing for it",
    "nothing named",
    "nothing to buy",
    "something is in it",
    "the pouch is full",
    "pawned",
];

#[test]
fn a_pawnshop_gives_what_the_servers_does() {
    let (mut server, goods) = (server(), goods());
    let dir = scratch_for_process("pawnshop");
    reaches(&PAWNED, 1000, some_pawning, |case| {
        server.lay_out(&case.scene);
        server.stocks(&goods, &dir);
        let mut ours = Ours::with_goods(&case.scene, &goods);
        for (who, ware) in &case.wares {
            server.carries(*who, ware);
            ours.carries(*who, ware);
        }
        for (who, coins) in &case.coins {
            server.has_coins(*who, *coins);
            ours.has_coins(*who, *coins);
        }
        let mut had = server.wares();
        assert_eq!(ours.wares(), had, "before anybody comes");
        for (seed, visit) in case.visits.iter().enumerate() {
            server.chances(seed as u32);
            ours.chances(seed as u32);
            let (theirs, took) = server.visits(visit);
            assert_eq!(ours.visits(visit), (theirs.clone(), took), "{visit:?}");
            let has = server.wares();
            assert_eq!(ours.wares(), has, "{visit:?}, after {theirs:?}");
            assert_eq!(ours.land.world.check(), Vec::<String>::new());
            let read = read_by(visit.who, &theirs);
            let (before, after) = (&had[visit.who], &has[visit.who]);
            let gets = after.0 - before.0;
            let mut left = after.1.iter();
            let sold = before.1.iter().find(|had| left.next() != Some(*had));
            let is_made =
                |ware: &Ware| matches!(ware.number, 3_050 | 3_052 | 3_056 | 6_641 | 6_648);
            cover(!took, "not taken");
            cover(sold.is_some(), "pawned");
            cover(sold.is_some() && gets == 0, "nothing for it");
            cover(
                sold.is_some_and(|sold| is_made(sold) && (1..=50).contains(&gets)),
                "a few coins for what players make",
            );
            let most = |sold: &Ware| gets > 0 && gets == 200_000 * sold.level / 125;
            cover(sold.is_some_and(most), "no more than for its level");
            cover(read.contains("only BUY stuff"), "nothing to buy");
            cover(read.contains("What do you want to"), "nothing named");
            cover(read.contains("not carrying that"), "not carried");
            cover(read.contains("must be CURSED"), "cursed");
            cover(read.contains("Empty your containers"), "something is in it");
            cover(read.contains("pouch is full"), "the pouch is full");
            cover(read.contains("I value this item"), "a price");
            cover(
                read.contains("at 1 to 50 coins"),
                "a price that players make",
            );
            had = has;
        }
    });
    conformance::inventory::behavior::shows_behaviors(
        "telling::counters::a_pawnshop_gives_what_the_servers_does",
        &[conformance::inventory::behavior::Observation::paired(
            "room special",
            "pawnshop",
            "telling::counters::a_pawnshop_gives_what_the_servers_does",
            "room pawnshop",
            "cmd:sell_appraise",
            "purses_and_sales_matched",
            "purses_and_sales_matched",
        )],
    );
}

fn read_by(who: usize, events: &[Event]) -> String {
    let read = events.iter().filter_map(|event| match event {
        Event::Read(reader, text) if *reader == who => {
            Some(String::from_utf8_lossy(text.as_bytes()))
        }
        _ => None,
    });
    read.collect()
}

#[derive(Clone, Debug)]
struct Family {
    scene: Scene,
    coins: Vec<(usize, u32)>,
    visits: Vec<Visit>,
}

fn some_family(g: &mut Source) -> Family {
    let (characters, plays) = some_visitors(g);
    let mut scene = scene(characters);
    scene.connections = plays.iter().copied().map(Some).collect();
    scene.land.rooms.push(Room::default());
    let corpse = |g: &mut Source| {
        let words = *g.pick(&[
            "corpse ann",
            "corpse ann",
            "corpse ben",
            "corpse annabel",
            "corpse cat",
            "rag",
        ]);
        Thing {
            place: Place::Room(usize::from(g.bool_with(0.9))),
            invisible: g.bool_with(0.1),
            values: [0, 0, 2, *g.pick(&[1, 5, 6, 5_000, 0])],
            ..thing(words, "the remains of somebody")
        }
    };
    scene.land.items = (0..g.int(0..=6)).map(|_| corpse(g)).collect();
    let has = |g: &mut Source| *g.pick(&[0, 5, 6, 5_000, 2_000_000]);
    let coins = plays.iter().map(|who| (*who, has(g))).collect();
    let visits = (0..8).map(|_| Visit {
        counter: Counter::Morgue,
        who: *g.pick(&plays),
        command: *g.pick(&[BUY, BUY, BUY, BUY, LIST, SELL]),
        argument: (*g.pick(&[
            " corpse",
            " the corpse of ann",
            " 2.corpse",
            " ANN",
            " ben",
            " rag",
            " nobody",
            "",
        ]))
        .to_owned(),
    });
    let visits = visits.collect();
    Family {
        scene,
        coins,
        visits,
    }
}

const BOUGHT: [&str; 8] = [
    "a corpse for nothing",
    "a list",
    "bought back",
    "no such corpse",
    "not of the family",
    "not taken",
    "nothing to list",
    "too dear",
];

#[test]
fn a_morgue_sells_what_the_servers_does() {
    let mut server = server();
    reaches(&BOUGHT, 1000, some_family, |case| {
        server.lay_out(&case.scene);
        let mut ours = Ours::new(&case.scene);
        for (who, coins) in &case.coins {
            server.has_coins(*who, *coins);
            ours.has_coins(*who, *coins);
        }
        let mut had = server.purses();
        for visit in &case.visits {
            let (theirs, took) = server.visits(visit);
            assert_eq!(ours.visits(visit), (theirs.clone(), took), "{visit:?}");
            let has = server.purses();
            assert_eq!(ours.purses(), has, "{visit:?}, after {theirs:?}");
            assert_eq!(
                ours.stores(),
                server.stores(),
                "{visit:?}, after {theirs:?}"
            );
            assert_eq!(
                ours.prices(),
                server.prices(),
                "{visit:?}, after {theirs:?}"
            );
            assert_eq!(ours.land.world.check(), Vec::<String>::new());
            let read = read_by(visit.who, &theirs);
            let is_bought = read.contains("Muahahaha");
            cover(!took, "not taken");
            cover(is_bought, "bought back");
            cover(is_bought && has == had, "a corpse for nothing");
            cover(read.contains("no such corpse"), "no such corpse");
            cover(read.contains("immediate family"), "not of the family");
            cover(read.contains("have enough gold"), "too dear");
            cover(read.contains(" - corpse"), "a list");
            cover(
                read.contains("currently storing") && !read.contains(" - "),
                "nothing to list",
            );
            had = has;
        }
    });
    conformance::inventory::behavior::shows_behaviors(
        "telling::counters::a_morgue_sells_what_the_servers_does",
        &[conformance::inventory::behavior::Observation::paired(
            "room special",
            "morgue_shops",
            "telling::counters::a_morgue_sells_what_the_servers_does",
            "room morgue_shops",
            "cmd:buy_list",
            "purses_stores_prices_matched",
            "purses_stores_prices_matched",
        )],
    );
}

#[derive(Clone, Debug)]
struct Litter {
    scene: Scene,
    coins: Vec<(usize, u32)>,
    visits: Vec<Visit>,
    seed: u32,
}

fn some_litter(g: &mut Source) -> Litter {
    let (mut characters, plays) = some_visitors(g);
    for who in &mut characters {
        who.level = *g.pick(&[1, 2, 2, 3, 50]);
    }
    for who in VISITORS {
        characters[who].trust = if g.bool_with(0.1) { 9 } else { 0 };
    }
    let mut scene = scene(characters);
    scene.connections = plays.iter().copied().map(Some).collect();
    let litter = |g: &mut Source| Thing {
        place: match g.bool_with(0.25) {
            true => Place::Room(0),
            false => Place::Carried(*g.pick(&plays)),
        },
        invisible: g.bool_with(0.15),
        flags: some_of(g, &[ITEM_NODROP as i64], 0.1),
        kind: *g.pick(&[1, 1, 1, 1, 1, 2, 5]),
        cost: *g.pick(&[
            -1,
            0,
            1,
            3,
            4,
            7,
            40,
            396,
            400,
            404,
            3_999,
            4_000,
            4_000,
            4_004,
            40_000,
            i32::MAX,
        ]),
        ..thing(g.pick(&["lamp", "lamp brass", "rag-doll"]), "something")
    };
    scene.land.items = (0..g.int(1..=9)).map(|_| litter(g)).collect();
    // Something that is in a bag goes with it.
    scene.land.items.push(Thing {
        place: Place::Carried(plays[0]),
        kind: 15,
        ..thing("bag", "a bag")
    });
    let bag = scene.land.items.len() - 1;
    scene.land.items.push(Thing {
        place: Place::Inside(bag),
        cost: 4_000,
        ..thing("lamp", "a lamp in a bag")
    });
    let has = |g: &mut Source| *g.pick(&[0, 5, 5_000, i32::MAX as u32 - 3]);
    let coins = plays.iter().map(|who| (*who, has(g))).collect();
    let visits = (0..6).map(|_| Visit {
        counter: Counter::Dump,
        who: *g.pick(&plays),
        command: *g.pick(&[DROP, DROP, DROP, DROP, LIST]),
        argument: (*g.pick(&[
            " all",
            " all",
            " lamp",
            " lamp",
            " 2*lamp",
            " all.lamp",
            " bag",
            " rag",
            " 5 coins",
            " 5000 coins",
            " crown",
            "",
        ]))
        .to_owned(),
    });
    Litter {
        visits: visits.collect(),
        scene,
        coins,
        seed: g.int(0..=u32::MAX),
    }
}

const THANKED: [&str; 9] = [
    "a coin for a scroll, or for nothing",
    "a lesson",
    "a purse that is full now",
    "gold for many things",
    "gold",
    "not taken",
    "nothing dropped",
    "somebody does not see it go",
    "what lay there is gone",
];

#[test]
fn a_dump_thanks_as_the_servers_does() {
    let mut server = server();
    reaches(&THANKED, 1000, some_litter, |case| {
        let mut ours = both(&mut server, &case.scene, case.seed);
        server.has_a_disk(true);
        for (who, coins) in &case.coins {
            server.has_coins(*who, *coins);
            ours.has_coins(*who, *coins);
        }
        // The server leaves a copy of the gold in a body that waits: see the bank.
        let everything = |server: &mut Server| {
            let mut purses = server.purses();
            for (who, purse) in purses.iter_mut().enumerate() {
                if waits(&case.scene.land.characters, who) {
                    purse[0] = 0;
                }
            }
            (purses, server.stores())
        };
        let mut had = everything(&mut server);
        for visit in &case.visits {
            let (theirs, took) = server.visits(visit);
            assert_eq!(ours.visits(visit), (theirs.clone(), took), "{visit:?}");
            let has = everything(&mut server);
            let ours = (ours.purses(), ours.stores());
            assert_eq!(ours, has, "{visit:?}, after {theirs:?}");
            let read = read_by(visit.who, &theirs);
            let gets = has.0[visit.who][0] - had.0[visit.who][0];
            let is_thanked = read.contains("You are awarded");
            cover(!took, "not taken");
            cover(took && !is_thanked, "nothing dropped");
            cover(
                is_thanked && gets == 1,
                "a coin for a scroll, or for nothing",
            );
            cover(is_thanked && gets > 1, "gold");
            cover(is_thanked && gets > 1000, "gold for many things");
            let is_full = has.0[visit.who][0] == i64::from(i32::MAX);
            cover(
                is_thanked && gets > 0 && is_full,
                "a purse that is full now",
            );
            cover(is_thanked && read.contains(" experience."), "a lesson");
            let vanish = read.matches("vanish in a puff").count();
            let dropped = read.matches("You drop ").count();
            cover(vanish < dropped, "somebody does not see it go");
            cover(!took && vanish > 0, "what lay there is gone");
            had = has;
        }
    });
    conformance::inventory::behavior::shows_behaviors(
        "telling::counters::a_dump_thanks_as_the_servers_does",
        &[conformance::inventory::behavior::Observation::paired(
            "room special",
            "dump",
            "telling::counters::a_dump_thanks_as_the_servers_does",
            "room dump",
            "cmd:drop",
            "purses_and_rewards_matched",
            "purses_and_rewards_matched",
        )],
    );
}

/// The two rates meet at levels 25 and 26. The first cap needs seven points and costs 101 new.
/// In each room the buyer and Ben hear the same words as before, including when nobody can speak.
pub(crate) fn mending() {
    const GIVE: u16 = 72;
    const SILENCE: i64 = 1 << 10;
    let mut server = server();
    let armor = |word: &str, now, limit, value| Thing {
        kind: game::world::code::ItemKind::Armor as i64,
        values: [now, limit, 17, -3],
        cost: value,
        place: Place::Carried(0),
        ..thing(word, word)
    };
    for (level, exact) in [(25, 84), (26, 168)] {
        for (silence, coins, position) in [
            (0, exact, STANDING),
            (SILENCE, exact, STANDING),
            (0, exact - 1, STANDING),
            (SILENCE, exact - 1, STANDING),
            (0, 1000, STANDING),
            (0, exact, SLEEPING),
        ] {
            let mender = Character {
                words: "repair guy".into(),
                level,
                position,
                body: ACT_ISNPC,
                ..somebody("a mender")
            };
            let mut here = scene(vec![somebody("Ann"), somebody("Ben"), mender]);
            here.connections = vec![Some(0), Some(1)];
            here.land.rooms[0].flags = silence;
            here.land.items = vec![
                armor("leather", 1, 8, 101),
                armor("white cap", 1, 3, 10),
                armor("blue cap", 1, 1, 5),
                armor("green cap", 1, 0, 8),
                armor("red cap", 0, 1, -1),
                armor("grey cap", 0, 4, 3),
                Thing {
                    invisible: true,
                    ..armor("gold cap", 1, 3, 18)
                },
                Thing {
                    place: Place::Carried(0),
                    ..thing("apple", "an apple")
                },
            ];
            let mut ours = both(&mut server, &here, 4);
            for (who, gold) in [coins, 7, 61].into_iter().enumerate() {
                server.has_coins(who, gold);
                ours.has_coins(who, gold);
            }
            assert_eq!(ours.state_of_forge(), server.state_of_forge());
            for (command, argument, meant) in [
                (DROP, "leather guy", false),
                (GIVE, "", false),
                (GIVE, "leather", false),
                (GIVE, "5 coins guy", false),
                (GIVE, "leather me", false),
                (GIVE, "the leather to GUY", true),
                (GIVE, "3*2.cap repair", true),
                (GIVE, "all.cap guy", true),
                (GIVE, "all.shield guy", true),
                (GIVE, "all guy", true),
                (GIVE, "apple guy", true),
            ] {
                let visit = Visit {
                    counter: Counter::Mender(2),
                    who: 0,
                    command,
                    argument: argument.into(),
                };
                let theirs = server.visits(&visit);
                assert_eq!(theirs.1, meant && position == STANDING, "{visit:?}");
                if theirs.1 && argument == "the leather to GUY" {
                    let paid = coins >= exact;
                    let message = match (paid, silence == 0) {
                        (true, true) => "All fixed.",
                        (true, false) => "smiles broadly.",
                        (false, true) => "enough money.",
                        (false, false) => "shakes",
                    };
                    assert!(read_by(0, &theirs.0).contains(message));
                    assert_eq!(
                        read_by(1, &theirs.0).contains("All fixed."),
                        paid && silence == 0
                    );
                }
                assert_eq!(ours.visits(&visit), theirs, "{visit:?}");
                assert_eq!(ours.state_of_forge(), server.state_of_forge(), "{visit:?}");
            }
        }
    }
}
