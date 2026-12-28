//! Whoever bows at the altar of a clan, has the shop there give a thing other words, has the forger make one
//! weapon of two, or buys a copy of what the clan has: `game::clans` must say, take and change what the
//! server's own spec_rooms.c does.

use conformance::bank::Visit;
use conformance::keeps::{Keep, State};
use conformance::land::Own;
use conformance::scratch_for_process;
use conformance::shops::{Goods, Ware};
use conformance::world::NOW;
use game::effects::numbers::Numbers;

use super::looking::in_one;
use super::socials::server;
use super::*;
use crate::shapes::{takes_shape, waits};

const LIST: u16 = 59;
const BOW: u16 = 98;
const RESTRING: u16 = 525;

const CLASS_PALADIN: i64 = 1 << 4;
const NODROP: i64 = 1 << 7;

const WORDS: i32 = 5_000_000;

/// Whoever comes here: the last one is a monster, or Ben in its shape.
const COMING: [usize; 3] = [0, 1, SHAPE];
const BEN: usize = 1;
const SHAPE: usize = 2;

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    visits: Vec<(Keep, Visit)>,
}

fn some_text(g: &mut Source) -> String {
    let long = |count: usize| "a text of many words and ".repeat(11)[..count].to_owned();
    match g.int(0..12) {
        0 => String::new(),
        1 => " ".to_owned(),
        2 => format!("  {}", long(30)),
        3 => long(31),
        4 => long(60),
        5 => long(61),
        6 => long(256),
        7 => long(260),
        8 | 9 => (*g.pick(&[
            "a Quest token",
            "trivia-token",
            "tokens of a quest",
            "token",
        ]))
        .into(),
        10 => "$CRa red $n%s sword".to_owned(),
        _ => "The Sword  of Ann".to_owned(),
    }
}

fn some_visit(g: &mut Source) -> (Keep, Visit) {
    let who = *g.pick(&COMING);
    let (keep, command, argument) = match g.int(0..20) {
        0 => (Keep::Altar, LIST, ""),
        1 => (Keep::Altar, RESTRING, " sword"),
        2..9 => {
            let words = [
                " good",
                " good",
                " good",
                " evil",
                " evil",
                " evil",
                " the Good",
                " evi",
                "",
            ];
            (Keep::Altar, BOW, *g.pick(&words))
        }
        9 => (Keep::Names, LIST, ""),
        10 => (Keep::Names, BOW, " good"),
        _ => {
            let thing = *g.pick(&[
                "sword", "sword", "sword", "Long", "ring", "2.sword", "apple", "",
            ]);
            let field = *g.pick(&["name", "n", "short", "sh", "long", "L", "looks", ""]);
            let argument = format!(" {thing} {field} {}", some_text(g));
            let visit = Visit {
                who,
                command: RESTRING,
                argument,
            };
            return (Keep::Names, visit);
        }
    };
    let argument = argument.to_owned();
    let visit = Visit {
        who,
        command,
        argument,
    };
    (keep, visit)
}

fn some_case(g: &mut Source) -> Case {
    let mut some_person = |name: &str| Character {
        words: name.to_lowercase().as_str().into(),
        name: name.into(),
        flags: some_of(g, &[PLR_COLOR], 0.5),
        affected: some_of(g, &[AFF_INVISIBLE], 0.1) | some_of(g, &[AFF_BLIND], 0.05),
        classes: some_of(g, &[CLASS_PALADIN], 0.3) | CLASS_PSI,
        alignment: *g.pick(&[1000, 999, 650, 0, -650, -700, -1000]),
        sex: g.int(0..=2),
        trust: *g.pick(&[0, 0, 0, 9]),
        own: Some(Own {
            gold: [
                *g.pick(&[
                    0,
                    499_999,
                    500_000,
                    1_999_999,
                    2_000_000,
                    WORDS - 1,
                    WORDS,
                    i32::MAX,
                ]),
                *g.pick(&[0, 70]),
            ],
            experience: *g.pick(&[0, 7, 6_000_000_000]),
            since: NOW.0,
            ..Own::default()
        }),
        ..somebody(name)
    };
    let mut characters = vec![
        some_person("Ann"),
        some_person("Ben"),
        some_person("Wolf"),
        some_person("Cid"),
    ];
    characters[SHAPE].body = ACT_ISNPC;
    characters[SHAPE].own = None;
    (characters[SHAPE].trust, characters[SHAPE].classes) = (0, 0);
    if g.bool_with(0.1) {
        characters[3].position = SLEEPING;
    }
    let is_shape = g.bool();
    if is_shape {
        takes_shape(&mut characters, BEN, SHAPE, None);
    }
    let mut scene = scene(characters);
    let slots = [0, 1, 16];
    let items = COMING.into_iter().filter(|who| !is_shape || *who != BEN);
    scene.land.items = items
        .flat_map(|who| {
            let slot = *g.pick(&slots);
            let sword = Thing {
                place: Place::Worn(who, slot),
                invisible: g.bool_with(0.1),
                flags: some_of(g, &[NODROP], 0.1),
                ..thing("sword long", "a long sword")
            };
            let apple = Thing {
                place: Place::Carried(who),
                ..thing("apple sword", "an apple")
            };
            [sword, apple]
        })
        .collect();
    scene.land.ask_monsters();
    let play = (0..4).filter(|who| !is_shape || *who != BEN);
    scene.connections = play.map(Some).collect();
    let visits = (0..12).map(|_| some_visit(g));
    let mut visits: Vec<_> = visits.collect();
    if is_shape {
        visits.retain(|(_, visit)| visit.who != BEN);
    }
    Case { visits, scene }
}

/// Of whoever has a shape, the server knows in the own body what they were before.
fn compared(case: &Case, (mut people, things): State) -> State {
    for (who, person) in people.iter_mut().enumerate() {
        if waits(&case.scene.land.characters, who) {
            *person = [0; 4];
        }
    }
    (people, things)
}

const SEEN: [(&str, &str); 15] = [
    ("what the altar does", "intentions of either evil or good"),
    ("how to bow", "Your options are as follows"),
    ("a paladin", "Paladins however only need"),
    ("as good as can be", "any more good than you are"),
    ("as evil as can be", "any more evil than you are"),
    ("no gold for the altar", "afford to pray"),
    ("better", "have been cleansed"),
    ("worse", "as you grow more sinister"),
    ("what the shop does", "any item that you have equipped"),
    ("no such words", "type restring <item name>"),
    ("nothing like that", "You have no item named"),
    ("no gold for the shop", "afford to restring"),
    ("a token", "The Gods strike down"),
    ("too long", "String too long"),
    ("other words", "successfully restrung"),
];

/// Everybody reads the same, and gold, experience, alignment and the words of all things are the same
/// afterwards.
#[test]
fn the_keeps_take_and_change_what_the_servers_do() {
    let mut server = server();
    let outcomes = SEEN.map(|(outcome, _)| outcome);
    let outcomes = [
        &outcomes[..],
        &["nothing for the keep", "somebody in another shape"],
    ]
    .concat();
    reaches(&outcomes, 2_000, some_case, |case| {
        let case = &case;
        server.lay_out(&case.scene);
        let mut ours = Ours::new(&case.scene);
        for (keep, visit) in &case.visits {
            let (theirs, took) = server.visits_keep(*keep, visit);
            let (our, we_took) = ours.visits_keep(*keep, visit);
            let [events, our] = [theirs, our].map(in_one);
            assert_eq!((&our, we_took), (&events, took), "{keep:?} {visit:?}");
            let [theirs, our] = [server.state_of_keep(), ours.state_of_keep()];
            let [theirs, our] = [theirs, our].map(|state| compared(case, state));
            assert_eq!(our, theirs, "{keep:?} {visit:?}");
            assert_eq!(ours.land.world.check(), Vec::<String>::new());
            let is_shape = case.scene.land.characters[visit.who].shape_of.is_some();
            for event in events {
                let Event::Read(_, text) = event else {
                    continue;
                };
                let text = String::from_utf8_lossy(text.as_bytes()).into_owned();
                for (outcome, words) in SEEN {
                    cover(text.contains(words), outcome);
                }
            }
            cover(!took, "nothing for the keep");
            cover(took && is_shape, "somebody in another shape");
        }
    });
}

// ---- The forger ----

const FORGE: u16 = 570;

const WEAPON: i8 = 5;
/// The name of each thing for the forger, whose kind has the number of its place and 4 more, and the last of
/// its values: 12 is a bow, from 10 on it slashes, from 5 on it pierces.
const THINGS: [(&str, i32); 9] = [
    ("sword", 10),
    ("axe", 11),
    ("saber", 10),
    ("dagger", 5),
    ("spear", 9),
    ("mace", 4),
    ("club", 0),
    ("bow", 12),
    ("ring", 0),
];
const RING: usize = 8;
/// What becomes a dagger, a sword or a mace, and the two things that the forger melts into it.
const PIECES: [i32; 3] = [31, 32, 33];
const JEWELS: [i32; 2] = [2221, 18241];

const ITEM_PURE_CLASS: u64 = 1 << 28;
const ITEM_RARE: u64 = 1 << 25;
const ITEM_HARDEN: u64 = 1 << 31;
const WEAPON_SPELL: i64 = 30;

#[derive(Clone, Debug)]
struct Forging {
    scene: Scene,
    goods: Goods,
    /// Who carries it.
    wares: Vec<(usize, Ware)>,
    coins: Vec<u32>,
    lies: Vec<i32>,
    visits: Vec<Visit>,
}

fn some_goods(g: &mut Source) -> Goods {
    let mut items = String::new();
    let mut add = |number: i32, name: &str, kind: i8, rent: i32, effects: &[(i64, i64)]| {
        items += &format!(
            "#{number}\n{name} thing~\na {name}~\nIt lies here.~\n~\n{kind} 0 1\n0 1 1 0\n\
             5 1 {rent}\n1 0 0\n"
        );
        for (on, by) in effects {
            items += &format!("A\n{on} {by}\n");
        }
    };
    add(1, "stone", 12, 0, &[]);
    for (n, (name, _)) in THINGS.iter().enumerate() {
        let count = *g.pick(&[0, 1, 3, 4, 5, 5]);
        let effects = (0..count).map(|_| match g.bool() {
            // Two spells for everybody here, one for one alone, and what has the number of the first.
            true => (WEAPON_SPELL, *g.pick(&[10, 10, 23, 33])),
            false => (*g.pick(&[1, 18, 19]), *g.pick(&[1, 5, 10, -3])),
        });
        let effects: Vec<_> = effects.collect();
        let kind = if n == RING { 9 } else { WEAPON };
        let rent = if g.bool_with(0.06) { -1 } else { 100 };
        add(n as i32 + 4, name, kind, rent, &effects);
    }
    if g.bool_with(0.95) {
        for piece in PIECES {
            add(piece, "workpiece", WEAPON, 10, &[]);
        }
    }
    for jewel in JEWELS {
        add(jewel, "jewel", 8, 10, &[]);
    }
    Goods {
        items,
        shops: String::new(),
    }
}

fn some_forging(g: &mut Source) -> Forging {
    let mut some_person = |name: &str| Character {
        words: name.to_lowercase().as_str().into(),
        name: name.into(),
        flags: some_of(g, &[PLR_COLOR], 0.5),
        affected: some_of(g, &[AFF_BLIND], 0.03),
        sex: g.int(0..=2),
        trust: *g.pick(&[0, 0, 0, 9]),
        level: *g.pick(&[1, 30, 125]),
        own: Some(Own {
            numbers: Numbers {
                charisma: *g.pick(&[3, 11, 18]),
                ..Numbers::default()
            },
            since: NOW.0,
            ..Own::default()
        }),
        ..somebody(name)
    };
    let names = ["Ann", "Ben", "Wolf", "Cid"];
    let mut characters: Vec<_> = names.into_iter().map(&mut some_person).collect();
    characters[SHAPE].body = ACT_ISNPC | some_of(g, &[ACT_IMMORTAL], 0.2);
    characters[SHAPE].own = None;
    characters[SHAPE].trust = 0;
    let is_shape = g.bool();
    if is_shape {
        takes_shape(&mut characters, BEN, SHAPE, None);
    }
    let coming: Vec<usize> = COMING
        .into_iter()
        .filter(|who| !is_shape || *who != BEN)
        .collect();
    let mut scene = scene(characters);
    scene.land.items.clear();
    scene.land.ask_monsters();
    let play = (0..4).filter(|who| !is_shape || *who != BEN);
    scene.connections = play.map(Some).collect();
    let mut wares = Vec::new();
    let mut visits = Vec::new();
    for who in &coming {
        // Most often some that fit together.
        let first = *g.pick(&[0, 0, 0, 3, 5]);
        let mut has: Vec<usize> = (0..g.int(2..=4)).map(|n| (first + n) % 8).collect();
        if g.bool_with(0.2) {
            has.push(g.int(0..THINGS.len()));
        }
        let is_harmless = g.bool_with(0.1);
        for thing in &has {
            let flags = some_of(g, &[1, 1 << 9, 1 << 5], 0.1).cast_unsigned();
            let more = [
                (ITEM_PURE_CLASS, 0.03),
                (ITEM_RARE, 0.03),
                (ITEM_HARDEN, 0.1),
            ];
            let more = more.map(|(flag, likely)| if g.bool_with(likely) { flag } else { 0 });
            let ware = Ware {
                number: *thing as i32 + 4,
                cost: *g.pick(&[0, 20_000, 20_000, 1_000_000, -1, i32::MAX]),
                weight: 5,
                kind: if *thing == RING { 9 } else { WEAPON },
                level: *g.pick(&[1, 40, 89, 90, 125]),
                flags: more.into_iter().fold(flags, |all, flag| all | flag),
                values: [
                    0,
                    if is_harmless {
                        0
                    } else {
                        *g.pick(&[1, 3, 6, 15])
                    },
                    *g.pick(&[1, 4, 8, 14]),
                    THINGS[*thing].1,
                ],
            };
            wares.push((*who, ware));
        }
        for _ in 0..4 {
            let word = |g: &mut Source| {
                let name = THINGS[*g.pick(&has)].0;
                match g.int(0..20) {
                    0 => "unicorn",
                    1 => "",
                    2 => "thing",
                    3 => "2.thing",
                    _ => name,
                }
            };
            let command = *g.pick(&[LIST, FORGE, FORGE, FORGE, FORGE, FORGE, FORGE, FORGE, BOW]);
            let argument = format!(" {} {}", word(g), word(g));
            visits.push(Visit {
                who: *who,
                command,
                argument,
            });
        }
    }
    let coins = (0..4).map(|_| *g.pick(&[0, 100_000, 139_999, 140_000, 9_000_000]));
    let coins: Vec<_> = coins.collect();
    let lies = (0..g.int(0..=3)).map(|_| *g.pick(&[1, 2221, 18241]));
    Forging {
        lies: lies.collect(),
        goods: some_goods(g),
        wares,
        coins,
        visits,
        scene,
    }
}

const FORGED: [(&str, &str); 12] = [
    ("another edge", "of the same damage type"),
    ("a new weapon", "successfully crafted"),
    ("how to forge", "In order to forge"),
    ("no gold", "can not afford to forge"),
    ("no weapons", "are not both weapons"),
    ("no workpiece", "The Forger screwed up"),
    ("not for sale", "You can't forge godly items"),
    ("nothing like that", "You have no item named"),
    ("of one class", "would anger the gods"),
    ("the same one", "are the same weapon"),
    ("too rare", "is too rare to be tampered with"),
    ("what the forger does", "The forger can attempt"),
];

/// Everybody reads the same, and has the same gold and the same things, each with the same numbers and
/// effects. The dice fall alike in both.
#[test]
fn the_forger_makes_the_same_weapons() {
    let mut server = server();
    let dir = scratch_for_process("forger");
    let texts = FORGED.map(|(outcome, _)| outcome);
    let others = [
        "a jewel goes in",
        "five effects",
        "for a god",
        "neither did any damage",
        "nothing for the forger",
        "somebody in another shape",
    ];
    reaches(
        &[&texts[..], &others].concat(),
        2_000,
        some_forging,
        |case| {
            let case = &case;
            server.lay_out(&case.scene);
            server.stocks(&case.goods, &dir);
            let mut ours = Ours::with_goods(&case.scene, &case.goods);
            let mut seed = 0;
            let mut next = |server: &mut Server, ours: &mut Ours| {
                seed += 1;
                server.chances(seed);
                ours.chances(seed);
            };
            next(&mut server, &mut ours);
            for (who, ware) in &case.wares {
                server.carries(*who, ware);
                ours.carries(*who, ware);
            }
            for kind in &case.lies {
                server.lies(*kind);
                ours.lies(*kind);
            }
            for (who, coins) in case.coins.iter().enumerate() {
                if !waits(&case.scene.land.characters, who) {
                    server.has_coins(who, *coins);
                    ours.has_coins(who, *coins);
                }
            }
            for visit in &case.visits {
                next(&mut server, &mut ours);
                let (theirs, took) = server.visits_keep(Keep::Forger, visit);
                let (our, we_took) = ours.visits_keep(Keep::Forger, visit);
                let [events, our] = [theirs, our].map(in_one);
                assert_eq!((&our, we_took), (&events, took), "{visit:?}");
                let [mut theirs, mut has] = [server.state_of_forge(), ours.state_of_forge()];
                for state in [&mut theirs, &mut has] {
                    for (who, person) in state.0.iter_mut().enumerate() {
                        if waits(&case.scene.land.characters, who) {
                            person.0 = 0;
                        }
                    }
                }
                assert_eq!(has, theirs, "{visit:?}");
                assert_eq!(ours.land.world.check(), Vec::<String>::new());
                let is_there = |text: &str| {
                    events.iter().any(|event| match event {
                        Event::Read(who, read) if *who == visit.who => {
                            String::from_utf8_lossy(read.as_bytes()).contains(text)
                        }
                        _ => false,
                    })
                };
                for (outcome, text) in FORGED {
                    cover(is_there(text), outcome);
                }
                cover(!took, "nothing for the forger");
                if is_there("successfully crafted") {
                    let who = &case.scene.land.characters[visit.who];
                    let made = &has.0[visit.who].1[0];
                    let effects = made.effects.iter().filter(|(on, _)| *on != 0).count();
                    cover(effects == 5, "five effects");
                    cover(who.trust > 0, "for a god");
                    let mut had = case.wares.iter().filter(|(who, _)| *who == visit.who);
                    let harmless = had.all(|(_, ware)| ware.values[1] == 0);
                    cover(harmless, "neither did any damage");
                    cover(who.shape_of.is_some(), "somebody in another shape");
                    let jewels = |all: &[i32]| all.iter().filter(|kind| **kind != 1).count();
                    cover(jewels(&has.1) < jewels(&case.lies), "a jewel goes in");
                }
            }
        },
    );
}

// ---- The shop with copies ----

const BUY: u16 = 56;
const DONATE: u16 = 419;
/// Each guild, and the room where it keeps what it has. That of most is the void.
const KEEPS: [(i32, i64); 4] = [(0, 0), (2, 10_423), (4, 10_321), (12, 10_623)];
/// The keep comes first, and then the shop, where everybody is.
const KEEP: usize = 0;
const SHOP: usize = 1;
/// No clan takes something with one of these numbers.
const NOT_WANTED: [i32; 2] = [22_006, 22_051];

#[derive(Clone, Debug)]
struct Copying {
    scene: Scene,
    visits: Vec<Visit>,
}

fn some_treasure(g: &mut Source, place: Place) -> Thing {
    let word = *g.pick(&["sword", "sword long", "ring", "ring sword", "cap"]);
    let effects = (0..g.int(0..=5)).map(|_| (*g.pick(&[1, 18, 19]), *g.pick(&[1, 5, -3])));
    Thing {
        place,
        effects: effects.collect(),
        kind: *g.pick(&[5, 8, 9, 13]),
        level: *g.pick(&[0, 10, 60]),
        values: std::array::from_fn(|_| *g.pick(&[1, 4, 11, 30])),
        cost: *g.pick(&[-1, 0, 1, 2, 100, 100, 5_000, 5_001, 90_000]),
        rent: *g.pick(&[-1, 0, 1, 50, 50, 50]),
        weight: g.int(0..=9),
        invisible: g.bool_with(0.1),
        flags: some_of(g, &[NODROP], 0.1),
        board: g.bool_with(0.08).then(|| *g.pick(&NOT_WANTED)),
        ..thing(word, &format!("a {word}"))
    }
}

fn some_copying(g: &mut Source) -> Copying {
    let (guild, keep) = *g.pick(&KEEPS);
    let mut some_person = |name: &str| Character {
        room: Some(SHOP),
        words: name.to_lowercase().as_str().into(),
        name: name.into(),
        flags: some_of(g, &[PLR_COLOR], 0.5),
        affected: some_of(g, &[AFF_BLIND], 0.05),
        trust: *g.pick(&[0, 0, 0, 9]),
        level: *g.pick(&[1, 1, 40]),
        guild: match g.int(0..5) {
            0 => *g.pick(&[0, 1, 2, 3, 12, 13, 25, 26, -1]),
            _ => guild,
        },
        own: Some(Own {
            gold: [*g.pick(&[0, 1, 99, 5_000, 2_000_000]), 0],
            since: NOW.0,
            ..Own::default()
        }),
        ..somebody(name)
    };
    let names = ["Ann", "Ben", "Wolf", "Cid"];
    let mut characters: Vec<_> = names.into_iter().map(&mut some_person).collect();
    let monster = &mut characters[SHAPE];
    (monster.body, monster.own) = (ACT_ISNPC, None);
    (monster.trust, monster.guild) = (0, 0);
    let is_shape = g.bool();
    if is_shape {
        takes_shape(&mut characters, BEN, SHAPE, None);
    }
    let coming = COMING.into_iter().filter(|who| !is_shape || *who != BEN);
    let coming: Vec<usize> = coming.collect();
    let mut scene = scene(characters);
    scene.land.rooms_before = keep - 1;
    scene.land.rooms = vec![Room::default(), Room::default()];
    scene.land.items.clear();
    scene.land.ask_monsters();
    let mut items = Vec::new();
    for _ in 0..g.int(0..=6) {
        items.push(some_treasure(g, Place::Room(KEEP)));
    }
    for who in &coming {
        for _ in 0..g.int(0..=6) {
            items.push(some_treasure(g, Place::Carried(*who)));
        }
    }
    scene.land.items = items;
    let play = (0..4).filter(|who| !is_shape || *who != BEN);
    scene.connections = play.map(Some).collect();
    let names = [
        " sword", " sword", " ring", " cap", " 2.sword", " 2.ring", " long", " unicorn", " the", "",
    ];
    let visits = (0..12).map(|_| Visit {
        who: *g.pick(&coming),
        command: *g.pick(&[
            LIST, BUY, BUY, BUY, BUY, DONATE, DONATE, DONATE, DONATE, BOW,
        ]),
        argument: (*g.pick(&names)).to_owned(),
    });
    let visits = visits.collect();
    Copying { scene, visits }
}

const COPIED: [(&str, &str); 14] = [
    ("a copy", "You buy "),
    ("cursed", "It's cursed!"),
    ("donated", "You generously donate "),
    ("full hands", "You can't carry any more items!"),
    ("no such guild", "Your clan number is invalid."),
    ("no such keep", "has come up invalid"),
    ("no such thing", "There is nothing by that name"),
    ("not enough gold", "You can't afford that item!"),
    ("not told what to buy", "You wanted to buy something?"),
    ("not told what to donate", "What do you wish to donate?"),
    ("not wanted", "You honestly think"),
    (
        "nothing like that to donate",
        "You can't donate what you don't have.",
    ),
    ("what is there", "Your clan keep is holding"),
    ("worth nothing", "Try donating something"),
];

/// Everybody reads the same, whoever donates something is saved, and all things and all gold are where they
/// are in the server. A copy has the numbers and effects of what lies there, and the dice fall alike in both.
#[test]
fn a_clan_sells_the_same_copies() {
    let mut server = server();
    let outcomes = COPIED.map(|(outcome, _)| outcome);
    let others = [
        "a copy that costs nothing",
        "nothing for the shop",
        "one that luck would change",
        "somebody in another shape",
    ];
    let outcomes = [&outcomes[..], &others].concat();
    reaches(&outcomes, 2_000, some_copying, |case| {
        let case = &case;
        server.lay_out(&case.scene);
        server.has_a_disk(true);
        let mut ours = Ours::new(&case.scene);
        let mut had = ours.state_of_forge();
        for (seed, visit) in (1..).zip(&case.visits) {
            server.chances(seed);
            ours.chances(seed);
            let (theirs, took) = server.visits_keep(Keep::Copies, visit);
            let (our, we_took) = ours.visits_keep(Keep::Copies, visit);
            let [events, our] = [theirs, our].map(in_one);
            assert_eq!((&our, we_took), (&events, took), "{visit:?}");
            assert_eq!(ours.stores(), server.stores(), "{visit:?}");
            let [mut theirs, mut has] = [server.state_of_forge(), ours.state_of_forge()];
            for state in [&mut theirs, &mut has] {
                for (who, person) in state.0.iter_mut().enumerate() {
                    if waits(&case.scene.land.characters, who) {
                        person.0 = 0;
                    }
                }
            }
            assert_eq!(has, theirs, "{visit:?}");
            assert_eq!(ours.land.world.check(), Vec::<String>::new());
            let is_there = |text: &str| {
                events.iter().any(|event| match event {
                    Event::Read(who, read) if *who == visit.who => {
                        String::from_utf8_lossy(read.as_bytes()).contains(text)
                    }
                    _ => false,
                })
            };
            for (outcome, text) in COPIED {
                cover(is_there(text), outcome);
            }
            if is_there("You buy ") {
                let [(before, prior), (after, all)] = [&had, &has].map(|state| &state.0[visit.who]);
                assert_eq!(all.len(), prior.len() + 1);
                assert_eq!(before - after, i64::from(all[0].cost.max(0)));
                assert_eq!(all[0].rent, -1);
                cover(before == after, "a copy that costs nothing");
                cover(all[0].cost > 5_000, "one that luck would change");
            }
            cover(!took, "nothing for the shop");
            let is_shape = case.scene.land.characters[visit.who].shape_of.is_some();
            cover(took && is_shape, "somebody in another shape");
            had = has;
        }
    });
}
