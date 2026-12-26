//! Somebody runs against a door: `game::skills::doorbash` must do as `do_doorbash` does (`drive/spells.c`).

use conformance::spells::{Body, Door, Elsewhere, Event, Kinds, Person, Place, Scene, Seen};
use ephyra::Source;
use game::skills::Skill;
use game::world::code::Sector;
use game::world::flags::{DoorFlags, RoomFlags};
use game::world::number::Direction;
use rules::position::Position;

use crate::feats::user;
use crate::spells::around::{door, locks};
use crate::spells::{person, rarely, rig};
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

/// Who may run, against which door, what is behind it and whom it lets in, what everybody reads, how much it
/// hurts, where they are then, for how long they wait, and what a mistake has taught them.
#[test]
fn a_door_gives_way_as_in_the_server() {
    let outcomes = [&READ[..], &HAPPENS].concat();
    let mut server = rig();
    reaches(&outcomes, 5_000, scene, |(scene, line, seed)| {
        let (theirs, _) = scene.server_reads(&mut server, &line, seed);
        notes(&scene, &line, &theirs);
        scene.enter(&mut server);
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");
    });
}
