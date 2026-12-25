//! Whom people see from afar: `game::looking::far` must show what `do_scan` and `do_farlook` in the
//! server's own act.info.c show, and `game::asking` the commands that `do_wizhelp` shows a god.

use conformance::land::Exit;
use conformance::movement::flag::{ACT_POLYSELF, EX_CLOSED, EX_ISDOOR, EX_SECRET};
use game::find::far::FURTHEST;
use game::world::number::Direction;

use super::looking::{does, shown};
use super::*;
use crate::shapes::takes_shape;

const SEEN: [&str; 15] = [
    "a closed door",
    "a god asks",
    "all around",
    "as far as it goes",
    "behind too many rooms",
    "commands of gods",
    "in another form",
    "in the same room",
    "into another zone",
    "nobody anywhere",
    "nobody of that name",
    "one of several",
    "one way only",
    "somebody unseen",
    "spotted",
];

/// From the number behind this one on, the small world has as many rooms as there are here.
const MANY_ROOMS: i64 = 3_000;

const PEOPLE: [(&str, &str); 5] = [
    ("guard", "a guard"),
    ("guard captain", "the captain of the $CRguard$CN"),
    (
        "captain",
        "A name that is longer than the thirty letters it has",
    ),
    ("Alia", "Alia"),
    ("ghost", ""),
];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    asks: Vec<Say>,
}

fn some_character(g: &mut Source, asks: bool, rooms: usize) -> Character {
    let (words, name) = *g.pick(&PEOPLE);
    let body = *g.pick(&[0, 0, ACT_ISNPC, ACT_ISNPC]);
    let is_god = asks && g.bool_with(0.2);
    let level = |g: &mut Source| if g.bool_with(0.1) { g.int(1..=10) } else { 0 };
    Character {
        room: Some(match g.int(0..=3) {
            _ if asks => 0,
            0 | 1 => FURTHEST.min(rooms - 1),
            _ => g.int(0..=rooms - 1),
        }),
        words: words.into(),
        name: name.into(),
        body,
        flags: some_of(g, &[PLR_COLOR], 0.5),
        affected: some_of(g, &[AFF_BLIND], 0.04)
            | some_of(g, &[AFF_TRUE_SIGHT, AFF_INFRAVISION, AFF_GREAT_SIGHT], 0.1)
            | some_of(g, &[AFF_INVISIBLE, AFF_DETECT_INVISIBLE, AFF_HIDE], 0.2),
        trust: if is_god && body == 0 {
            g.int(1..=10)
        } else {
            0
        },
        groups: if g.bool() { 0 } else { g.int(0..=u32::MAX) },
        invisible: level(g),
        sees: level(g),
        level: *g.pick(&[1, 40, 71]),
        position: STANDING,
        sex: g.int(0..=2),
        ..Character::default()
    }
    .possible()
}

/// A door, mostly open, or something that is none.
fn some_exit(g: &mut Source, to: usize) -> Exit {
    let flags = match g.int(0..=29) {
        0..=17 => 0,
        18..=26 => EX_ISDOOR,
        27 => EX_ISDOOR | EX_CLOSED,
        28 => EX_SECRET,
        _ => EX_CLOSED,
    };
    Exit {
        to: 1 + to as i64,
        flags,
        ..Exit::default()
    }
}

/// Long halls in one or two directions from the first room, and some other ways.
fn some_rooms(g: &mut Source, most: usize) -> Vec<Room> {
    let count = if g.bool() { most } else { g.int(1..=most) };
    let mut rooms: Vec<_> = (0..count)
        .map(|_| Room {
            flags: some_of(g, &[DARK, INDOORS], 0.1),
            night: g.bool_with(0.1),
            zone: u16::from(g.bool_with(0.04)),
            ..Room::default()
        })
        .collect();
    let mut join = |g: &mut Source, from: usize, way: Direction, to: usize| {
        let there = some_exit(g, to);
        rooms[from].exits.push((way, there));
        if g.bool_with(0.95) {
            // Now and then another room is on the other side of what one looks through.
            let from = if g.bool_with(0.06) {
                g.int(0..=count - 1)
            } else {
                from
            };
            let back = some_exit(g, from);
            rooms[to].exits.push((way.opposite(), back));
        }
    };
    let ways = Direction::ALL;
    let first = *g.pick(&ways);
    let turn = if g.bool() { count } else { g.int(1..=count) };
    for n in 1..turn {
        join(g, n - 1, first, n);
    }
    let second = *g.pick(&ways);
    if second != first && second != first.opposite() {
        for n in turn..count {
            join(g, if n == turn { 0 } else { n - 1 }, second, n);
        }
    }
    for room in &mut rooms {
        // A room has one exit in each direction, and here it is the last one.
        let mut seen = Vec::new();
        room.exits.reverse();
        room.exits.retain(|(way, _)| {
            let is_new = !seen.contains(way);
            seen.push(*way);
            is_new
        });
    }
    rooms
}

fn some_case(g: &mut Source) -> Case {
    // The number of the first room is 0 now and then, and leads nowhere for the server.
    let rooms_before = if g.bool_with(0.15) { -1 } else { MANY_ROOMS };
    let most = if rooms_before < 0 { 8 } else { 11 };
    let rooms = some_rooms(g, most);
    // The last one asks, now and then in another form. Their own body waits then, and nobody reads there.
    let asks = g.int(0..=8);
    let mut characters: Vec<_> = (0..=asks)
        .map(|n| some_character(g, n == asks, rooms.len()))
        .collect();
    let is_shape = asks > 0 && g.bool_with(0.15);
    if is_shape {
        characters[0].body = 0;
        characters[asks] = Character {
            body: ACT_ISNPC,
            ..characters[asks].clone()
        }
        .possible();
        takes_shape(&mut characters, 0, asks, None);
    }
    let connections = (usize::from(is_shape)..=asks).map(Some).collect();
    let ask = |g: &mut Source| {
        let word = *g.pick(&[
            "guard",
            "guard",
            "gua",
            "captain",
            "alia",
            "guard captain",
            "ghost",
            "",
        ]);
        let count = *g.pick(&[
            "",
            "",
            "1.",
            "2.",
            "2.",
            "2.",
            "3.",
            "0.",
            "-1.",
            "4294967298.",
        ]);
        let space = *g.pick(&["", " ", "  "]);
        match g.int(0..=9) {
            0 => does(asks, "wizhelp", ""),
            1..=5 => {
                let ways = [
                    "",
                    "",
                    "",
                    "n",
                    "north",
                    "E",
                    "sou",
                    "w",
                    "up",
                    "d",
                    "x",
                    "northern",
                    "n\u{e9}",
                    "north south",
                ];
                does(asks, "scan", &format!("{space}{}", *g.pick(&ways)))
            }
            _ => does(asks, "farlook", &format!("{space}{count}{word}")),
        }
    };
    let scene = Scene {
        connections,
        land: Land {
            rooms_before,
            rooms,
            characters,
            ..Land::default()
        },
        ..Scene::default()
    };
    Case {
        asks: (0..6).map(|_| ask(g)).collect(),
        scene,
    }
}

/// Every exit from a room leads to the number that it has there.
fn numbered(mut case: Case) -> Case {
    let before = case.scene.land.rooms_before;
    for room in &mut case.scene.land.rooms {
        for (_, exit) in &mut room.exits {
            exit.to += before;
        }
    }
    case
}

/// What there is to see, for the shares.
fn note(case: &Case, say: &Say, events: &[Event]) {
    let Say::Do(does) = say else {
        return;
    };
    let read = |event: &Event| match event {
        Event::Read(who, text) if *who == does.who => {
            Some(String::from_utf8_lossy(text.as_bytes()).into_owned())
        }
        _ => None,
    };
    let read = events.iter().find_map(read).unwrap_or_default();
    let land = &case.scene.land;
    let exits = || land.rooms.iter().flat_map(|room| &room.exits);
    match does.command.name() {
        "wizhelp" => cover(read.contains("wizhelp"), "commands of gods"),
        "farlook" => {
            let found = read.contains("you spot");
            cover(found, "spotted");
            cover(!found, "nobody of that name");
            let count = does.argument.as_bytes().contains(&b'2');
            cover(found && count, "one of several");
        }
        _ => {
            cover(read.contains("all around"), "all around");
            cover(read.contains("right here"), "in the same room");
            cover(read.contains("quite far"), "as far as it goes");
            cover(read.contains("Absolutely no-one"), "nobody anywhere");
            let who = &land.characters[does.who];
            cover(who.trust > 0, "a god asks");
            cover(who.body & ACT_POLYSELF != 0, "in another form");
            let closed = |exit: &Exit| exit.flags & EX_CLOSED != 0;
            cover(exits().any(|(_, exit)| closed(exit)), "a closed door");
            let zones = |room: &Room| room.zone != land.rooms[0].zone;
            cover(land.rooms.iter().any(zones), "into another zone");
            let leads = |room: usize, way, to: usize| {
                let mut exits = land.rooms[room].exits.iter();
                exits.any(|(side, exit)| *side == way && exit.to == land.number_of(to))
            };
            let one_way = |(room, way): (usize, Direction)| {
                let there = (0..land.rooms.len()).find(|to| leads(room, way, *to));
                there.is_some_and(|there| !leads(there, way.opposite(), room))
            };
            let all = (0..land.rooms.len()).flat_map(|room| Direction::ALL.map(|way| (room, way)));
            cover(all.into_iter().any(one_way), "one way only");
            cover(land.rooms.len() > FURTHEST + 1, "behind too many rooms");
            let hidden = |who: &Character| who.affected & (AFF_INVISIBLE | AFF_HIDE) != 0;
            cover(
                land.characters[..does.who].iter().any(hidden),
                "somebody unseen",
            );
        }
    }
}

/// Everybody reads the same, also those in the room of whoever peers around, and that one waits as
/// long for the next command.
#[test]
fn people_are_seen_from_afar_as_in_the_server() {
    let mut server = Server::new(program());
    reaches(&SEEN, 1_000, some_case, |case| {
        let case = numbered(case.clone());
        server.lay_out(&case.scene);
        let mut ours = Ours::new(&case.scene);
        for say in &case.asks {
            let events = shown(&mut server, &mut ours, say);
            note(&case, say, &events);
        }
    });
}

/// Whoever stands beside the one who looks was "Immediately to the north", and no line had an end.
#[test]
fn whoever_is_here_is_in_no_direction() {
    let mut scene = scene(vec![
        somebody("Alia"),
        Character {
            words: "guard".into(),
            ..somebody("a guard")
        },
        Character {
            words: "captain".into(),
            room: Some(1),
            ..somebody("a captain")
        },
    ]);
    let exit = |to, way| Room {
        exits: vec![(
            way,
            Exit {
                to,
                ..Exit::default()
            },
        )],
        ..Room::default()
    };
    scene.land.rooms = vec![exit(2, Direction::East), exit(1, Direction::West)];
    let mut server = Server::new(program());
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    for (whom, text) in [
        ("guard", "Right here, you spot a guard.\n\r"),
        (
            "captain",
            "Immediately to the east, you spot a captain.\n\r",
        ),
    ] {
        let events = shown(&mut server, &mut ours, &does(0, "farlook", whom));
        assert_eq!(events, [Event::Read(0, text.into())]);
    }
}
