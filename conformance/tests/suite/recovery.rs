//! What comes back to somebody with every hour, in `game::recovery` and in the server's periodic.c
//! and limits.c, through `drive/recovery.c`.

use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use conformance::commands::hex;
use conformance::compile::{self, Build};
use conformance::drive::Program;
use conformance::land::{self, Character, Land, Room, Vitals};
use conformance::movement::flag::{ACT_ISNPC, PLR_STEALTH};
use conformance::places::Place;
use conformance::playable::{PASSWORD, name, now, plain_character};
use conformance::recovery::{Ours, Scene, Server, Shield, Storm, Thing};
use conformance::save::Save;
use conformance::server::World;
use conformance::telling;
use conformance::world::{NOW, Seeded};
use ephyra::{Gen, Source};
use game::calendar::SECONDS_IN_A_YEAR;
use game::calendar::weather::Sky;
use game::class::{Class, ClassSet, Classes, Levels};
use game::decay::How;
use game::random::Random;
use game::recovery::amounts::Body;
use game::world::code::{Coded, Sector};
use game::world::flags::{AffectFlags, MonsterFlags, RoomFlags};

use rules::position::Position;

use crate::shapes::{some_in_another_body, waits};
use crate::{cover, reaches};

fn program() -> &'static Path {
    static DRIVER: OnceLock<&Path> = OnceLock::new();
    let build = || Box::leak(compile::driver("recovery", Build::Normal).into_boxed_path());
    DRIVER.get_or_init(|| build())
}

/// The same numbers for both, and the same random numbers.
struct Both {
    driver: Program,
    random: Seeded,
}

impl Both {
    fn new(seed: u64) -> Both {
        let mut driver = Program::new(program());
        driver.tell(&format!("seed {seed}"));
        let random = Seeded::new(seed);
        Both { driver, random }
    }

    #[track_caller]
    fn compare(&mut self, body: &Body) {
        let numbers = [
            i64::from(!body.is_player),
            body.flags.0 as i64,
            body.affected.0 as i64,
            body.position.number().into(),
            body.classes.set.0.into(),
            body.level.into(),
            body.race.into(),
            body.age.into(),
            body.constitution.into(),
            body.meditation.into(),
            if body.is_hungry { 0 } else { 7 },
            if body.is_thirsty { 0 } else { -1 },
            body.sector.number().into(),
            if body.is_outside {
                0
            } else {
                RoomFlags::INDOORS.0
            },
            body.most_hit_points.into(),
            body.more_mana.into(),
            body.more_movement.into(),
        ];
        let levels = body.classes.levels.0.map(i64::from);
        let numbers: Vec<_> = numbers.iter().chain(&levels).map(i64::to_string).collect();
        let said = self.driver.ask(&format!("body {}", numbers.join(" ")));
        // Their constitution as it counts depends on the race, and is not worked out here.
        let (constitution, theirs) = said.split_once(' ').unwrap();
        let constitution = constitution.parse().unwrap();
        let counts = Body {
            constitution,
            ..*body
        };
        let random = &mut self.random;
        let hit = counts.hit_gain(random);
        let mana = counts.mana_gain(random);
        let movement = counts.movement_gain(random);
        let ours = format!(
            "{} {} {} {} {mana} {movement} {} {}",
            counts.most_mana(),
            counts.most_hit_points(),
            counts.most_movement(),
            hit.points,
            i32::from(hit.feels_at_home),
            self.random.drawn,
        );
        assert_eq!(ours, theirs, "{body:?}");
    }
}

/// Numbers for the test itself, which the game does not see.
struct Chance(Seeded);

impl Chance {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        self.0.number(from, to)
    }

    fn coin(&mut self) -> bool {
        self.number(0, 1) == 1
    }

    fn body(&mut self) -> Body {
        let mut flags = MonsterFlags::default();
        for flag in [
            MonsterFlags::IT,
            MonsterFlags::STEED,
            MonsterFlags::SHIFTER,
            MonsterFlags::POLYSELF,
        ] {
            if self.number(0, 3) == 0 {
                flags = flags.with(flag);
            }
        }
        Body {
            is_player: self.coin(),
            flags,
            affected: AffectFlags::default(),
            position: Coded::from_number(self.number(0, 9) as i8),
            classes: Classes {
                set: ClassSet(self.number(0, (1 << 11) - 1) as u16),
                levels: Levels(std::array::from_fn(|_| self.number(0, 125) as u8)),
            },
            level: self.number(0, 255) as u8,
            race: self.number(0, 3) as i16,
            age: self.number(-3, 130) as i16,
            constitution: self.number(0, 25) as u8,
            meditation: self.number(0, 101) as u8,
            is_hungry: self.number(0, 7) == 0,
            is_thirsty: self.number(0, 7) == 0,
            sector: Coded::from_number(self.number(-1, 12) as i8),
            is_outside: self.coin(),
            most_hit_points: self.number(-100, 5000),
            more_mana: self.more(),
            more_movement: self.more(),
        }
    }

    /// What items give and take, and sometimes what only a damaged save has.
    fn more(&mut self) -> i16 {
        match self.number(0, 19) {
            0 => i16::MIN,
            1 => i16::MAX,
            _ => self.number(-1000, 300) as i16,
        }
    }
}

const AFFECTS: [AffectFlags; 4] = [
    AffectFlags::POISON,
    AffectFlags::CHARM,
    AffectFlags::REGENERATE,
    AffectFlags::MEDITATE,
];

/// Each class by itself, no class and several of them, in every position, in every kind of place,
/// with each effect that counts and each mixture of these. The rest is drawn.
#[test]
fn as_much_comes_back_as_in_the_original() {
    let mut both = Both::new(11);
    let mut chance = Chance(Seeded::new(12));
    let alone = Class::ALL.map(|class| Some(ClassSet(1 << class as u8)));
    for class in alone.into_iter().chain([Some(ClassSet(0)), None]) {
        for position in 0..=9 {
            for sector in -1..=12 {
                for affects in 0..1 << AFFECTS.len() {
                    let mut body = chance.body();
                    body.classes.set = class.unwrap_or(body.classes.set);
                    body.position = Coded::from_number(position);
                    body.sector = Coded::from_number(sector);
                    for (bit, flag) in AFFECTS.into_iter().enumerate() {
                        if affects >> bit & 1 != 0 {
                            body.affected = body.affected.with(flag);
                        }
                    }
                    both.compare(&body);
                }
            }
        }
    }
}

/// Every age of a player, and every level of a monster.
#[test]
fn age_and_level_count_as_in_the_original() {
    let mut both = Both::new(13);
    let mut chance = Chance(Seeded::new(14));
    for age in -5..=200 {
        for _ in 0..10 {
            let is_player = true;
            let body = chance.body();
            both.compare(&Body {
                age,
                is_player,
                ..body
            });
        }
    }
    for level in 0..=255 {
        for _ in 0..10 {
            let is_player = false;
            let body = chance.body();
            both.compare(&Body {
                level,
                is_player,
                ..body
            });
        }
    }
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
    three_hours_are_the_same(SEEN, some_scene);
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

/// Whoever rents sleeps until they come back, and every hour counts twice. Without patch 0195 that was
/// more than 32 bits hold after four and a half years, for whoever casts spells.
#[test]
fn whoever_was_away_for_years_has_all_that_they_can_have() {
    const INN: i32 = 3008;
    const FIELD: i32 = 50;
    /// `MAX_MORT`
    const HIGHEST: u8 = 125;
    const DAY: i64 = 24 * 3_600;
    const YEAR: i64 = 365 * DAY;
    let world = World::new("rested");
    let server = world.start();
    let now = i64::from(now());
    let mut n = 0;
    let mut has_all_after = |away: i64, class: Class, level: u8, room: i32, more: (i32, i16)| {
        n += 1;
        let name = name(n);
        // In the middle of a year, so that nobody gets older on the way.
        let age = away / SECONDS_IN_A_YEAR + 20;
        let who = Body {
            is_player: true,
            flags: MonsterFlags::default(),
            affected: AffectFlags::default(),
            position: Position::Standing.into(),
            classes: Classes {
                set: ClassSet(1 << class as u16),
                levels: Levels::one(class, level),
            },
            level,
            race: 1,
            age: age as i16,
            constitution: 10,
            meditation: 0,
            is_hungry: false,
            is_thirsty: false,
            sector: Sector::Inside.into(),
            is_outside: false,
            most_hit_points: more.0,
            more_mana: more.1,
            more_movement: more.1,
        };
        let mut save = plain_character(&name);
        save.class = who.classes.set.0 as i16;
        save.level[..who.classes.levels.0.len()].copy_from_slice(&who.classes.levels.0);
        save.level[who.classes.levels.0.len()..].fill(0);
        save.max_level = save.level;
        save.race = who.race;
        save.in_room = room;
        save.rent_cost = 0;
        save.logon = (now - away) as i32;
        save.birth = (now - age * SECONDS_IN_A_YEAR - SECONDS_IN_A_YEAR / 2) as i32;
        let points = &mut save.points;
        (points.mana, points.hit, points.moves) = (1, 1, 1);
        (points.max_mana, points.max_move) = (who.more_mana, who.more_movement);
        points.max_hit = who.most_hit_points;
        fs::write(world.save_path(&name), save.encode()).unwrap();
        let mut client = server.connect();
        client.log_in(&name, PASSWORD);
        client.enter_game();
        let after = Save::decode(&fs::read(world.save_path(&name)).unwrap()).unwrap();
        client.leave();
        let points = after.points;
        let most = (who.most_mana(), who.most_hit_points(), who.most_movement());
        let what = format!(
            "{class:?} {level}, away for {} days, in room {room}",
            away / DAY
        );
        assert_eq!((points.mana, points.hit, points.moves), most, "{what}");
    };
    for class in Class::ALL {
        for (years, level) in [(5, 50), (13, HIGHEST), (20, 50)] {
            has_all_after(years * YEAR, class, level, INN, (2_000, 100));
        }
    }
    // No inn is in the wild, but the sum is the same there. It is the largest that there is.
    for years in [7, 16, 20] {
        has_all_after(years * YEAR, Class::Druid, HIGHEST, FIELD, (30_000, 100));
    }
    // One who can have less than nothing, and one who can have more than there is room for.
    has_all_after(DAY, Class::Druid, 50, FIELD, (2_000, -500));
    has_all_after(DAY, Class::Mage, 50, INN, (2_000, i16::MAX));
    server.stop();
    world.delete();
}

#[test]
fn what_decays_is_gone_as_soon_as_in_the_original() {
    three_hours_are_the_same(ENDS, some_remains);
}

/// `seen` is what kinds of lines have to say in some of the cases.
fn three_hours_are_the_same<const N: usize>(
    seen: [(&'static str, &'static str); N],
    scenes: impl Gen<Value = Scene> + 'static,
) {
    let mut server = Server::new(program());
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
