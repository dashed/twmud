//! What comes back to somebody with every hour, in `game::recovery` and in the server's periodic.c
//! and limits.c, through `drive/recovery.c`.

use std::path::Path;
use std::sync::OnceLock;

use conformance::commands::hex;
use conformance::compile::{self, Build};
use conformance::land::{self, Character, Land, Room, Vitals};
use conformance::movement::flag::{ACT_ISNPC, PLR_STEALTH};
use conformance::places::Place;
use conformance::recovery::{Ours, Scene, Server, Shield, Storm, Thing};
use conformance::telling;
use conformance::world::{NOW, Seeded};
use ephyra::{Gen, Source};
use game::calendar::SECONDS_IN_A_YEAR;
use game::calendar::hour::Disaster;
use game::calendar::weather::Sky;
use game::decay::How;
use game::random::Random;
use game::world::flags::{AffectFlags, MonsterFlags, RoomFlags};

use crate::shapes::{some_in_another_body, waits};
use crate::{cover, reaches};

fn program() -> &'static Path {
    static DRIVER: OnceLock<&Path> = OnceLock::new();
    let build = || Box::leak(compile::driver("recovery", Build::Normal).into_boxed_path());
    DRIVER.get_or_init(|| build())
}

// ---- An hour for all ----------------------------------------------------------------------------

/// Mostly what items give and take, and sometimes what only a damaged save has.
fn more(g: &mut Source) -> i16 {
    match g.int(0..=9) {
        0 => *g.pick(&[i16::MIN, i16::MAX]),
        1..=2 => g.int(-1_000..=-300),
        _ => g.int(-120..=100),
    }
}

fn left(g: &mut Source) -> i16 {
    match g.int(0..=19) {
        0 => *g.pick(&[i16::MIN, i16::MAX - 3]),
        1..=2 => g.int(-900..=0),
        _ => g.int(-5..=300),
    }
}

fn some_vitals(g: &mut Source, is_monster: bool) -> Vitals {
    // A damaged save may have anything here.
    let condition = |g: &mut Source| match is_monster {
        true => -1,
        false => *g.pick(&[-1, 0, 1, 1, 2, 3, 24, -2, 100, -128]),
    };
    // Items can take more than somebody has.
    let most_hit_points = match g.int(0..=7) {
        0 => g.int(-40..=0),
        _ => g.int(1..=60),
    };
    let years = i64::from(g.int(-2..=120));
    let birth = NOW.0 - years * SECONDS_IN_A_YEAR;
    Vitals {
        hit_points: match g.int(0..=3) {
            0 => g.int(-10..=1),
            1 => most_hit_points.max(1) + g.int(-3..=3),
            _ => g.int(1..=most_hit_points.max(1)),
        },
        most_hit_points,
        mana: left(g),
        more_mana: more(g),
        movement: left(g),
        more_movement: more(g),
        drunk: condition(g),
        full: condition(g),
        quenched: condition(g),
        birth: match is_monster {
            true => birth,
            false => birth - g.int(0..=SECONDS_IN_A_YEAR - 1),
        },
        // Less than anybody can have, and more than any race.
        constitution: g.int(-1..=25),
        race: g.int(0..=4),
        meditation: if is_monster {
            0
        } else {
            *g.pick(&[0, 50, 100])
        },
    }
}

fn some_character(g: &mut Source, n: usize, rooms: usize) -> Character {
    let some = |g: &mut Source, flags: &[u64], often: f64| {
        let picked = flags.iter().filter(|_| g.bool_with(often));
        picked.fold(0, |all, flag| all | flag.cast_signed())
    };
    let shape = *g.pick(&[0, MonsterFlags::ISNPC.0]);
    let more = [MonsterFlags::IT, MonsterFlags::STEED, MonsterFlags::SHIFTER];
    let affects = [
        AffectFlags::POISON,
        AffectFlags::CHARM,
        AffectFlags::GROUP,
        AffectFlags::REGENERATE,
        AffectFlags::MEDITATE,
        AffectFlags::BLIND,
    ];
    Character {
        room: Some(g.int(0..=rooms - 1)),
        words: format!("name{n}").as_str().into(),
        name: format!("Name{n}").as_str().into(),
        body: shape.cast_signed() | some(g, &more.map(|flag| flag.0), 0.1),
        flags: if g.bool_with(0.25) { PLR_STEALTH } else { 0 },
        affected: some(g, &affects.map(|flag| flag.0), 0.2),
        trust: *g.pick(&[0, 0, 0, 3, 4, 6]),
        classes: match g.int(0..=3) {
            // No monster comes with one.
            _ if shape != 0 => 0,
            0 => 0,
            1 => g.int(0..=(1 << 11) - 1),
            _ => 1 << g.int(0..=10),
        },
        level: g.int(0..=60),
        // Every one that has a name, and one that has none. More stand than anything else.
        position: *g.pick(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 8, 8, 8, 8, 8]),
        sex: g.int(0..=2),
        vitals: Some(some_vitals(g, shape != 0)),
        ..Character::default()
    }
    .possible()
}

fn some_scene(g: &mut Source) -> Scene {
    let rooms: usize = *g.pick(&[1, 2, 2, 3, 3]);
    let mut characters: Vec<_> = (0..g.int(1..=5))
        .map(|n| some_character(g, n, rooms))
        .collect();
    // Whoever has a shape waits in one room more.
    some_in_another_body(g, &mut characters, 0.6, Some(rooms));
    let count = characters.len();
    let acts: Vec<usize> = (0..count).filter(|who| !waits(&characters, *who)).collect();
    let rooms = rooms + usize::from(acts.len() < count);
    // Nobody follows somebody who came later, so that there is no circle.
    let follows = acts.iter().skip(1).copied();
    let follows: Vec<_> = follows.filter(|_| g.bool_with(0.7)).collect();
    let before = |who: usize| acts.iter().filter(move |other| **other < who).copied();
    let follows = follows
        .into_iter()
        .map(|who| (who, *g.pick(&before(who).collect::<Vec<_>>())));
    let follows: Vec<_> = follows.collect();
    for (who, _) in &follows {
        if g.bool() {
            characters[*who].affected |= AffectFlags::CHARM.0.cast_signed();
        }
    }
    let mut taken = Vec::new();
    let items: Vec<_> = (0..g.int(0..=6))
        .map(|n| {
            let who = *g.pick(&acts);
            let slot = if g.bool() { 0 } else { g.int(1..=5) };
            let place = match g.int(0..=9) {
                0 => Place::Room(g.int(0..=rooms - 1)),
                1..=3 => Place::Carried(who),
                4..=6 if n > 0 => Place::Inside(g.int(0..=n - 1)),
                _ if taken.contains(&(who, slot)) => Place::Carried(who),
                _ => {
                    taken.push((who, slot));
                    Place::Worn(who, slot)
                }
            };
            land::Thing {
                place,
                words: "thing".into(),
                name: "a thing".into(),
                ..land::Thing::default()
            }
        })
        .collect();
    let things = items.iter().map(|_| Thing {
        // A light, or a corpse in the shape of a container.
        kind: *g.pick(&[1, 1, 15]),
        timer: g.int(-1..=5),
        light: g.int(-1..=3),
        decays: None,
    });
    let things = things.collect();
    let is_monster = |who: &usize| characters[*who].body & ACT_ISNPC != 0;
    let connections = acts.iter().copied();
    let connections = connections.filter(|who| !is_monster(who) || g.bool_with(0.5));
    let connections = connections.map(Some).collect();
    let zone = |g: &mut Source, room: usize| if g.bool_with(0.8) { room as u16 % 2 } else { 0 };
    let lies = (0..rooms).map(|room| (zone(g, room), g.int(-1..=12)));
    let lies = lies.collect();
    let rooms = (0..rooms).map(|_| Room {
        flags: if g.bool() { RoomFlags::INDOORS.0 } else { 0 },
        night: g.bool_with(0.1),
        ..Room::default()
    });
    Scene {
        listeners: telling::Scene {
            land: Land {
                rooms: rooms.collect(),
                characters,
                items,
                ..Land::default()
            },
            connections,
            ..telling::Scene::default()
        },
        lies,
        things,
        follows,
        shields: Vec::new(),
        seed: g.int(0..=i64::from(u32::MAX)).cast_unsigned(),
    }
}

/// The morgue is room 3032 (`game::decay`).
const BEFORE: i64 = 3000;
const MORGUE: usize = 31;

/// The main calendar comparison finds the first draw that strikes in the C++ server.
/// Start on that draw after the god orders it. The last body to come in is reached first.
pub(super) fn when_struck(what: Disaster, hour: i64, drawn: i64) {
    use Disaster::*;
    let seed = (0..100_000)
        .find(|&seed| {
            let mut random = Seeded::new(seed);
            random.number(1, 1000);
            i64::from(random.number(1, 1000)) == drawn + 1
        })
        .unwrap();
    let mut server = Server::new(program());
    let mut cases = vec![
        Exposed, Young, YoungGod, Writer, God, Gone, Indoors, Nowhere, Borrowed,
    ];
    match what {
        Earthquake | Volcano | LightningStorm => cases.push(Frail),
        Tornado => cases.extend([IntoATrap, Shut]),
        DarkCloud => {}
    }
    for case in cases {
        let scene = caught(seed, case);
        server.lay_out(&scene);
        // All three bodies, the hour and the cost of the wind. No search if there is no way in.
        let limit = if case == Shut { 5 } else { 0 };
        let theirs = server.disaster(what, hour, limit);
        let mut ours = Ours::new(&scene);
        assert_eq!(ours.disaster(what, hour), theirs, "{what:?} {case:?}");
        let at = |text: &str| theirs.iter().position(|line| line == text);
        let struck = matches!(case, Exposed | Writer | Borrowed | Frail | IntoATrap | Shut);
        assert_eq!(at("drawn 4").is_none(), struck);
        assert_eq!(at("dies 2").is_some(), case == Frail);
        assert!(at("morgue 2").is_none());
        assert_eq!(
            at("look 2 1").is_some(),
            struck && what == Tornado && case != Shut
        );
        assert_eq!(at("trap 2 1").is_some(), case == IntoATrap);
        if case == IntoATrap {
            assert!(at("look 2 1").unwrap() < at("trap 2 1").unwrap());
        }
        if case == Shut {
            assert!(at("drawn 5").is_some() && at("room 2 0").is_some());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Caught {
    Exposed,
    Young,
    YoungGod,
    Writer,
    God,
    Gone,
    Indoors,
    Nowhere,
    Borrowed,
    Frail,
    IntoATrap,
    Shut,
}
use Caught::*;

/// Two bystanders, one in each room. Only the second room admits a traveller and the
/// first bars leaving by magic. Being in sector Inside alone gives no shelter.
fn caught(seed: u64, case: Caught) -> Scene {
    let witness = |name: &str, room| Character {
        room: Some(room),
        words: name.into(),
        name: name.into(),
        trust: 9,
        classes: 4,
        level: 16,
        position: 8,
        vitals: Some(Vitals {
            hit_points: 500,
            most_hit_points: 500,
            mana: -32_760,
            more_mana: 0,
            movement: -32_760,
            more_movement: 0,
            drunk: 0,
            full: 24,
            quenched: 24,
            birth: NOW.0 - 20 * SECONDS_IN_A_YEAR,
            constitution: 11,
            race: 1,
            meditation: 0,
        }),
        ..Character::default()
    };
    let mut target = witness("mira", 0);
    if !matches!(case, God | YoungGod) {
        target.trust = 0;
    }
    if matches!(case, Young | YoungGod) {
        target.level = 15;
    }
    let vitals = target.vitals.as_mut().unwrap();
    if case == Frail {
        vitals.hit_points = -1;
    }
    if case == Exposed {
        vitals.mana = 70;
        vitals.movement = 90;
    }
    if case == Borrowed {
        (vitals.drunk, vitals.full, vitals.quenched) = (-1, -1, -1);
        target.body = ACT_ISNPC;
        target.classes = 0;
        target.shape_of = Some(0);
    }
    if case == Writer {
        // A position that needs correcting, also after a cloud or a wind.
        target.position = 3;
    }
    if case == Nowhere {
        target.room = None;
    }
    let mut origin = RoomFlags::NO_TRAVEL_IN.with(RoomFlags::NO_TRAVEL_OUT);
    if case == Indoors {
        origin = origin.with(RoomFlags::INDOORS);
    }
    let there = match case {
        Shut => RoomFlags::NO_TRAVEL_IN,
        IntoATrap => RoomFlags::DEATH,
        _ => RoomFlags::default(),
    };
    let rooms = [origin, there].map(|flags| Room {
        flags: flags.0,
        ..Room::default()
    });
    let plays = |&n: &usize| !(n == 2 && case == Gone || n == 0 && case == Borrowed);
    Scene {
        listeners: telling::Scene {
            land: Land {
                // Both servers have the same last room number. The spare rooms in
                // the miniature world bar travel in, like holes in the other one.
                rooms_before: 3032,
                rooms: rooms.into(),
                characters: vec![witness("kato", 0), witness("nia", 1), target],
                ..Land::default()
            },
            connections: (0..3).filter(plays).map(Some).collect(),
            writing: if case == Writer { vec![2] } else { vec![] },
            ..telling::Scene::default()
        },
        lies: vec![(0, 0), (0, 0)],
        seed,
        ..Scene::default()
    }
}

/// The same with things that will be gone in some hours.
fn some_remains(g: &mut Source) -> Scene {
    let mut scene = some_scene(g);
    let land = &mut scene.listeners.land;
    if g.bool_with(0.3) {
        land.rooms_before = BEFORE;
        land.rooms.resize(MORGUE + 1, Room::default());
        scene.lies.resize(MORGUE + 1, (0, 0));
        for who in 0..land.characters.len() {
            if g.bool() && !waits(&land.characters, who) {
                land.characters[who].room = Some(MORGUE);
            }
        }
        for thing in &mut land.items {
            if g.bool() && !matches!(thing.place, Place::Inside(_)) {
                thing.place = Place::Room(MORGUE);
            }
        }
    }
    for (item, thing) in scene.things.iter_mut().enumerate() {
        let is_around = |other: &land::Thing| other.place == Place::Inside(item);
        // The server ends itself when something is gone that somebody wears with things in it.
        let is_worn = matches!(land.items[item].place, Place::Worn(..));
        if g.bool_with(0.7) && !(is_worn && land.items.iter().any(is_around)) {
            thing.timer = g.int(-1..=6);
            thing.decays =
                Some(*g.pick(&[How::Rots, How::RotsAsPlayer, How::FallsApart, How::Fades]));
        }
    }
    scene
}

/// What the hours of a scene have to come to in some of the cases.
const SEEN: [(&str, &str); 9] = [
    ("idles", ""),
    ("read", "You are hungry."),
    ("read", "You are thirsty."),
    ("read", "You are now sober."),
    ("read", "Being in your natural environment"),
    ("read", "You no longer follow"),
    ("read", "You stop following"),
    ("read", "no longer follows you!"),
    ("read", "stops following"),
];

/// Storms of all kinds: most of them strike, some only thunder, and some do nothing.
fn some_storm(g: &mut Source) -> Storm {
    /// So often is a storm of each kind known.
    const KNOWN: usize = 50;
    static SEEDS: OnceLock<[Vec<u64>; 3]> = OnceLock::new();
    let seeds = SEEDS.get_or_init(|| {
        let mut seeds = [const { Vec::new() }; 3];
        for seed in 0.. {
            let mut random = Seeded::new(seed);
            let passes = (0..2).take_while(|_| random.number(0, 1000) >= 990).count();
            if seeds[passes].len() < KNOWN {
                seeds[passes].push(seed);
            }
            if seeds[2].len() == KNOWN {
                break;
            }
        }
        seeds
    });
    let kind = *g.pick(&[0, 1, 2, 2, 2, 2, 2, 2, 2, 2]);
    Storm {
        seed: *g.pick(&seeds[kind]),
        sky: match g.int(0..=20) {
            0 => Sky::Cloudless,
            1 => Sky::Cloudy,
            2 => Sky::Raining,
            _ => Sky::Lightning,
        },
        peace: g.bool_with(0.8),
    }
}

fn some_storms(g: &mut Source) -> (Scene, Vec<Storm>) {
    let mut scene = some_scene(g);
    let land = &mut scene.listeners.land;
    for room in &mut land.rooms {
        room.flags = *g.pick(&[0, 0, 0, RoomFlags::INDOORS.0, RoomFlags::PEACEFUL.0]);
    }
    // Most of them can be struck, and some of those not by much.
    for who in &mut land.characters {
        if g.bool_with(0.8) {
            who.body = 0;
            who.trust = 0;
            who.level = g.int(28..=60);
            who.classes = 1 << g.int(0..=10);
        }
        if g.bool_with(0.2) {
            who.affected |= AffectFlags::SANCTUARY.0.cast_signed();
        }
    }
    let shields = [
        Shield::None,
        Shield::None,
        Shield::Resists,
        Shield::IsImmune,
    ];
    scene.shields = land.characters.iter().map(|_| *g.pick(&shields)).collect();
    let storms = (0..g.int(1..=4)).map(|_| some_storm(g)).collect();
    (scene, storms)
}

const STRIKES: [(&str, &str); 7] = [
    ("read", "You hear the clap of distant thunder."),
    ("read", "lightning bolt hits you."),
    ("read", "That Really did HURT!"),
    ("read", "*BOOM*"),
    ("dies", ""),
    ("read", "You are dead!  Sorry..."),
    ("read", "was just electrocuted to death"),
];

#[test]
fn lightning_strikes_the_same_people() {
    let mut server = Server::new(program());
    reaches(
        &STRIKES.map(|(_, words)| words),
        1_000,
        some_storms,
        |(scene, storms)| {
            server.lay_out(&scene);
            let mut ours = Ours::new(&scene);
            let mut said = Vec::new();
            for storm in storms {
                let theirs = server.storm(storm);
                assert_eq!(ours.storm(storm), theirs, "{storm:?}");
                said.extend(theirs);
            }
            note(&said, STRIKES);
        },
    );
}

/// Notes which of these kinds of lines there are, with these words.
fn note<const N: usize>(said: &[String], seen: [(&'static str, &'static str); N]) {
    for (kind, words) in seen {
        let hex = hex(words.as_bytes());
        let hex = if kind == "read" { &hex } else { words };
        let has = |line: &String| line.starts_with(kind) && line.contains(hex);
        cover(said.iter().any(has), words);
    }
}

const ENDS: [(&str, &str); 7] = [
    ("item", "gone"),
    ("read", "dissolves."),
    ("read", "falls apart in your hands."),
    ("read", "falls apart."),
    ("read", "begins to fade."),
    ("read", "fades away in your hands."),
    ("read", "fades away."),
];

#[test]
fn an_hour_does_the_same_to_everybody() {
    three_hours_are_the_same(Server::new(program()), SEEN, some_scene);
}

/// Items can take more mana than a druid has. Then an hour in the wild gives back a quarter of less than
/// nothing, and that is nothing (patch 0195).
#[test]
fn a_druid_with_less_than_nothing_loses_no_more() {
    const FIELD: i8 = 2;
    let druid = Character {
        room: Some(0),
        words: "ann".into(),
        name: "Ann".into(),
        classes: 1 << 5,
        level: 50,
        position: 8,
        vitals: Some(Vitals {
            hit_points: 10,
            most_hit_points: 10,
            mana: -150,
            more_mana: -500,
            movement: 0,
            more_movement: 0,
            drunk: 0,
            full: 24,
            quenched: 24,
            birth: NOW.0 - 20 * SECONDS_IN_A_YEAR,
            constitution: 11,
            race: 1,
            meditation: 0,
        }),
        ..Character::default()
    };
    let scene = Scene {
        listeners: telling::Scene {
            land: Land {
                rooms: vec![Room::default()],
                characters: vec![druid],
                ..Land::default()
            },
            ..telling::Scene::default()
        },
        lies: vec![(0, FIELD)],
        ..Scene::default()
    };
    let mut server = Server::new(program());
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    for _ in 0..3 {
        let lines = ours.hour();
        assert_eq!(server.hour(), lines);
        let line = lines.iter().find(|line| line.starts_with("character 0 "));
        let has = line.unwrap().split(' ').nth(3);
        assert_eq!(has, Some("-150"));
    }
}

#[test]
fn what_decays_is_gone_as_soon_as_in_the_original() {
    let mut server = Server::new(program());
    // Both corpses dissolve. Only a player's corpse in the morgue takes its contents with it.
    for (how, room, stays) in [
        (How::Rots, MORGUE, true),
        (How::RotsAsPlayer, MORGUE, false),
        (How::RotsAsPlayer, 0, true),
    ] {
        let mut scene = Scene::default();
        scene.lies.resize(MORGUE + 1, (0, 0));
        let land = &mut scene.listeners.land;
        land.rooms_before = BEFORE;
        land.rooms.resize(MORGUE + 1, Room::default());
        let item = |place| land::Thing {
            place,
            words: "thing".into(),
            name: "a thing".into(),
            ..land::Thing::default()
        };
        land.items = vec![item(Place::Room(room)), item(Place::Inside(0))];
        let corpse = Thing {
            kind: 15,
            timer: 1,
            light: 0,
            decays: Some(how),
        };
        scene.things = vec![
            corpse,
            Thing {
                decays: None,
                ..corpse
            },
        ];
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        let seen = server.hour();
        assert_eq!(ours.hour(), seen, "{how:?} in {room}");
        assert!(seen.iter().any(|line| line == "item 0 gone"));
        let inside = seen
            .iter()
            .find(|line| line.starts_with("item 1 "))
            .unwrap();
        if stays {
            assert!(inside.ends_with(&format!(" room {room}")), "{inside}");
        } else {
            assert_eq!(inside, "item 1 gone");
        }
    }
    three_hours_are_the_same(server, ENDS, some_remains);
}

/// `seen` is what kinds of lines have to say in some of the cases.
fn three_hours_are_the_same<const N: usize>(
    mut server: Server,
    seen: [(&'static str, &'static str); N],
    scenes: impl Gen<Value = Scene> + 'static,
) {
    reaches(&seen.map(|(_, words)| words), 1_000, scenes, |scene| {
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        let mut said = Vec::new();
        for hour in 0..3 {
            let theirs = server.hour();
            assert_eq!(ours.hour(), theirs, "hour {hour}");
            said.extend(theirs);
        }
        note(&said, seen);
    });
}
