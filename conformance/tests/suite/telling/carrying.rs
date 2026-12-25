//! The commands that move things: `game::carrying` must say and save what the server's own `do_get`,
//! `do_drop`, `do_put`, `do_junk`, `do_donate`, `do_give` and `get_out_of` do, and leave the same things and
//! the same gold in the same order everywhere.
//!
//! This is the one comparison for all of these commands. That each thing is in one place, never two and
//! never none, is proved (A3), and is no claim of this file.

use conformance::land::Own;
use conformance::movement::flag::ACT_LIQUID;
use conformance::places::GROUP;
use conformance::world::NOW;
use game::carrying::Loot;

use super::looking::does;
use super::socials::server;
use super::*;
use crate::shapes::takes_shape;

const PLR_AUTOSPLIT: i64 = 1 << 22;
const ITEM_NODROP: i64 = 1 << 7;
const CONTAINER: i64 = 15;
const MONEY: i64 = 20;
const CLOSED: i32 = 1 << 2;
/// `TRUST_DEMIGOD`: they take also what stays where it is, and keep the coins that they give.
const DEMIGOD: i64 = 4;

pub(super) const FULL: i32 = i32::MAX;
const HANDS: i32 = 2_000_000;

/// Both play their own bodies, or the second one has a shape and their body waits.
const PLAYERS: [usize; 2] = [0, 1];
pub(super) const SHAPE: usize = 2;
const BAGS: usize = 3;

/// A killer takes this out of the corpse in the scene: `get_out_of`.
const LOOTS: &str = "what a killer takes";

/// A command, and what is typed behind it.
type Line = (&'static str, &'static str);

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    /// The corpse, if there is one.
    dead: usize,
    lines: Vec<(usize, &'static str, &'static str)>,
}

const GETS: [&str; 35] = [
    " all",
    " all",
    " ALL",
    " all.all",
    " sword",
    " sword",
    " the lamp",
    " a lamp",
    " all.sword",
    " all.lamp",
    " All.lamp",
    " 2*sword",
    " 9*lamp",
    " 12*lamp",
    " 0*lamp",
    " 2.sword",
    " all.2.sword",
    " coins",
    " coins",
    " all.coins",
    " all bag",
    " all from the bag",
    " all 2.bag",
    " sword bag",
    " all.lamp from bag",
    " 3*lamp in the bag",
    " coins bag",
    " all all",
    " sword all",
    "",
    " the",
    " crown",
    " all crown",
    " all.crown bag",
    " lamp sword",
];

const DROPS: [&str; 27] = [
    " all",
    " all",
    " sword",
    " lamp",
    " bag",
    " all.sword",
    " all.lamp",
    " all.crown",
    " 3*sword",
    " 9*lamp",
    " 2.lamp",
    " the lamp",
    " crown",
    " 10 coins",
    " 5 COIN",
    " 0 coins",
    " 2000000 coins",
    " 2147483647 coins",
    " 4294967295 coins",
    " 99999999999999999999 coins",
    " 1.5 coins",
    " 1.5. coins",
    " 5",
    " 5 swords",
    "",
    "  ",
    " the",
];

const PUTS: [&str; 24] = [
    " sword bag",
    " lamp in the bag",
    " lamp in 2.bag",
    " all.lamp bag",
    " all.lamp 2.bag",
    " all.sword bag",
    " 2*lamp bag",
    " 9*sword bag",
    " 9*lamp 3.bag",
    " 2.lamp bag",
    " all.coins bag",
    " bag bag",
    " 2.bag bag",
    " all.bag 2.bag",
    " sword lamp",
    " sword crown",
    " all.crown bag",
    " crown bag",
    " all bag",
    " all.all bag",
    " 3*all bag",
    " sword",
    " the",
    "",
];

/// Somebody else is dead, and has left most of what there is.
const ROBS: [&str; 8] = [
    " all corpse",
    " all corpse",
    " all corpse",
    " all.lamp corpse",
    " all.lamp from the corpse",
    " 3*lamp corpse",
    " sword corpse",
    " coins corpse",
];

/// Mostly all lamps, of which somebody has more than one, and one of them is cursed now and then.
const JUNKS: [&str; 15] = [
    " sword",
    " lamp",
    " all.lamp",
    " all.lamp",
    " all.lamp",
    " all.lamp",
    " all.sword",
    " 2*lamp",
    " 9*sword",
    " all.coins",
    " bag",
    " all",
    " crown",
    " lamp ",
    "",
];

/// A god has more than they give, and nobody can have more than is in a hand.
const GIVES: [&str; 40] = [
    " sword ben",
    " sword ben",
    " sword to the cat",
    " sword ann",
    " lamp ben",
    " lamp ben",
    " lamp cat",
    " lamp cat",
    " lamp ann",
    " all.lamp ben",
    " all.lamp cat",
    " all.sword ann",
    " all.crown ben",
    " 2*lamp ben",
    " 3*lamp cat",
    " 9*sword ann",
    " 2.lamp cat",
    " bag ben",
    " bag cat",
    " all ben",
    " all.all ben",
    " lamp zoe",
    " lamp 2.ben",
    " lamp",
    " the",
    "",
    " 5 coins ben",
    " 5 coins to the cat",
    " 1 COIN ann",
    " 100001 coins ben",
    " 100001 coins cat",
    " 300000 coins cat",
    " 2147483647 coins ben",
    " 4294967295 coins ben",
    " 0 coins ben",
    " 5 coins",
    " 5 coins zoe",
    " 1.5 coins cat",
    " 5 ben",
    " 5",
];

const DONATIONS: [&str; 10] = [
    " sword",
    " lamp",
    " the lamp",
    "  lamp",
    " 2.lamp",
    " ring",
    " bag",
    " all.lamp",
    " crown",
    "",
];

pub(super) fn some_player(g: &mut Source, name: &str) -> Character {
    Character {
        words: name.to_lowercase().as_str().into(),
        flags: some_of(g, &[PLR_COLOR, PLR_AUTOSPLIT], 0.5),
        affected: some_of(g, &[AFF_BLIND, AFF_INVISIBLE, AFF_DETECT_INVISIBLE], 0.1),
        trust: *g.pick(&[0, 0, 0, 0, 0, 0, 2, 3, 9]),
        level: *g.pick(&[1, 2, 40, 40, 50]),
        own: Some(Own {
            gold: [
                *g.pick(&[0, 5, 10, 400_000, HANDS - 1, HANDS, FULL - 1, FULL]),
                0,
            ],
            since: NOW.0,
            ..Own::default()
        }),
        ..somebody(name)
    }
}

/// The holders are those who can have something: nobody has anything in a body that waits.
fn some_thing(g: &mut Source, n: usize, holders: [usize; 4]) -> Thing {
    let is_bag = n < BAGS;
    let is_gold = !is_bag && g.bool_with(0.2);
    let words = match () {
        () if is_bag => *g.pick(&["bag", "bag corpse", "bag corpse", "sword bag corpse"]),
        () if is_gold => "coins gold",
        () => *g.pick(&["sword long", "lamp", "lamp", "lamp brass", "ring"]),
    };
    let place = match g.int(0..12) {
        0..5 => Place::Room(0),
        5..7 if !is_bag => Place::Inside(g.int(0..BAGS)),
        9 => Place::Room(1),
        _ => Place::Carried(*g.pick(&holders)),
    };
    let (kind, values) = match () {
        () if is_bag => {
            let closed = if g.bool_with(0.2) { CLOSED } else { 0 };
            // The third says that it is a corpse, if its words do.
            (
                *g.pick(&[CONTAINER, CONTAINER, CONTAINER, 1]),
                [50, closed, *g.pick(&[-1, -1, -1, 0]), 0],
            )
        }
        () if is_gold => {
            let coins = *g.pick(&[0, 1, 7, 100, 100_000, 100_001, 600_000, FULL]);
            (MONEY, [coins, 0, 0, 0])
        }
        () => (*g.pick(&[1, 5, 6, 7, 9]), [0; 4]),
    };
    Thing {
        place,
        invisible: g.bool_with(0.12),
        flags: some_of(g, &[ITEM_NODROP], 0.12),
        kind,
        values,
        level: *g.pick(&[0, 0, 0, 0, 0, 0, 2, 41, 51]),
        can_be_taken: g.bool_with(0.93),
        weight: *g.pick(&[0, 1, 1, 1, 2, 5, 60, 130]),
        cost: *g.pick(&[-1, 0, 1, 100, 100]),
        remains: (is_bag && g.bool_with(0.8)).then(|| (*g.pick(&["ann", "zoe", "zoe"])).into()),
        ..thing(words, &format!("thing {n}"))
    }
}

/// Two such players, the second one in the shape of a cat now and then, and somebody who watches. And
/// which bodies those two have.
pub(super) fn some_scene(
    g: &mut Source,
    player: impl Fn(&mut Source, &str) -> Character,
) -> (Scene, [usize; 2]) {
    let mut characters = vec![player(g, "Ann"), player(g, "Ben")];
    characters.push(Character {
        words: "cat".into(),
        body: ACT_ISNPC,
        ..somebody("The cat")
    });
    let is_shape = g.bool_with(0.3);
    if !is_shape {
        for one in [PLAYERS[1], SHAPE] {
            let is_far = g.bool_with(0.2);
            characters[one].room = Some(usize::from(is_far));
        }
    }
    let mut follows = Vec::new();
    if g.bool_with(0.6) {
        let other = if is_shape { SHAPE } else { PLAYERS[1] };
        follows.push((other, PLAYERS[0]));
        for one in [other, PLAYERS[0]] {
            characters[one].affected |= GROUP;
        }
    }
    if is_shape {
        takes_shape(&mut characters, PLAYERS[1], SHAPE, None);
    }
    let mut scene = scene(characters);
    scene.follows = follows;
    let plays = [PLAYERS[0], if is_shape { SHAPE } else { PLAYERS[1] }];
    scene.connections = plays.map(Some).into();
    if !is_shape {
        scene.watching = vec![SHAPE];
    }
    (scene, plays)
}

/// What hardly ever comes about by itself, since much has to fit. Whoever types it has nothing but the things
/// that are named here, the cat has none, and nothing has moved yet.
const STICKS: [Line; 6] = [
    ("junk", " all.gem"),
    ("drop", " gem"),
    ("donate", " gem"),
    ("junk", " gem"),
    ("drop", " all"),
    ("give", " 5 coins cat"),
];
const OF_A_GOD: [Line; 5] = [
    ("put", " gem box"),
    ("get", " altar"),
    ("give", " 300000 coins cat"),
    ("give", " 300000 coins cat"),
    ("get", " hoard"),
];
/// There is no chest for the gems.
const OF_THE_DEAD: [Line; 5] = [
    (LOOTS, "gold"),
    ("get", " all.gem zoe"),
    ("donate", " gem"),
    ("get", " zoe"),
    (LOOTS, "all"),
];
const WITH_BAGS: [Line; 8] = [
    ("put", " sack sack"),
    ("put", " sack purse"),
    ("put", " sack pouch"),
    ("get", " sack pouch"),
    ("get", " anvil sack"),
    ("get", " gem box"),
    ("put", " gem box"),
    ("junk", " all.gem"),
];
/// The cat gets it all until its hands are full, if it can. Nobody can donate something twice.
const GIFTS: [Line; 10] = [
    ("give", " all.gem cat"),
    ("give", " gem cat"),
    ("give", " crown cat"),
    ("give", " anvil cat"),
    ("drop", " anvil"),
    ("donate", " pearl"),
    ("get", " pearl misc"),
    ("donate", " pearl"),
    ("give", " all.pearl cat"),
    ("give", " all.pea cat"),
];
const ALONE: [Line; 4] = [
    ("donate", " gift"),
    ("get", " all"),
    ("drop", " 9*pea"),
    ("drop", " all"),
];

const FOR_MISC: &str = "chest donate misc";

/// Brings the things for one of these now and then, and says what is typed first.
fn begins(g: &mut Source, case: &mut Case) -> &'static [Line] {
    let begins = g.int(0..12);
    if begins > 5 {
        return &[];
    }
    let who = PLAYERS[0];
    let land = &mut case.scene.land;
    let is = &mut land.characters[who];
    (is.trust, is.affected) = (0, is.affected & GROUP);
    if let Some(own) = &mut is.own {
        own.gold[0] = 10;
    }
    for item in &mut land.items {
        let is_alone = begins == 5 && item.place == Place::Room(0);
        if is_alone || [who, SHAPE].map(Place::Carried).contains(&item.place) {
            item.place = Place::Room(1);
        } else if begins == 2 && item.words.as_bytes() == FOR_MISC.as_bytes() {
            item.place = Place::Room(0);
        }
    }
    let next = land.items.len();
    let (here, hands) = (Place::Room(0), Place::Carried(who));
    let is = |place, words: &str| Thing {
        place,
        can_be_taken: true,
        cost: 100,
        ..thing(words, &format!("thing: {words}"))
    };
    let holds = |place, words: &str, mark: i32| Thing {
        kind: CONTAINER,
        values: [50, mark, -1, 0],
        ..is(place, words)
    };
    let chest = Thing {
        values: [1000, 0, 0, 0],
        ..holds(Place::Room(1), FOR_MISC, 0)
    };
    let coins = |place, words: &str, coins: i32| Thing {
        kind: MONEY,
        values: [coins, 0, 0, 0],
        ..is(place, words)
    };
    let cursed = Thing {
        flags: ITEM_NODROP,
        ..is(hands, "gem")
    };
    let (things, lines): (Vec<_>, &[Line]) = match begins {
        // One that can go comes before the one that is cursed, from whichever end they are taken.
        0 => {
            let cat = &mut land.characters[SHAPE];
            (cat.room, cat.body) = (Some(0), cat.body | ACT_LIQUID);
            let unseen = Thing {
                invisible: true,
                ..is(hands, "pearl")
            };
            let all = vec![is(hands, "gem"), cursed, is(hands, "gem"), unseen];
            (all, &STICKS)
        }
        1 => {
            let is_god = &mut land.characters[who];
            is_god.trust = DEMIGOD;
            is_god.flags |= PLR_AUTOSPLIT;
            let cat = &mut land.characters[SHAPE];
            (cat.room, cat.body) = (Some(0), cat.body & !ACT_LIQUID);
            let altar = Thing {
                can_be_taken: false,
                ..is(here, "altar")
            };
            let hoard = coins(here, "hoard", 600_000);
            (vec![cursed, holds(here, "box", 0), altar, hoard], &OF_A_GOD)
        }
        2 => {
            case.dead = next;
            let of = Place::Inside(next);
            let corpse = Thing {
                remains: Some("zoe".into()),
                ..holds(here, "corpse zoe", 0)
            };
            let gold = coins(of, "coins gold", 100);
            (
                vec![corpse, is(of, "gem"), is(of, "gem"), gold],
                &OF_THE_DEAD,
            )
        }
        3 => {
            let anvil = Thing {
                weight: 130,
                ..is(Place::Inside(next), "anvil")
            };
            // What is in the sack fills the pouch to the last pound, and is one too much for the purse.
            let has_room = |words, pounds| Thing {
                values: [pounds, 0, -1, 0],
                ..holds(hands, words, 0)
            };
            let all = vec![
                holds(hands, "sack", 0),
                anvil,
                has_room("pouch", 131),
                has_room("purse", 130),
                holds(here, "box", CLOSED),
                is(Place::Inside(next + 4), "gem"),
                is(hands, "gem"),
                is(hands, "gem"),
            ];
            (all, &WITH_BAGS)
        }
        4 => {
            land.characters[who].room = Some(1);
            let cat = &mut land.characters[SHAPE];
            (cat.room, cat.body) = (Some(1), cat.body & !ACT_LIQUID);
            // Whoever has it for a shape has its level.
            cat.own = None;
            for one in [Some(SHAPE), cat.shape_of].into_iter().flatten() {
                land.characters[one].level = 1;
            }
            land.ask_monsters();
            let peas = std::iter::repeat_n(is(hands, "pea"), 20);
            let crown = Thing {
                level: 51,
                ..is(hands, "crown")
            };
            let anvil = Thing {
                weight: 1000,
                ..is(hands, "anvil")
            };
            let gems = [is(hands, "gem"), cursed, is(hands, "gem")];
            let others = [is(hands, "pearl"), is(hands, "pearl"), crown, anvil, chest];
            (gems.into_iter().chain(others).chain(peas).collect(), &GIFTS)
        }
        // But somebody is with the chests.
        _ => {
            land.characters[SHAPE].room = Some(1);
            let all = vec![is(hands, "gift"), chest, is(hands, "pea"), is(hands, "pea")];
            (all, &ALONE)
        }
    };
    land.items.extend(things);
    lines
}

fn some_case(g: &mut Source) -> Case {
    let (mut scene, plays) = some_scene(g, some_player);
    scene.land.characters[SHAPE].body |= some_of(g, &[ACT_LIQUID], 0.15);
    // The second one is where the chests are.
    scene.land.rooms.push(Room::default());
    scene.land.rooms_before = 2623;
    let count = *g.pick(&[5, 9, 14, 30]);
    scene.land.items.clear();
    scene.land.ask_monsters();
    let [ann, ben] = plays;
    let holders = [ann, ann, ben, SHAPE];
    scene.land.items = (0..count).map(|n| some_thing(g, n, holders)).collect();
    let is_grave = g.bool_with(0.3);
    if is_grave {
        let items = &mut scene.land.items;
        items[0] = Thing {
            place: Place::Room(0),
            kind: CONTAINER,
            values: [50, 0, -1, 0],
            remains: Some("zoe".into()),
            ..thing("bag corpse", "the corpse of Zoe")
        };
        for item in &mut items[BAGS..] {
            if g.bool_with(0.6) {
                item.place = Place::Inside(0);
            }
        }
    }
    for of in ["weapon", "armor", "misc", "misc"] {
        if g.bool_with(0.5) {
            let words = format!("chest donate {of}");
            scene.land.items.push(Thing {
                place: Place::Room(1),
                kind: CONTAINER,
                values: [1000, 0, 0, 0],
                ..thing(&words, &format!("the chest for {of}"))
            });
        }
    }
    let mut case = Case {
        scene,
        dead: 0,
        lines: Vec::new(),
    };
    let first = begins(g, &mut case);
    let others = (first.len()..14).map(|_| {
        let who = match g.bool_with(0.06) {
            true => SHAPE,
            false => plays[usize::from(g.bool_with(0.35))],
        };
        if is_grave && g.bool_with(0.3) {
            return (who, "get", *g.pick(&ROBS));
        }
        if is_grave && g.bool_with(0.15) {
            return (who, LOOTS, *g.pick(&["all", "gold"]));
        }
        match g.int(0..15) {
            0..5 => (who, "get", *g.pick(&GETS)),
            5..7 => (who, "drop", *g.pick(&DROPS)),
            7..9 => (who, "put", *g.pick(&PUTS)),
            9 => (who, "junk", *g.pick(&JUNKS)),
            10..13 => (who, "give", *g.pick(&GIVES)),
            _ => (who, "donate", *g.pick(&DONATIONS)),
        }
    });
    let first = first
        .iter()
        .map(|(command, rest)| (PLAYERS[0], *command, *rest));
    case.lines = first.chain(others).collect();
    case
}

const SEEN: [&str; 79] = [
    "a corpse is robbed",
    "a corpse is robbed of a part",
    "a cursed gift",
    "a cursed thing is not given",
    "a gift is told to the log",
    "a god cannot put away what is cursed",
    "a god gives coins that they keep",
    "a god takes what stays where it is",
    "all of a kind",
    "all of it is not put away",
    "all of them are given",
    "all that is there",
    "coins",
    "coins are dropped",
    "coins are given",
    "coins are shared",
    "coins are told to the log",
    "cursed",
    "cursed junk",
    "cursed, and all others go",
    "donated",
    "dropped",
    "given",
    "given to oneself, or no coins",
    "given, but the next one is cursed",
    "gold of the dead",
    "junk",
    "junk of a kind",
    "junk, but the next one is cursed",
    "less than no coins",
    "more than a hand is for",
    "more than one is given",
    "no bag to put it in",
    "no container",
    "no room for the coins",
    "no such container",
    "no such junk",
    "no such thing here",
    "no such thing in the bag",
    "no such thing in the hands",
    "nobody to give coins to",
    "nobody to give it to",
    "not so many as wanted",
    "not so many coins",
    "not told into what",
    "not told what",
    "not told what junk",
    "not told what to donate",
    "not told what to give to whom",
    "nothing goes to a pool",
    "nothing in the bag",
    "nothing in the hands",
    "nothing there",
    "nothing to donate",
    "nothing to give",
    "nothing to put away",
    "out of a bag",
    "out of a bag that is too heavy to lift",
    "put away",
    "put into a closed bag",
    "put into a lamp",
    "put into itself",
    "somebody sees it come",
    "something unseen is dropped",
    "stays where it is",
    "taken from the dead",
    "the bag is closed",
    "the dead are elsewhere",
    "the dead have nothing like it",
    "the hands of the other one are full",
    "there is no chest",
    "too heavy",
    "too heavy for the other one",
    "too many coins",
    "too many things",
    "too much for a bag",
    "too powerful to be given",
    "too puny",
    "worth nothing",
];

#[test]
fn things_go_where_the_server_puts_them() {
    let mut server = server();
    reaches(&SEEN, 800, some_case, |case| {
        server.lay_out(&case.scene);
        server.has_a_disk(true);
        let mut ours = Ours::new(&case.scene);
        let items = &case.scene.land.items;
        let mut had = server.stores();
        assert_eq!(ours.stores(), had, "before anybody does anything");
        let people = &case.scene.land.characters;
        let mut had_gold = purses(&mut server, people);
        let dead = i64::try_from(case.dead).unwrap();
        for (who, command, argument) in &case.lines {
            let is = |name: &str| *command == name;
            let is_loot = is(LOOTS);
            // A corpse can be junk by now.
            if is_loot && !had.iter().flatten().any(|all| all.contains(&dead)) {
                continue;
            }
            let say = (*who, *command, *argument);
            let events = if is_loot {
                let what = match *argument {
                    "all" => Loot::Everything,
                    _ => Loot::Gold,
                };
                let theirs = server.loots(*who, what, case.dead);
                let our = ours.loots(*who, what, case.dead);
                assert_eq!(our, theirs, "{say:?}");
                our
            } else {
                told(&mut server, &mut ours, &does(*who, command, argument))
            };
            let has = server.stores();
            assert_eq!(ours.stores(), has, "{say:?}, after {events:?}");
            let holds = purses(&mut server, people);
            assert_eq!(ours.purses(), holds, "{say:?}, after {events:?}");

            let reads = events.iter().filter_map(|event| match event {
                Event::Read(reader, text) if reader == who => {
                    Some(String::from_utf8_lossy(text.as_bytes()))
                }
                _ => None,
            });
            let read: String = reads.collect();
            let says = |text: &str| read.contains(text);
            let is_get = is("get");
            let taken: Vec<_> = has[1][*who]
                .iter()
                .filter(|item| !had[1][*who].contains(item))
                .collect();
            let stays = |item: &&i64| {
                let item = usize::try_from(**item).ok();
                item.is_some_and(|item| !items[item].can_be_taken)
            };
            cover(
                is_get && taken.iter().any(stays),
                "a god takes what stays where it is",
            );
            cover(
                argument.starts_with(" all.") && taken.len() > 1,
                "all of a kind",
            );
            cover(
                is_loot && *argument == "all" && !taken.is_empty(),
                "taken from the dead",
            );
            let is_richer = had_gold[*who][0] < holds[*who][0];
            cover(
                is_loot && *argument == "gold" && is_richer,
                "gold of the dead",
            );
            // Somebody blind does not find the dead at their feet either.
            let is_beside = people[*who]
                .room
                .is_some_and(|room| had[0][room].contains(&dead));
            cover(
                is_loot && says("You do not see or have the") && !is_beside,
                "the dead are elsewhere",
            );
            cover(is_loot && read.is_empty(), "the dead have nothing like it");
            cover(says("OK.") && is_get, "all that is there");
            cover(says("There was "), "coins");
            cover(
                had_gold[*who][0] > holds[*who][0] && is("drop"),
                "coins are dropped",
            );
            cover(says("You split "), "coins are shared");
            let is_told = |what: &[u8]| {
                events.iter().any(|event| match event {
                    Event::Log(text) => {
                        text.as_bytes().windows(what.len()).any(|some| some == what)
                    }
                    _ => false,
                })
            };
            cover(is_told(b" coins"), "coins are told to the log");
            cover(is_told(b"CORPSE LOOT"), "a corpse is robbed");
            let is_whole = !is_told(b"PLAYER LOOT");
            cover(
                is_told(b"CORPSE LOOT") && is_whole,
                "a corpse is robbed of a part",
            );
            cover(says("You can't drop  "), "cursed, and all others go");
            cover(says("You can't drop it"), "cursed");
            cover(says("You drop thing"), "dropped");
            cover(says("Sorry, you can't do that!"), "less than no coins");
            cover(says("(yet)"), "more than a hand is for");
            cover(says("is not a container"), "no container");
            cover(
                is_get && says("You do not see or have the"),
                "no such container",
            );
            cover(says("You don't see "), "no such thing here");
            cover(says("does not contain the"), "no such thing in the bag");
            let is_missing = says("You do not have that item.");
            cover(
                is_missing && !says("You drop "),
                "no such thing in the hands",
            );
            cover(is_missing && says("You drop "), "not so many as wanted");
            cover(says("You haven't got that many"), "not so many coins");
            cover(says("Get what?"), "not told what");
            cover(says("You do not see anything in"), "nothing in the bag");
            cover(
                says("You do not seem to have anything"),
                "nothing in the hands",
            );
            cover(says("You see nothing here"), "nothing there");
            cover(is_get && says(" from thing"), "out of a bag");
            let carries: i32 = has[1][*who]
                .iter()
                .filter_map(|item| usize::try_from(*item).ok())
                .map(|item| items[item].weight)
                .sum();
            let is_own = is_get && says(" from thing") && !taken.is_empty();
            cover(
                is_own && carries > 120,
                "out of a bag that is too heavy to lift",
            );
            cover(says("You drop something."), "something unseen is dropped");
            cover(says("You can't take that!"), "stays where it is");
            cover(says(" is closed."), "the bag is closed");
            cover(says("that much weight"), "too heavy");
            cover(says("You can't possible carry"), "too many coins");
            cover(says("that many items"), "too many things");
            cover(says("far too puny"), "too puny");
            // In a bag:
            let stuck = says("You can't let go of it");
            cover(is("put") && stuck, "a god cannot put away what is cursed");
            cover(says("You don't have the bag"), "no bag to put it in");
            cover(says("Put ") && says(" in what?"), "not told into what");
            cover(is("put") && says("is not a container"), "put into a lamp");
            cover(says("You put thing"), "put away");
            let in_vain = says("You don't have the ") && !says("the bag");
            cover(is("put") && in_vain, "nothing to put away");
            cover(says("sorry, you can't"), "all of it is not put away");
            cover(says("It seems to be closed"), "put into a closed bag");
            cover(says("into itself"), "put into itself");
            cover(says("It won't fit"), "too much for a bag");
            // To somebody else:
            let is_give = is("give");
            let given = had[1][*who].len().saturating_sub(has[1][*who].len());
            cover(is_give && given == 1, "given");
            cover(is_give && given > 1, "more than one is given");
            cover(
                is_give && given == 0 && stuck,
                "a cursed thing is not given",
            );
            cover(
                is_give && given > 0 && stuck,
                "given, but the next one is cursed",
            );
            cover(says("anything like that.") && given == 0, "nothing to give");
            cover(
                says("anything like that.") && given > 0,
                "all of them are given",
            );
            cover(says("No one by that name"), "nobody to give it to");
            cover(says("Give what to who?"), "not told what to give to whom");
            cover(
                says("can't give anything to that"),
                "nothing goes to a pool",
            );
            cover(
                says("object of that much power"),
                "too powerful to be given",
            );
            cover(says("hands full."), "the hands of the other one are full");
            cover(
                says(" can't carry that much weight."),
                "too heavy for the other one",
            );
            let is_ok = is_give && says("Ok.");
            let (pays, gets) = (had_gold[*who][0] > holds[*who][0], had_gold != holds);
            cover(is_ok && pays, "coins are given");
            cover(is_ok && gets && !pays, "a god gives coins that they keep");
            cover(is_ok && !gets, "given to oneself, or no coins");
            cover(says("To who?"), "nobody to give coins to");
            cover(says("person cant carry any more"), "no room for the coins");
            cover(is_told(b" gave "), "a gift is told to the log");
            // Out of the world:
            let junk = says("You junk ");
            cover(junk && !says(")."), "junk");
            cover(junk && says(")."), "junk of a kind");
            cover(junk && stuck, "junk, but the next one is cursed");
            cover(is("junk") && !junk && stuck, "cursed junk");
            cover(is("junk") && says("anything like that"), "no such junk");
            cover(says("Junk what?"), "not told what junk");
            // And to the chests:
            cover(says("You generously donate"), "donated");
            cover(says("There is no chest"), "there is no chest");
            let is_there = |event: &Event| match event {
                Event::Read(_, text) => {
                    String::from_utf8_lossy(text.as_bytes()).contains("materializes")
                }
                _ => false,
            };
            cover(events.iter().any(is_there), "somebody sees it come");
            cover(says("can't donate it"), "a cursed gift");
            cover(says("What do you wish"), "not told what to donate");
            cover(says("what you don't have"), "nothing to donate");
            cover(says("a bit of value"), "worth nothing");
            (had, had_gold) = (has, holds);
        }
    });
}

/// Nobody robs themselves, also after a thousand scenes in which their name is used twenty times. The
/// server compares two names by their address, and has only so many uses of one text: `drive/texts.h`.
#[test]
fn the_thousandth_scene_is_as_the_first() {
    let mut server = server();
    let is = |words: &str| Thing {
        place: Place::Room(0),
        can_be_taken: true,
        ..thing(words, words)
    };
    let corpse = Thing {
        kind: CONTAINER,
        values: [50, 0, -1, 0],
        remains: Some("ann".into()),
        ..is("corpse")
    };
    let gem = Thing {
        place: Place::Inside(0),
        ..is("gem")
    };
    let mut scene = scene(vec![Character {
        words: "ann".into(),
        own: Some(Own::default()),
        ..somebody("Ann")
    }]);
    scene.land.items = vec![corpse, gem];
    scene.land.items.extend([(); 20].map(|()| is("ann")));
    for before in 0..1000 {
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        let events = told(&mut server, &mut ours, &does(0, "get", " all corpse"));
        let is_read = events
            .iter()
            .any(|event| matches!(event, Event::Read(0, _)));
        let is_told = events.iter().any(|event| matches!(event, Event::Log(_)));
        assert!(is_read && !is_told, "after {before} others: {events:?}");
    }
}
