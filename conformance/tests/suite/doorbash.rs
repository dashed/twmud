//! Somebody runs against a door or picks a lock. `drive/spells.c` runs `do_doorbash` and `do_pick`.

use conformance::spells::{
    At, Body, Door, Elsewhere, Event, Kinds, Person, Place, Scene, Seen, Thing,
};
use conformance::world::Seeded;
use ephyra::Source;
use game::class::Class;
use game::random::Random;
use game::skills::Skill;
use game::world::code::Sector;
use game::world::flags::{ContainerFlags, DoorFlags, RoomFlags};
use game::world::number::{Direction, ItemNumber};
use rules::position::Position;

use crate::feats::user;
use crate::spells::around::{door, locks};
use crate::spells::{in_a_field, person, rarely, rig, somebody};
use crate::{cover, reaches};

/// Parts of what whoever runs reads, each of them once.
const READ: [&str; 14] = [
    "You don't have enough mobility to doorbash.",
    "Yeah right... while mounted.",
    "That's not a direction.",
    "I see no ",
    "Alas, you cannot go that way...",
    "You have no way of getting there!",
    "You charge ",
    "You slam against the wall",
    "You slam against the barrier",
    "You slam against the gate",
    "You slam into the door",
    "You slam into the gate",
    "You learn from your mistake.",
    "You are now learned in this skill!",
];

const HAPPENS: [&str; 9] = [
    "goes through an open door",
    "falls into the next room",
    "stops at the threshold",
    "finds a trap behind it",
    "a god finds a trap behind it",
    "lies stunned",
    "has no hit point left",
    "somebody behind it reads that it opens",
    "nothing opens it",
];

fn runner(g: &mut Source) -> Person {
    let mut runner = user(g, Skill::DoorBash);
    if !runner.knows.is_empty() {
        let known = *g.pick(&[100, 95, 90, 89, 88, 60, 50, 2, 1]);
        runner.knows = vec![(Skill::DoorBash, known)];
    }
    runner.hit_points = *g.weighted(&[(5, 100_000), (1, 20), (1, 3), (1, 1)]);
    if !rarely(g, 8) {
        runner.position = Position::Standing;
    }
    runner
}

/// Nothing keeps them from this door, or from what is behind it.
fn may_run(g: &mut Source, scene: &mut Scene, way: Direction) {
    let runner = &mut scene.people[0];
    runner.position = Position::Standing;
    runner.rides = None;
    runner.moves = 100;
    runner.mana = 200;
    // In a shape nobody is a god.
    runner.is_god = runner.body == Body::Player && rarely(g, 2);
    let known = *g.weighted(&[(1, 100), (3, 89), (3, 88)]);
    runner.knows = vec![(Skill::DoorBash, known)];
    let is_it = |door: &&mut Door| door.from == Place::Here && door.way == way;
    let door = scene.doors.iter_mut().find(is_it);
    let door = door.expect("they mean a door that is there");
    door.to = Place::Near.room();
    door.flags = DoorFlags::ISDOOR.with(DoorFlags::CLOSED);
    if rarely(g, 5) {
        door.flags = { door.flags }
            .with(DoorFlags::LOCKED)
            .with(DoorFlags::PICKPROOF);
    }
    scene.rooms[0].flags = match rarely(g, 3) {
        true => RoomFlags::DEATH,
        false => RoomFlags::default(),
    };
}

/// A room with doors, those behind them, and what somebody types there.
fn scene(g: &mut Source) -> (Scene, String, u64) {
    let mut people = vec![runner(g)];
    for _ in 0..g.int(0..4) {
        let mut other = person(g, &people);
        other.hit_points = other.hit_points.max(1);
        other.place = *g.pick(&[Place::Here, Place::Near, Place::Far]);
        people.push(other);
    }
    let here = (1..people.len()).find(|other| people[*other].place == Place::Here);
    if rarely(g, 8) {
        people[0].rides = here;
    }
    let behind = |g: &mut Source, place: Place| {
        let mut flags = RoomFlags::default();
        for (flag, one_in) in [
            (RoomFlags::DEATH, 5),
            (RoomFlags::IMMORT_RM, 12),
            (RoomFlags::TUNNEL, 6),
            (RoomFlags::NO_SNEAK, 4),
        ] {
            if rarely(g, one_in) {
                flags = flags.with(flag);
            }
        }
        Elsewhere {
            number: place.room(),
            sector: *g.weighted(&[
                (2, Sector::Field),
                (2, Sector::Air),
                (1, Sector::Underwater),
            ]),
            flags,
            most: g.int(0..3),
        }
    };
    let mut scene = Scene {
        sector: Sector::Field,
        flags: RoomFlags::default(),
        rooms: [Place::Near, Place::Far]
            .map(|place| behind(g, place))
            .into(),
        without: None,
        doors: Vec::new(),
        sky: 0,
        sun: g.int(0..4),
        is_dark: rarely(g, 10),
        snows: rarely(g, 2),
        people,
        things: Vec::new(),
        kinds: Kinds::Some,
    };
    locks(g, &mut scene);
    let doors = scene.doors.iter().filter(|door| door.from == Place::Here);
    let doors: Vec<_> = doors.map(|door| (door.way, door.names)).collect();
    let up = doors.iter().find(|(way, _)| *way == Direction::Up);
    let meant = match up {
        Some(up) if rarely(g, 4) => Some(*up),
        _ if doors.is_empty() || rarely(g, 5) => None,
        _ => Some(*g.pick(&doors)),
    };
    let line = match meant {
        Some((way, names)) => {
            let name = names.split(' ').next().filter(|name| !name.is_empty());
            let way = if rarely(g, 5) { "" } else { way.name() };
            format!("doorbash {} {way}", name.unwrap_or("x"))
        }
        None if rarely(g, 4) => String::from("doorbash gate side"),
        None => format!("doorbash {}", door(g)),
    };
    if let Some((way, _)) = meant.filter(|_| g.bool()) {
        may_run(g, &mut scene, way);
    }
    (scene, line, g.int(0..u64::MAX))
}

fn notes(scene: &Scene, line: &str, seen: &Seen) {
    let read = seen.events.iter().filter_map(|event| match event {
        Event::Reads { who, text } => Some((*who, text)),
        _ => None,
    });
    let own: String = { read.clone() }
        .filter(|(who, _)| *who == 0)
        .map(|(_, text)| text.as_str())
        .collect();
    for part in READ {
        cover(own.contains(part), part);
    }
    let (before, after) = (&scene.people[0], &seen.people[0]);
    let looks = (seen.events).contains(&Event::Looks { who: 0 });
    let is_trapped = (seen.events).contains(&Event::Trapped { who: 0 });
    let bursts = own.contains("it bursts open!");
    let opens = " is opened from the other side.";
    let is_in_vain = own.contains("You slam against");
    let holds = |door: &Door| {
        let is = |flag| door.flags.has(flag);
        let is_meant = line.ends_with(door.way.name()) && door.from == Place::Here;
        is_meant && is(DoorFlags::LOCKED) && is(DoorFlags::PICKPROOF)
    };
    let came = [
        looks && !bursts,
        looks && bursts,
        bursts && !looks,
        is_trapped,
        before.is_god
            && looks
            && (scene.rooms.iter())
                .any(|room| Some(room.number.0) == after.room && room.flags.has(RoomFlags::DEATH)),
        is_in_vain && after.position == Position::Stunned as i64,
        before.hit_points > 0 && after.hit_points == 0,
        read.clone()
            .any(|(who, text)| who != 0 && text.contains(opens)),
        is_in_vain && scene.doors.iter().any(holds),
    ];
    for (outcome, came) in HAPPENS.into_iter().zip(came) {
        cover(came, outcome);
    }
}

/// The two kinds of lock, every reason they can resist, and a bad draw before looking for one.
const PICKS: [&str; 17] = [
    "Pick what?",
    "You failed to pick the lock.",
    "That's not a container.",
    "Silly - it ain't even closed!",
    "Odd - you can't seem to find a keyhole.",
    "Oho! This thing is NOT locked!",
    "It resists your attempts at picking it.",
    "*Click*",
    "fiddles with",
    "That's absurd.",
    "You realize that the door is already open.",
    "You can't seem to spot any lock to pick.",
    "Oh.. it wasn't locked at all.",
    "You seem to be unable to pick this lock.",
    "skillfully picks the lock of the gate.",
    "picks the lock.",
    "The lock quickly yields to your skills.",
];

fn picking(g: &mut Source) -> (Scene, String, u64) {
    let seed = g.int(0..u64::MAX);
    let at = *g.pick(&[At::Carried(0), At::OnTheFloor(Place::Here)]);
    let mut bag = Thing::new(at, ItemNumber(3032));
    if rarely(g, 5) {
        let mut scene = in_a_field(vec![user(g, Skill::PickLock), somebody()]);
        scene.things.push(bag);
        locks(g, &mut scene);
        let argument = if g.bool() { "bag".to_owned() } else { door(g) };
        return (scene, format!("pick {argument}"), seed);
    }

    let case = g.int(0..=8);
    let mut thief = somebody();
    thief.is_also(Class::Thief, 60);
    thief.knows = vec![(Skill::PickLock, if case == 8 { 1 } else { 101 })];
    let mut scene = in_a_field(vec![thief, somebody()]);
    let key = if case == 2 { -1 } else { 0 };
    let mut door = DoorFlags::ISDOOR
        .with(DoorFlags::CLOSED)
        .with(DoorFlags::LOCKED);
    let mut lid = ContainerFlags::CLOSED.with(ContainerFlags::LOCKED);
    match case {
        0 => door = door.without(DoorFlags::ISDOOR),
        1 => {
            door = door.without(DoorFlags::CLOSED);
            lid = lid.without(ContainerFlags::CLOSED);
        }
        3 => {
            door = door.without(DoorFlags::LOCKED);
            lid = lid.without(ContainerFlags::LOCKED);
        }
        4 => {
            door = door.with(DoorFlags::PICKPROOF);
            lid = lid.with(ContainerFlags::PICKPROOF);
        }
        _ => {}
    }
    bag.values[1] = lid.0;
    bag.values[2] = key;
    scene.things = vec![bag, Thing::new(at, ItemNumber(3022))];
    let front = Door {
        from: Place::Here,
        way: Direction::North,
        to: Place::Near.room(),
        names: if case == 6 { "" } else { "gate iron" },
        flags: door,
        key: ItemNumber(key),
    };
    let back = Door {
        from: Place::Near,
        way: Direction::South,
        to: if g.bool() {
            Place::Here.room()
        } else {
            Place::Far.room()
        },
        ..front
    };
    scene.doors = vec![front, back];
    let line = match case {
        7 | 8 => "pick",
        _ if g.bool() => "pick gate north",
        0 => "pick sword",
        _ => "pick the bag",
    };
    (scene, line.to_owned(), seed)
}

/// The broach from the shipped file is a trap even when it is spent. The open passage
/// has two finds, the shut one at most one, and the one south gives a warning.
fn searching(server: &mut conformance::drive::Program) {
    use crate::spells::{in_a_field, somebody};
    use conformance::spells::{At, Thing};
    use conformance::world::Seeded;
    use game::class::Class;
    use game::random::Random;
    use game::world::number::{ItemNumber, RoomNumber};

    let mut thief = somebody();
    thief.is_also(Class::Thief, 80);
    let mut room = in_a_field(vec![thief, somebody()]);
    room.rooms.push(Elsewhere {
        number: Place::Near.room(),
        sector: Sector::Field,
        flags: RoomFlags::DEATH,
        most: 0,
    });
    let north = Door {
        from: Place::Here,
        way: Direction::North,
        to: Place::Near.room(),
        names: "panel secret",
        flags: DoorFlags::default(),
        key: ItemNumber(-1),
    };
    room.doors = vec![
        north,
        Door {
            way: Direction::East,
            flags: DoorFlags::SECRET.with(DoorFlags::CLOSED),
            names: "",
            ..north
        },
        Door {
            way: Direction::South,
            to: RoomNumber(13),
            names: "",
            ..north
        },
    ];
    let floor = At::OnTheFloor(Place::Here);
    let mut spent = Thing::new(floor, ItemNumber(22008));
    spent.values[3] = 0;
    room.things = vec![
        spent,
        Thing::new(floor, ItemNumber(22008)),
        Thing::new(At::Carried(0), ItemNumber(3032)),
    ];
    for seed in 1..=16 {
        let known = match seed {
            1 => 1,
            2 => 100,
            _ => 65,
        };
        room.people[0].is_god = seed == 3;
        room.people[0].knows = vec![(Skill::Search, known)];
        for line in [
            "search",
            "search N",
            "search east",
            "search s",
            "search 2.trap",
            "search the bag",
            "search bag",
            "search absent",
        ] {
            let (theirs, _) = room.server_reads(server, line, seed);
            assert!(room.ours_reads(line, seed) == theirs, "{line}, case {seed}");
            assert_eq!(theirs.people[0].mana, 90);
            let reads = |word: &str| {
                theirs
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::Reads { who: 0, text } if text.contains(word)))
            };
            match line {
                "search N" if seed == 2 => {
                    assert!(reads("a secret exit to the north."));
                    assert!(reads("a fatal trap to the north."));
                }
                "search east" => assert!(!reads("a fatal trap")),
                "search s" => assert!(reads("It leads to the void!") && reads("You find nothing.")),
                "search 2.trap" if seed == 2 => assert!(reads("is trapped!")),
                "search bag" => assert!(reads("It appears to be safe!")),
                _ => (),
            }
        }
    }
    // Level 50 and dexterity 10 give exactly 100. A roll of 100 still misses.
    room.people[0].is_also(Class::Thief, 50);
    room.people[0].knows = vec![(Skill::Search, 100)];
    let tie = (0..4_096)
        .find(|seed| Seeded::new(*seed).number(1, 100) == 100)
        .unwrap();
    let line = "search 2.trap";
    let (theirs, _) = room.server_reads(server, line, tie);
    assert!(theirs.events.iter().any(
        |e| matches!(e, Event::Reads { who: 0, text } if text.contains("appears to be safe!"))
    ));
    assert!(room.ours_reads(line, tie) == theirs, "a roll of 100");
}

/// A single open way. For now the step itself is recorded like a blow, and
/// stories::throws_and_holds_do_the_same follows the player through the hatch.
fn pushes(server: &mut conformance::drive::Program) {
    use crate::spells::{in_a_field, somebody};
    use conformance::world::Seeded;
    use game::class::Class;
    use game::random::Random;
    use game::world::number::ItemNumber;

    let mut warrior = somebody();
    warrior.is_also(Class::Warrior, 7);
    warrior.knows = vec![(Skill::Push, 70)];
    warrior.moves = 10;
    let mut other = somebody();
    other.is_also(Class::Warrior, 9);
    let mut room = in_a_field(vec![warrior, other, somebody()]);
    room.flags = RoomFlags::ARENA;
    room.rooms.push(Elsewhere {
        number: Place::Near.room(),
        sector: Sector::Field,
        flags: RoomFlags::default(),
        most: 0,
    });
    room.doors.push(Door {
        from: Place::Here,
        way: Direction::East,
        to: Place::Near.room(),
        names: "hatch",
        flags: DoorFlags::ISDOOR,
        key: ItemNumber(-1),
    });
    let mut check = |room: &Scene, line: &str, seed: u64| {
        let (theirs, _) = room.server_reads(server, line, seed);
        assert!(room.ours_reads(line, seed) == theirs, "{line}, case {seed}");
        theirs
    };
    let east = "push person1 E";
    for line in [
        "push",
        "push the person1 east",
        "push person1",
        "push person1 e now",
        "push person1 north",
    ] {
        assert_eq!(check(&room, line, 1).people[0].moves, 10);
    }
    for case in 0..7 {
        let mut denied = room.clone();
        match case {
            0 => denied.people[2].fights = Some(1),
            1 => denied.people[0].rides = Some(2),
            2 => denied.people[0].moves = 9,
            3 => denied.flags = denied.flags.with(RoomFlags::NO_PUSH),
            4 => denied.people[1].position = Position::Sitting,
            5 => denied.people[2].rides = Some(1),
            _ => denied.doors[0].flags = DoorFlags::ISDOOR.with(DoorFlags::CLOSED),
        }
        let seen = check(&denied, east, 1);
        assert_eq!(seen.people[0].moves, i64::from(denied.people[0].moves));
        assert_eq!((seen.drawn, seen.people[0].waits), (0, 0));
    }
    // Both weigh 200 and strength is 10. The throw has to be below 19.
    let seed = |wanted: fn(&mut Seeded) -> bool| {
        (0..65_536).find(|n| wanted(&mut Seeded::new(*n))).unwrap()
    };
    let mut push = |room: &Scene, seed, drawn, waits, angry, moved| {
        let seen = check(room, east, seed);
        assert_eq!(
            (seen.people[0].moves, seen.drawn, seen.people[0].waits),
            (0, drawn, waits)
        );
        assert_eq!(seen.fights.contains(&(1, 0)), angry);
        let step = Event::Pushed {
            who: 1,
            way: Direction::East.number().into(),
        };
        assert_eq!(seen.events.last() == Some(&step), moved);
    };
    push(&room, seed(|r| r.number(1, 30) == 19), 1, 24, false, false);
    push(
        &room,
        seed(|r| r.number(1, 30) == 18 && r.number(1, 9) < 4),
        2,
        0,
        false,
        true,
    );
    let mut heavy = room.clone();
    heavy.people[0].constitution = 25;
    push(&heavy, seed(|r| r.number(1, 30) == 24), 2, 0, false, true);
    room.people[1] = room.people[1].clone().into_monster();
    push(&room, 1, 0, 0, true, false);
    room.people[1].is_also(Class::Warrior, 7);
    room.people[1] = room.people[1].clone().into_monster();
    push(&room, seed(|r| r.number(1, 101) == 71), 1, 0, true, false);
    push(
        &room,
        seed(|r| r.number(1, 101) == 70 && r.number(1, 30) == 19),
        2,
        24,
        false,
        false,
    );
    push(
        &room,
        seed(|r| r.number(1, 101) <= 70 && r.number(1, 30) < 19 && r.number(1, 9) == 3),
        3,
        0,
        true,
        false,
    );
    push(
        &room,
        seed(|r| r.number(1, 101) <= 70 && r.number(1, 30) < 19 && r.number(1, 9) == 4),
        3,
        0,
        false,
        true,
    );
}

/// Who may run, against which door, what is behind it and whom it lets in, what everybody reads, how much it
/// hurts, where they are then, for how long they wait, and what a mistake has taught them.
#[test]
fn a_door_gives_way_as_in_the_server() {
    let outcomes = [&READ[..], &HAPPENS].concat();
    let mut server = rig();
    pushes(&mut server);
    searching(&mut server);
    reaches(&outcomes, 5_000, scene, |(scene, line, seed)| {
        let (theirs, _) = scene.server_reads(&mut server, &line, seed);
        notes(&scene, &line, &theirs);
        scene.enter(&mut server);
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");
    });
    reaches(&PICKS, 600, picking, |(scene, line, seed)| {
        let (theirs, _) = scene.server_reads(&mut server, &line, seed);
        let reads = |part: &str| {
            theirs
                .events
                .iter()
                .any(|event| matches!(event, Event::Reads {text, ..} if text.contains(part)))
        };
        for part in PICKS {
            cover(reads(part), part);
        }
        // A thief without a link cannot hear the result. Count the locks
        // that are still shut and check the first draw against the skill.
        let before = scene
            .doors
            .iter()
            .filter(|d| d.flags.has(DoorFlags::LOCKED))
            .count();
        let after = theirs
            .doors
            .iter()
            .filter(|[_, _, flags]| flags & i64::from(DoorFlags::LOCKED.0) != 0)
            .count();
        let known = scene.people[0]
            .knows
            .iter()
            .find_map(|&(skill, percent)| (skill == Skill::PickLock).then_some(i32::from(percent)))
            .unwrap_or(0);
        let cost = if before > after {
            10
        } else if theirs.drawn > 0 && Seeded::new(seed).number(1, 101) > known {
            5
        } else {
            0
        };
        assert_eq!(
            i64::from(scene.people[0].mana) - theirs.people[0].mana,
            cost
        );
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");
    });
}
