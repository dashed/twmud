//! Whom a monster hunts and how it follows them, in `game` and in the server's track.c, skills.c and
//! mobact.c, through `drive/monsters.c`.

use conformance::land::{Character, Exit, Land, Room, Thing, Vitals};
use conformance::monsters::{self, Happens};
use conformance::movement::flag::{ACT_ISNPC, ACT_STAY_ZONE};
use conformance::places::Place;
use conformance::spock::{agrees, differs};
use conformance::telling::Scene;
use conformance::trails::{Goal, Ours, Server};
use ephyra::Source;
use game::hunt::Tracked;
use game::world::flags::{DoorFlags, MonsterFlags, RoomFlags};
use game::world::live::Feeling;
use game::world::live::trail::{Range, Ways};
use game::world::number::Direction;

use crate::feelings::{of_race, program};
use crate::shapes::takes_shape;
use crate::{cover, reaches, spock_test};

pub const OPEN: DoorFlags = DoorFlags(0);

/// No room has this number.
const NO_ROOM: i64 = 9_000;

pub fn some_door(g: &mut Source) -> DoorFlags {
    let closed = DoorFlags::ISDOOR.with(DoorFlags::CLOSED);
    *g.pick(&[
        OPEN,
        OPEN,
        OPEN,
        OPEN,
        DoorFlags::ISDOOR,
        closed,
        closed.with(DoorFlags::LOCKED),
        DoorFlags::LOCKED,
    ])
}

/// So many rooms without any way between them.
pub fn rooms(count: usize) -> Land {
    let room = |n| Room {
        name: format!("Room {n}").as_str().into(),
        ..Room::default()
    };
    Land {
        rooms_before: 3_000,
        rooms: (0..count).map(room).collect(),
        ..Land::default()
    }
}

/// A way out of a room, if there is none yet in this direction. None is a room that does not exist.
pub fn add(land: &mut Land, from: usize, go: Direction, to: Option<usize>, door: DoorFlags) {
    let to = to.map_or(NO_ROOM, |to| land.number_of(to));
    let exits = &mut land.rooms[from].exits;
    if exits.iter().all(|(other, _)| *other != go) {
        let exit = Exit {
            to,
            flags: door.0.into(),
            ..Exit::default()
        };
        exits.push((go, exit));
    }
}

/// Where this way leads, if it is to one of the rooms.
fn leads(land: &Land, from: usize, go: Direction) -> Option<usize> {
    let mut exits = land.rooms[from].exits.iter();
    let (_, exit) = exits.find(|(other, _)| *other == go)?;
    (0..land.rooms.len()).find(|room| land.number_of(*room) == exit.to)
}

/// A row of rooms, one behind the other, with some more ways between any of them.
pub fn some_land(g: &mut Source) -> Land {
    let count: usize = g.int(2..=12);
    let mut land = rooms(count);
    for room in 1..count {
        let go = *g.pick(&[Direction::North, Direction::East, Direction::Up]);
        let door = some_door(g);
        add(&mut land, room - 1, go, Some(room), door);
        if g.bool_with(0.9) {
            add(&mut land, room, go.opposite(), Some(room - 1), door);
        }
    }
    for _ in 0..g.int(0..=2 * count) {
        let to = g.bool_with(0.9).then(|| g.int(0..=count - 1));
        let (from, go) = (g.int(0..=count - 1), *g.pick(&Direction::ALL));
        add(&mut land, from, go, to, some_door(g));
    }
    let many_zones = g.bool_with(0.3);
    for room in &mut land.rooms {
        room.zone = if many_zones { g.int(0..=1) } else { 0 };
        if g.bool_with(0.05) {
            room.flags = RoomFlags::DEATH.0;
        }
    }
    land
}

pub fn some_way(g: &mut Source, land: &Land) -> (usize, Direction) {
    let ways = land.rooms.iter().enumerate();
    let ways = ways.flat_map(|(n, room)| room.exits.iter().map(move |(go, _)| (n, *go)));
    let ways: Vec<_> = ways.collect();
    *g.pick(&ways)
}

pub fn monster(name: &str, room: usize) -> Character {
    Character {
        room: Some(room),
        words: name.into(),
        name: name.into(),
        body: ACT_ISNPC,
        level: 1,
        position: 8,
        vitals: able_to_walk(1),
        ..Character::default()
    }
}

/// Of this race, and with movement points for the whole story.
pub fn able_to_walk(race: i16) -> Option<Vitals> {
    let is = of_race(race)?;
    Some(Vitals {
        movement: 2_000,
        ..is
    })
}

/// Something that happens to whoever follows a trail, or on it.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// They go where it says.
    Follows,
    /// They are in this room instead.
    Strays(usize),
    /// The one whom they follow goes to this room.
    Quarry(usize),
    /// The way out of this room is like that now.
    Door(usize, Direction, DoorFlags),
}

#[derive(Clone, Debug)]
struct Walk {
    land: Land,
    from: usize,
    goal: Goal,
    range: Range,
    then: Vec<Step>,
}

fn some_walk(g: &mut Source) -> Walk {
    let mut land = some_land(g);
    let rooms = land.rooms.len();
    let mut quarry = monster("a quarry", g.int(0..=rooms - 1));
    if g.bool_with(0.05) {
        quarry.body |= MonsterFlags::NOTRACK.0.cast_signed();
    }
    land.characters = vec![quarry];
    let goal = if g.bool_with(0.8) {
        Goal::Somebody(0)
    } else {
        Goal::Room(g.int(0..=rooms - 1))
    };
    let range = Range {
        ways: Ways {
            closed_doors: g.bool_with(0.7),
            other_zones: g.bool_with(0.6),
        },
        rooms: *g.pick(&[1000, 1000, 1000, 1, 2, 3, 4, 6, 8, 0, -1]),
    };
    let then = (0..g.int(1..=12)).map(|_| match g.int(0..=15) {
        0 | 1 => Step::Strays(g.int(0..=rooms - 1)),
        2..=6 => Step::Quarry(g.int(0..=rooms - 1)),
        7 => {
            let (room, go) = some_way(g, &land);
            Step::Door(room, go, some_door(g))
        }
        _ => Step::Follows,
    });
    let then = then.collect();
    Walk {
        from: g.int(0..=rooms - 1),
        land,
        goal,
        range,
        then,
    }
}

const WALKS: [&str; 6] = [
    "there is no trail",
    "the way is longer than one step",
    "the quarry leaves the trail and is found again",
    "the quarry leaves the trail and is lost",
    "they have left the trail",
    "they arrive",
];

/// The skill called track has to be learned for hunt. Each real attempt takes
/// a round, including one blocked by a lock or by the quarry already being here.
fn by_name() {
    use crate::spells::{change, in_a_field, rig, somebody};
    use conformance::spells::{Door, Event, Place};
    use game::class::Class;
    use game::skills::Skill;
    use game::world::number::ItemNumber;

    let mut server = rig();
    let mut ranger = somebody();
    ranger.is_also(Class::Ranger, 5);
    ranger.knows.push((Skill::Track, 50));
    let mut quarry = somebody();
    quarry.is_also(Class::Thief, 10);
    quarry.place = Place::Far;
    let mut scene = in_a_field(vec![ranger, quarry, somebody()]);
    let door = Door {
        from: Place::Here,
        way: Direction::East,
        to: Place::Near.room(),
        names: "door",
        flags: DoorFlags::ISDOOR.with(DoorFlags::CLOSED),
        key: ItemNumber(-1),
    };
    scene.doors = vec![
        door,
        Door {
            from: Place::Near,
            to: Place::Far.room(),
            way: Direction::South,
            ..door
        },
    ];
    let none = "unable to find traces";
    let [found, lost] = scene.loses_trail(&mut server, "hunt person1", 1, "hunt person2");
    assert!(found.read_by(0).contains("to the east"));
    assert!(lost.read_by(0).contains(none));
    assert_eq!([found.people[0].waits, lost.people[0].waits], [12, 12]);

    let mut compare = |scene: &conformance::spells::Scene, line, wait, says: &str| {
        let (seen, _) = scene.server_reads(&mut server, line, 0);
        assert!(
            seen.events
                .iter()
                .any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains(says))),
            "{line}"
        );
        if line == "track nobody" {
            assert!(seen.events.iter().any(|event| matches!(event, Event::Reads { who:2,text } if text.contains("kneels upon one knee"))));
        }
        assert_eq!(seen.people[0].waits, wait, "{line}");
        assert_eq!(scene.ours_reads(line, 0), seen, "{line}");
    };
    compare(&scene, "hunt person1 again", 0, none);
    compare(&scene, "hunt 2.person1", 0, none);
    compare(&scene, "hunt 1.person1", 12, none);
    scene.doors[0].flags = door.flags.with(DoorFlags::LOCKED);
    compare(&scene, "hunt person1", 12, none);
    scene.doors[0] = door;
    scene.flags = RoomFlags::DARK;
    compare(&scene, "hunt person1", 12, "to the east");
    scene.is_dark = true;
    compare(&scene, "hunt person1", 0, "too dark");
    scene.is_dark = false;
    scene.people[0].classes = Default::default();
    scene.people[0].is_also(Class::Bard, 7);
    compare(&scene, "hunt person1", 12, none);
    scene.people[1].place = Place::Near;
    compare(&scene, "hunt person1", 12, "to the east");

    // Track needs no training. Even without any range it sees an adjacent room.
    let mut warrior = somebody();
    warrior.is_also(Class::Warrior, 30);
    scene.people[0] = warrior;
    scene.flags = RoomFlags::default();
    compare(&scene, "hunt person1", 0, "lack the training");
    compare(&scene, "track nobody", 0, none);
    compare(&scene, "track person1", 7, "to the east");
    scene.people[1].place = Place::Far;
    scene.people[0].knows.push((Skill::Track, 1));
    compare(&scene, "track person1", 7, none);
    scene.people[0].is_also(Class::Warrior, 31);
    compare(&scene, "track person1", 7, "to the east");
    scene.people[0].is_also(Class::Warrior, 30);
    scene.people[0].knows.clear();
    for spell in [Skill::MajorTrack, Skill::MinorTrack] {
        scene.people[0].under = vec![(spell, 3, change(0, 0, 0))];
        compare(&scene, "track person1", 7, "to the east");
    }
    scene.flags = RoomFlags::DARK;
    scene.is_dark = true;
    compare(&scene, "track person1", 0, "much too dark");
}

#[test]
fn a_trail_leads_the_same_way() {
    by_name();
    let mut server = Server::new(program());
    reaches(&WALKS, 1_000, some_walk, |walk| {
        let land = &walk.land;
        server.lay_out(land);
        let mut ours = Ours::new(land);
        let trail = server.trail(walk.from, walk.goal, walk.range);
        assert_eq!(ours.trail(walk.from, walk.goal, walk.range), trail);
        cover(trail == "none", WALKS[0]);
        if trail == "none" {
            return;
        }
        let numbers = trail.split(' ').map(|n| n.parse().unwrap());
        let numbers: Vec<usize> = numbers.collect();
        cover(numbers.len() > 5, WALKS[1]);
        let on_the_trail: Vec<_> = numbers[1..].iter().step_by(2).copied().collect();
        let mut here = walk.from;
        let mut there = match walk.goal {
            Goal::Somebody(who) => land.characters[who].room.unwrap(),
            Goal::Room(room) => room,
        };
        for happens in &walk.then {
            match *happens {
                Step::Follows => {
                    let go = server.next(here);
                    assert_eq!(ours.next(here), go, "from {here}");
                    let strayed = !on_the_trail.contains(&there);
                    cover(strayed && go.is_some(), WALKS[2]);
                    cover(strayed && go.is_none(), WALKS[3]);
                    let left = !strayed && here != there && go.is_none();
                    cover(left, WALKS[4]);
                    let Some(go) = go else {
                        cover(here == there, WALKS[5]);
                        return;
                    };
                    // Behind the end of a trail to a room there may be nothing.
                    here = leads(land, here, go).unwrap_or(here);
                }
                Step::Strays(room) => here = room,
                Step::Quarry(room) => {
                    server.moves(0, room);
                    ours.moves(0, room);
                    if matches!(walk.goal, Goal::Somebody(_)) {
                        there = room;
                    }
                }
                Step::Door(room, go, door) => {
                    server.shut(room, go, door);
                    ours.shut(room, go, door);
                }
            }
        }
    });
}

/// What both servers say after each step, which is the same. Nothing happens to or by somebody who has
/// died on the way.
fn both(server: &mut monsters::Server, scene: &Scene, story: &[Happens]) -> Vec<Vec<String>> {
    server.lay_out(scene);
    let mut ours = monsters::Ours::new(scene);
    let step = |what: &Happens| {
        if what.people().into_iter().all(|who| ours.is_there(who)) {
            server.happens(scene, *what);
            server.over();
            ours.happens(*what);
        }
        let (theirs, ours) = (server.hunters(), ours.hunters());
        assert_eq!(theirs, ours, "{what:?}");
        ours
    };
    story.iter().map(step).collect()
}

/// The line about number 0 after each step.
fn hunter(land: Land, story: &[Happens]) -> Vec<String> {
    let scene = Scene {
        land,
        ..Scene::default()
    };
    let mut server = monsters::Server::new(program());
    let lines = both(&mut server, &scene, story);
    lines.into_iter().map(|lines| lines[0].clone()).collect()
}

/// So many rooms, one north of the other. Behind the last is a way that leads nowhere.
fn row(count: usize) -> Land {
    let mut land = rooms(count);
    for room in 1..count {
        add(&mut land, room - 1, Direction::North, Some(room), OPEN);
        add(&mut land, room, Direction::South, Some(room - 1), OPEN);
    }
    add(&mut land, count - 1, Direction::North, None, OPEN);
    land
}

/// The rooms of the generated stories are too few for this.
#[test]
fn a_hunter_looks_farther_for_whom_it_hates() {
    let mut server = monsters::Server::new(program());
    for (apart, hates) in [0, 40, 50, 60, 100]
        .into_iter()
        .flat_map(|apart| [(apart, false), (apart, true)])
    {
        // Hunter number n looks for whoever is n rooms before or behind the farthest one.
        let range = usize::max(50, if hates { 2 * apart } else { apart });
        let places = range - 3..=range + 3;
        let all = places.clone().count();
        let mut land = row(range + 5);
        land.characters = vec![monster("a wolf", 0); all];
        land.characters.extend(places.map(|room| Character {
            alignment: apart as i64,
            ..monster("a hare", room)
        }));
        let scene = Scene {
            land,
            ..Scene::default()
        };
        let mut story = Vec::new();
        for who in 0..all {
            if hates {
                story.push(Happens::Feels(who, Feeling::Hate, all + who));
            }
            story.push(Happens::Hunts(who, all + who));
        }
        let lines = both(&mut server, &scene, &story).pop().unwrap();
        let hunt = lines[..all].iter().filter(|line| line.contains(" hunts "));
        assert_eq!(hunt.count(), 4, "{apart} {hates}: {lines:?}");
    }
}

/// Before patch 0180 the number of turns went below 0, and the hunt was over before the first one.
#[test]
fn whoever_cares_for_neither_good_nor_evil_is_patient() {
    let mut land = row(3);
    land.characters = vec![monster("a wolf", 0), monster("a hare", 2)];
    (land.characters[0].level, land.characters[0].alignment) = (40, 1);
    let story = [Happens::Hunts(0, 1), Happens::Turn(0)];
    let lines = hunter(land, &story);
    assert!(lines[0].contains(" for 32767 "), "{}", lines[0]);
    assert!(lines[1].starts_with("0 in 1 "), "{}", lines[1]);
}

/// Before patch 0180 the server stopped: it looked for the zone of a room that is not there.
#[test]
fn a_way_that_leads_nowhere_ends_a_hunt() {
    let mut land = row(3);
    land.characters = vec![monster("a wolf", 0), monster("a hare", 2)];
    land.characters[0].body |= ACT_STAY_ZONE;
    land.characters[0].level = 10;
    let story = [
        Happens::Hunts(0, 1),
        Happens::Turn(0),
        // Past the wolf, back to where it comes from.
        Happens::Moves(1, 0),
        Happens::Turn(0),
        Happens::Turn(0),
    ];
    let lines = hunter(land, &story);
    assert!(lines[4].starts_with("0 in 2 "), "{}", lines[4]);
}

/// No trail leads through a room that kills, but whoever does not find anybody at its end goes on as
/// they came.
#[test]
fn behind_the_end_of_a_trail_a_hunter_may_die() {
    let mut land = row(4);
    land.rooms[3].flags = RoomFlags::DEATH.0;
    land.characters = vec![monster("a wolf", 0), monster("a hare", 2)];
    land.characters[0].level = 10;
    let scene = Scene {
        land,
        ..Scene::default()
    };
    let story = [
        Happens::Hunts(0, 1),
        Happens::Turn(0),
        // Past the wolf, back to where it comes from.
        Happens::Moves(1, 0),
        Happens::Turn(0),
        Happens::Turn(0),
    ];
    let lines = both(&mut monsters::Server::new(program()), &scene, &story);
    let died: Vec<_> = (lines.iter())
        .map(|lines| lines.contains(&"died 0 -1".into()))
        .collect();
    assert_eq!(died, [false, false, false, false, true]);
}

#[test]
fn who_is_humanoid_is_as_in_the_server() {
    // Of each race a player, a monster, and a monster whose shape the player has taken.
    let all = (-1..=62).flat_map(|race| [0, ACT_ISNPC, ACT_ISNPC].map(|body| (race, body)));
    let characters = all.map(|(race, body)| Character {
        vitals: able_to_walk(race),
        body,
        classes: i64::from(body == 0),
        ..monster("somebody", 0)
    });
    let mut characters: Vec<_> = characters.collect();
    for own in (0..characters.len()).step_by(3) {
        takes_shape(&mut characters, own, own + 2, None);
    }
    let scene = Scene {
        land: Land {
            characters,
            ..rooms(1)
        },
        ..Scene::default()
    };
    let mut server = monsters::Server::new(program());
    server.lay_out(&scene);
    let ours = monsters::Ours::new(&scene);
    for (n, is) in scene.land.characters.iter().enumerate() {
        let theirs = server.is_humanoid(n);
        assert_eq!(ours.is_humanoid(n), theirs, "{is:?}");
    }
}

/// Up to three monsters that hunt, and behind them up to three others whom they hunt.
#[derive(Clone, Debug)]
struct Hunt {
    scene: Scene,
    story: Vec<Happens>,
}

const RACES: [i16; 6] = [0, 11, 24, 23, 25, 7];

fn some_hunter(g: &mut Source, name: &str, room: usize) -> Character {
    let stays = g.bool_with(0.3);
    Character {
        body: ACT_ISNPC | if stays { ACT_STAY_ZONE } else { 0 },
        level: g.int(1..=75),
        alignment: *g.pick(&[1000, -1000, 1000, 350, -100, 20, 3, -1, 0]),
        vitals: able_to_walk(*g.pick(&RACES)),
        ..monster(name, room)
    }
}

fn some_quarry(g: &mut Source, name: &str, room: usize) -> Character {
    let is_monster = g.bool_with(0.4);
    Character {
        body: match is_monster {
            true if g.bool_with(0.1) => ACT_ISNPC | MonsterFlags::NOTRACK.0.cast_signed(),
            true => ACT_ISNPC,
            false => 0,
        },
        classes: i64::from(!is_monster),
        trust: if !is_monster && g.bool_with(0.3) {
            5
        } else {
            0
        },
        alignment: *g.pick(&[1000, -1000, 0]),
        ..monster(name, room)
    }
}

fn some_hunt(g: &mut Source) -> Hunt {
    let mut land = some_land(g);
    let last = land.rooms.len() - 1;
    for room in &mut land.rooms {
        if g.bool_with(0.2) {
            room.flags |= RoomFlags::PEACEFUL.0;
        }
        for (_, exit) in &mut room.exits {
            let keyword: &str = g.pick(&["", "gate door", "secret", "trap-door"]);
            exit.keyword = keyword.into();
            if g.bool_with(0.1) {
                exit.flags |= i64::from(DoorFlags::SECRET.0);
            }
        }
    }
    let (hunters, others) = (g.int(1..=3), g.int(1..=3));
    for n in 0..hunters {
        let room = g.int(0..=last);
        let one = some_hunter(g, ["a wolf", "an orc", "a ghost"][n], room);
        land.characters.push(one);
    }
    for n in 0..others {
        let room = g.int(0..=last);
        let one = some_quarry(g, ["Ann", "Ben", "Cid"][n], room);
        land.characters.push(one);
    }
    let all = hunters + others;
    let connections: Vec<_> = (0..all).filter(|_| g.bool_with(0.6)).map(Some).collect();
    let mut story = Vec::new();
    let mut there = vec![true; all];
    for n in 0..g.int(0..=4) {
        // Those before it lie in rooms, are with somebody, or are in one of these.
        let place = match g.int(0..=5) {
            0 | 1 => Place::Room(g.int(0..=last)),
            2 => Place::Carried(g.int(0..=all - 1)),
            // Each has a place of its own on the body.
            3 => Place::Worn(g.int(0..=all - 1), 1 + n),
            _ if n > 0 => Place::Inside(g.int(0..=n - 1)),
            _ => Place::Room(0),
        };
        land.items.push(Thing {
            place,
            invisible: g.bool_with(0.1),
            words: "a ring".into(),
            name: "a ring".into(),
            ..Thing::default()
        });
    }
    for _ in 0..g.int(4..=30) {
        let who = g.int(0..=hunters - 1);
        let whom = g.int(hunters..=all - 1);
        let step = match g.int(0..=33) {
            0..=4 => Happens::Hunts(who, whom),
            5 => Happens::Seeks(who, g.int(0..=last), g.int(-1..=6)),
            6..=8 => Happens::Moves(whom, g.int(0..=last)),
            9 => Happens::Moves(who, g.int(0..=last)),
            10 | 11 => {
                let (room, go) = some_way(g, &land);
                Happens::Shut(room, go, some_door(g))
            }
            12 | 13 => Happens::Feels(who, Feeling::Hate, whom),
            14 => Happens::Fights(who, g.bool_with(0.5).then_some(whom)),
            15 if g.bool_with(0.5) => Happens::Leaves(whom),
            16 if g.bool_with(0.5) => Happens::Peace(g.bool_with(0.5)),
            30..=33 => {
                // Now and then they have no patience left.
                if g.bool_with(0.2) {
                    story.push(Happens::Seeks(who, g.int(0..=last), 0));
                }
                let tracked = *g.pick(&[Tracked::Somebody, Tracked::Something]);
                Happens::Tracks(who, tracked, g.pick(&NAMES))
            }
            _ => Happens::Turn(who),
        };
        let meant = match step {
            Happens::Hunts(_, whom) | Happens::Feels(_, _, whom) => Some(whom),
            Happens::Fights(_, whom) => whom,
            Happens::Moves(whom, _) | Happens::Leaves(whom) => Some(whom),
            _ => None,
        };
        if meant.is_none_or(|whom| there[whom]) {
            if let Happens::Leaves(whom) = step {
                there[whom] = false;
            }
            story.push(step);
        }
    }
    let scene = Scene {
        land,
        connections,
        ..Scene::default()
    };
    Hunt { scene, story }
}

/// What programs name: somebody, one of the things, or nobody and nothing.
const NAMES: [&str; 12] = [
    "wolf", "orc", "Ann", "ben", "cid", " Ann", "2.a", "ring", "2.ring", "3.ring", "hare", "",
];

const HUNTS: [&str; 14] = [
    "a hunt begins",
    "there is no trail to them",
    "a hunter goes on",
    "a hunter opens a door",
    "a hunter strikes whom it hates",
    "a hunter gives up",
    "a hunter arrives",
    "whom it hunts is no more",
    "a god reads that they are hunted",
    "a program finds no traces",
    "a program finds a trail to somebody",
    "a program finds a trail to a thing",
    "a program follows the trail that there is",
    "a program gives new patience",
];

#[test]
fn a_hunt_goes_on_as_in_the_server() {
    let mut server = monsters::Server::new(program());
    // A name can be found even if the thing is in no room. Only finding the name renews
    // the patience the tracker had left after the last hunt.
    let mut land = row(2);
    land.characters = vec![
        monster("a wolf", 0),
        Character {
            room: None,
            ..monster("an orc", 1)
        },
    ];
    land.items.push(Thing {
        place: Place::Carried(1),
        words: "a ring".into(),
        name: "a ring".into(),
        ..Thing::default()
    });
    let scene = Scene {
        land,
        ..Scene::default()
    };
    let story = [
        Happens::Seeks(0, 0, 9),
        Happens::Tracks(0, Tracked::Something, "cloak"),
        Happens::Tracks(0, Tracked::Something, "ring"),
        Happens::SentTo(0, NO_ROOM),
        Happens::Seeks(0, 0, 9),
        Happens::SentFor(0, 0, "ring"),
        Happens::SentTo(0, scene.land.number_of(1)),
    ];
    let lines = both(&mut server, &scene, &story);
    assert!(lines[0][0].ends_with(" idle 9"));
    assert!(lines[1][0].ends_with(" idle 9"));
    assert!(lines[2][0].ends_with(" idle 10000"));
    // A program gives the turns even without a path. Only the last
    // destination is reachable.
    assert!(lines[3][0].ends_with(" idle 250"));
    assert!(lines[4][0].ends_with(" idle 9"));
    assert!(lines[5][0].ends_with(" idle 250"));
    assert!(lines[6][0].contains(" hunts -1 to 1 for 250 by "));

    reaches(&HUNTS, 1_000, some_hunt, |hunt| {
        let after = both(&mut server, &hunt.scene, &hunt.story);
        // Nothing about whoever has died.
        let line = |lines: &[String], who: usize| {
            let mut lines = lines.iter();
            let line = lines.find(|line| line.starts_with(&format!("{who} in ")));
            line.cloned().unwrap_or_default()
        };
        let room = |line: &str| line.split(' ').nth(2).map(String::from);
        let doors = |lines: &[String]| -> Vec<String> {
            let doors = lines.iter().filter(|line| line.starts_with("door"));
            doors.cloned().collect()
        };
        for (what, pair) in hunt.story[1..].iter().zip(after.windows(2)) {
            let [before, after] = pair else {
                unreachable!("there are two");
            };
            let hunted = |who| line(before, who).contains(" hunts ");
            let hunts = |who| line(after, who).contains(" hunts ");
            match *what {
                Happens::Hunts(who, _) if !hunted(who) => {
                    cover(hunts(who), HUNTS[0]);
                    cover(!hunts(who), HUNTS[1]);
                    let god = conformance::commands::hex(b">>");
                    let read = |line: &String| line.starts_with("read") && line.contains(&god);
                    cover(after.iter().any(read), HUNTS[8]);
                }
                Happens::Tracks(who, tracked, _) => {
                    let (was, is) = (line(before, who), line(after, who));
                    let no_traces = conformance::commands::hex(b"unable to find traces");
                    cover(after.iter().any(|l| l.contains(&no_traces)), HUNTS[9]);
                    let begins = !hunted(who) && hunts(who);
                    cover(begins && tracked == Tracked::Somebody, HUNTS[10]);
                    cover(begins && tracked == Tracked::Something, HUNTS[11]);
                    cover(hunted(who) && was == is, HUNTS[12]);
                    let renewed = |line: &str| line.replace(" for 0 by ", " for 10000 by ");
                    cover(was != is && renewed(&was) == is, HUNTS[13]);
                }
                Happens::Turn(who) if hunted(who) => {
                    let went = room(&line(before, who)) != room(&line(after, who));
                    cover(went && hunts(who), HUNTS[2]);
                    cover(doors(before) != doors(after), HUNTS[3]);
                    cover(after.iter().any(|l| l.starts_with("struck")), HUNTS[4]);
                    cover(!went && !hunts(who), HUNTS[5]);
                    cover(went && !hunts(who), HUNTS[6]);
                }
                Happens::Leaves(_) => {
                    let ended = |line: &&String| line.contains(" hunts ") && !after.contains(line);
                    cover(before.iter().any(|line| ended(&line)), HUNTS[7]);
                }
                _ => {}
            }
        }
    });
}

#[test]
fn both_hunt_as_the_model_does() {
    spock_test("spec/hunt.spock")
        .driver("hunt-driver", env!("CARGO_BIN_EXE_hunt-driver"))
        .env("MONSTERS", program())
        .gives(&[
            agrees("hunt_cpp"),
            agrees("hunt_rust"),
            agrees("trackers_cpp"),
            agrees("trackers_rust"),
            agrees("named_cpp"),
            agrees("named_rust"),
            differs("named_forgets", "Named::asks", &["left", "turns"]),
            differs("hunt_two_turns", "Hunts::turn", &["hunter", "hunt"]),
        ]);
}
