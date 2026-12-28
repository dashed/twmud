//! Whoever rents a room, checks in for a long time or asks what it costs: `game::inn` must say, take,
//! save and leave in the room what the server's own `receptionist` does.

use conformance::land::Own;
use conformance::movement::flag::ACT_ISNPC;
use conformance::rent::{Auction, Guest, Stay};
use conformance::scratch_for_process;
use conformance::shops::{Goods, Ware};
use conformance::things::Stores;
use conformance::world::NOW;
use game::rent::Offer;
use game::save::InFile;

use super::socials::{deeds, server};
use super::*;
use crate::shapes::{takes_shape, waits};

const RENT: u16 = 92;
const OFFER: u16 = 93;
const CHECK_IN: u16 = 484;

const ACT_IT: i64 = 1 << 17;
const ITEM_RARE: i64 = 1 << 25;

const RECEPTIONIST: usize = 0;
/// Both play their own bodies, or the second one has a shape and their body waits. Without them it is a
/// monster.
const GUESTS: [usize; 2] = [1, 2];
const SHAPE: usize = 3;

/// The only room where anything costs something: `RM_MORGUE_HOLDING`.
const MORGUE: i64 = 3032;

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    auction: Auction,
    disk_is_full: bool,
    /// Nothing is what the receptionist does when nobody asks them.
    visits: Vec<(Option<Stay>, u32)>,
}

fn some_thing(g: &mut Source, place: Place) -> Thing {
    let rent = *g.pick(&[
        -1, -1, -1, 0, 0, 0, 1, 3, 4, 99, 100, 333, 60_000, 1_000_000,
    ]);
    let (words, name) = *g.pick(&[
        ("lamp", "a lamp"),
        ("ring", "the ring of somebody whose name is long"),
        ("rag", ""),
        ("bag", "a bag"),
    ]);
    Thing {
        place,
        rent,
        flags: some_of(g, &[ITEM_RARE], 0.3),
        invisible: g.bool_with(0.1),
        // Of 2, 10, 17 and 19 somebody can have as many as they like.
        kind: *g.pick(&[1, 2, 5, 9, 10, 12, 15, 15, 17, 19]),
        ..thing(words, name)
    }
}

/// What they have, and what is in it.
fn some_things(g: &mut Source, crowded: bool) -> Vec<Thing> {
    let mut things: Vec<Thing> = Vec::new();
    let mut slots: Vec<usize> = (0..19).collect();
    for n in 0..g.int(0..=12) {
        let who = *g.pick(&GUESTS);
        let place = match g.int(0..10) {
            0..4 if n > 0 => Place::Inside(g.int(0..n)),
            4..7 => Place::Worn(who, slots.remove(g.int(0..slots.len()))),
            _ => Place::Carried(who),
        };
        things.push(some_thing(g, place));
    }
    if crowded {
        let first = things.len();
        // Of some of them somebody can have as many as they like, or of none.
        let kinds: &[i64] = if g.bool_with(0.5) {
            &[12]
        } else {
            &[12, 5, 9, 19]
        };
        things.extend((0..g.int(50..=58)).map(|n| Thing {
            place: match n {
                0..20 => Place::Carried(GUESTS[0]),
                _ => Place::Inside(first),
            },
            kind: *g.pick(kinds),
            ..thing("rag", "a rag")
        }));
    }
    things
}

fn some_case(g: &mut Source) -> Case {
    let is_morgue = g.bool_with(0.5);
    let crowded = g.bool_with(0.25);
    let items = some_things(g, crowded);
    let everything: i64 = items.iter().map(|thing| i64::from(thing.rent.max(0))).sum();
    let guest = |g: &mut Source, name: &str| {
        let near = [0, 5, everything * 3 / 10, everything * 6 / 10, everything];
        let gold = [(); 2].map(|()| *g.pick(&near) + g.int(-1..=1));
        Character {
            words: name.to_lowercase().as_str().into(),
            body: some_of(g, &[ACT_IT], 0.06),
            flags: some_of(g, &[PLR_COLOR], 0.5),
            affected: some_of(g, &[AFF_INVISIBLE], 0.2) | some_of(g, &[AFF_BLIND], 0.05),
            trust: *g.pick(&[0, 0, 0, 0, 1, 9]),
            own: Some(Own {
                gold: gold.map(|gold| gold.max(0) as i32),
                since: NOW.0,
                dropped: g.int(0..=2),
                ..Own::default()
            }),
            ..somebody(name)
        }
    };
    let mut characters = vec![
        Character {
            words: "receptionist".into(),
            body: ACT_ISNPC,
            position: *g.pick(&[8, 8, 8, 8, 8, 8, 8, 6, 5, 4]),
            affected: some_of(g, &[AFF_INVISIBLE, AFF_BLIND], 0.1),
            sex: g.int(0..=2),
            ..somebody("The receptionist")
        },
        guest(g, "Ann"),
        guest(g, "Ben"),
        Character {
            body: ACT_ISNPC,
            words: "cat".into(),
            ..somebody("The cat")
        },
    ];
    // A bash or trip can leave the innkeeper sitting and paralysed.
    let keeper = &mut characters[RECEPTIONIST];
    if keeper.position == 6 && g.bool_with(0.5) {
        keeper.affected |= AFF_PARALYSIS;
    }
    let is_shape = g.bool_with(0.3);
    if is_shape {
        takes_shape(&mut characters, GUESTS[1], SHAPE, None);
    }
    let mut scene = scene(characters);
    scene.land.rooms_before = if is_morgue { MORGUE - 1 } else { 0 };
    // What the body that waits has is with the shape.
    scene.land.items = items;
    if is_shape {
        for thing in &mut scene.land.items {
            thing.place = match thing.place {
                Place::Carried(who) if who == GUESTS[1] => Place::Carried(SHAPE),
                Place::Worn(who, slot) if who == GUESTS[1] => Place::Worn(SHAPE, slot),
                place => place,
            };
        }
    }
    scene.land.ask_monsters();
    let play = (1..4).filter(|who| !is_shape || *who != GUESTS[1]);
    scene.connections = play.map(Some).collect();
    let visits = (0..8).map(|_| {
        let who = match g.bool_with(0.08) {
            true => SHAPE,
            false if is_shape => GUESTS[0],
            false => *g.pick(&GUESTS),
        };
        let stay = Stay {
            receptionist: RECEPTIONIST,
            who,
            command: *g.pick(&[
                RENT, RENT, RENT, CHECK_IN, CHECK_IN, CHECK_IN, OFFER, OFFER, 91,
            ]),
            argument: (*g.pick(&["", " room", " 5"])).to_owned(),
        };
        (g.bool_with(0.6).then_some(stay), g.int(0..100_000))
    });
    let visits = visits.collect();
    let is_there = |g: &mut Source, who| g.bool_with(0.06).then_some(who);
    Case {
        visits,
        auction: [is_there(g, GUESTS[0]), is_there(g, GUESTS[1])],
        disk_is_full: g.bool_with(0.12),
        scene,
    }
}

const SEEN: [&str; 24] = [
    "a check-in",
    "a god pays nothing",
    "a paralysed receptionist cannot give a room",
    "a room",
    "a shape or a monster",
    "asleep",
    "gold in the bank pays no check-in",
    "gold is paid",
    "nobody is saved",
    "not for them",
    "of a bag only what is in it stays",
    "one of a kind that is limited",
    "only an offer",
    "something comes off",
    "something of theirs cannot be kept",
    "something stays in the room",
    "somebody is it",
    "the receptionist does something",
    "the receptionist does nothing",
    "their hands let go of something, and so does the rest of them",
    "too dear",
    "too many things",
    "too many things that do not count",
    "up for auction",
];

#[test]
fn an_inn_keeps_what_the_servers_does() {
    let mut server = server();
    reaches(&SEEN, 1500, some_case, |case| {
        server.lay_out(&case.scene);
        server.opens_an_inn(RECEPTIONIST, case.auction);
        server.has_a_disk(!case.disk_is_full);
        let mut ours = Ours::new(&case.scene);
        ours.deeds = Some(deeds());
        ours.auction = case.auction;
        ours.mail.cannot_save = case.disk_is_full.then_some(InFile::Last);
        // The server leaves a copy of the gold in a body that waits: see the bank.
        let everything = |server: &mut Server| {
            let mut guests = server.guests();
            for (who, guest) in guests.iter_mut().enumerate() {
                if waits(&case.scene.land.characters, who) {
                    guest.0 = 0;
                }
            }
            (guests, server.stores())
        };
        let mut had = everything(&mut server);
        assert_eq!((ours.guests(), ours.stores()), had, "before anybody comes");
        for (stay, seed) in &case.visits {
            server.chances(*seed);
            ours.chances(*seed);
            let Some(stay) = stay else {
                let (theirs, did) = server.idles(RECEPTIONIST);
                assert_eq!(ours.idles(RECEPTIONIST), (theirs, did), "{seed}");
                cover(did, "the receptionist does something");
                cover(!did, "the receptionist does nothing");
                continue;
            };
            let costs = server.costs(stay.who);
            assert_eq!(ours.costs(stay.who), costs, "{stay:?}");
            let (theirs, took) = server.stays(stay);
            assert_eq!(ours.stays(stay), (theirs.clone(), took), "{stay:?}");
            let has = everything(&mut server);
            assert_eq!((ours.guests(), ours.stores()), has, "{stay:?}, {theirs:?}");
            assert_eq!(ours.land.world.check(), Vec::<String>::new());
            let keeper = &case.scene.land.characters[RECEPTIONIST];
            let paralysed = keeper.affected & AFF_PARALYSIS != 0;
            note(stay, took, &theirs, costs, &had, &has, paralysed);
            had = has;
        }
    });
}

type Everything = (Vec<Guest>, Stores);

fn note(
    stay: &Stay,
    took: bool,
    events: &[Event],
    costs: Offer,
    had: &Everything,
    has: &Everything,
    paralysed: bool,
) {
    let Stay { who, command, .. } = *stay;
    let read = events.iter().filter_map(|event| match event {
        Event::Read(reader, text) if *reader == who => {
            Some(String::from_utf8_lossy(text.as_bytes()).into_owned())
        }
        _ => None,
    });
    let read = read.collect::<String>();
    let happens = |event| events.contains(&event);
    let is_gone = happens(Event::Gone(who));
    assert!(!is_gone || happens(Event::Saved(who, true)));
    let (before, after) = (had.0[who], has.0[who]);
    cover(!took, "not for them");
    let refused = read.contains("isn't able to talk to you");
    cover(refused && !paralysed, "asleep");
    let asks = who == GUESTS[0] && matches!(command, RENT | CHECK_IN);
    cover(
        paralysed && asks && refused && had == has,
        "a paralysed receptionist cannot give a room",
    );
    cover(read.contains("deal with monsters"), "a shape or a monster");
    cover(read.contains("on auction"), "up for auction");
    cover(read.contains("Tag someone first"), "somebody is it");
    cover(
        read.contains("(limited item)"),
        "one of a kind that is limited",
    );
    cover(
        read.contains("I refuse storing"),
        "something of theirs cannot be kept",
    );
    cover(read.contains("you can't afford'"), "too dear");
    cover(read.contains("I guess it's okay"), "a god pays nothing");
    cover(read.contains("I can't store more"), "too many things");
    let many: usize = had.1.iter().skip(1).flatten().map(Vec::len).sum();
    cover(
        many > 50 && is_gone && costs.things <= 50,
        "too many things that do not count",
    );
    cover(
        read.contains("can't afford long-term"),
        "gold in the bank pays no check-in",
    );
    cover(
        command == OFFER && read.contains("Rent is now"),
        "only an offer",
    );
    cover(is_gone && command == RENT, "a room");
    cover(is_gone && command == CHECK_IN && after.2, "a check-in");
    cover(after.0 < before.0, "gold is paid");
    cover(happens(Event::Timers(who)) && !is_gone, "nobody is saved");
    cover(has.1[0] != had.1[0], "something stays in the room");
    cover(has.1[2] != had.1[2], "something comes off");
    cover(
        has.1[1] != had.1[1] && has.1[2] != had.1[2],
        "their hands let go of something, and so does the rest of them",
    );
    let lies = |item: &i64| has.1[0].iter().flatten().any(|there| there == item);
    let came_out = |(bag, held): (usize, &Vec<i64>)| !lies(&(bag as i64)) && held.iter().any(lies);
    cover(
        had.1[3].iter().enumerate().any(came_out),
        "of a bag only what is in it stays",
    );
}

/// Of some things somebody can have as many as they like: by what they are, and by their number.
#[test]
fn the_same_things_count_as_in_the_server() {
    let edges = [22_006, 22_051, 5_230, 5_244, 8_716, 8_749];
    let around = edges.iter().flat_map(|edge| edge - 1..=edge + 1);
    let mut numbers: Vec<i32> = around.chain([1]).collect();
    numbers.sort_unstable();
    let item = |number: &i32| {
        format!("#{number}\nrag~\na rag~\nA rag.~\n~\n12 0 1\n0 0 0 0\n1 1 0\n0 0 0\n")
    };
    let goods = Goods {
        items: numbers.iter().map(item).collect(),
        ..Goods::default()
    };
    let dir = scratch_for_process("rent");
    let (mut server, mut counted) = (server(), 0);
    let mut scene = scene(vec![somebody("Ann")]);
    scene.land.items.clear();
    server.lay_out(&scene);
    server.stocks(&goods, &dir);
    let mut ours = Ours::with_goods(&scene, &goods);
    let kinds = numbers.iter().map(|number| (*number, 12));
    let all = kinds.chain((0..=i8::MAX).map(|kind| (1, kind)));
    for (number, kind) in all {
        let ware = Ware {
            number,
            cost: 1,
            weight: 0,
            kind,
            level: 0,
            flags: 0,
            values: [0; 4],
        };
        server.carries(0, &ware);
        ours.carries(0, &ware);
        let costs = server.costs(0);
        assert_eq!(ours.costs(0), costs, "{ware:?}");
        counted = costs.things;
    }
    // Of the numbers 10 are within the edges, and of all kinds four do not count.
    assert_eq!(counted, 19 - 10 + 128 - 4);
}
