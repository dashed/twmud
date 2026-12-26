//! Somebody gets on a mount and off it: `game::riding` must do as `do_mount` in act.other.c does
//! (`drive/spells.c`). Whether they stay on it in a fight and on the way is with those: see `blows` and
//! `movement`.

use conformance::spells::{Body, Event, Kinds, Person, Place, Scene, Seen};
use ephyra::Source;
use game::class::{Class, Levels};
use game::skills::Skill;
use game::world::code::Sector;
use game::world::flags::{AffectFlags, MonsterFlags, RoomFlags};
use rules::position::Position;

use crate::feats::user;
use crate::spells::{in_a_field, person, rarely, rig, somebody};
use crate::{cover, reaches};

const DRAGON: i16 = 24;
/// Nobody of this race can ride: no horse, for one.
const BEAST: i16 = 13;

/// Parts of what whoever types it reads, each of them once.
const READ: [&str; 12] = [
    "Mount what?",
    "You can't ride things!",
    "You can't ride that!",
    "Your mount must be standing.",
    "This beast is already ridden.",
    "This creature is already riding.",
    "snarls and attacks!",
    "moves out of the way",
    "You hop on ",
    "You try to ride ",
    "You dismount from ",
    "You learn from your mistake.",
];

const HAPPENS: [&str; 9] = [
    "a dragon attacks",
    "a dragon moves away",
    "a dragon lets them on",
    "a monster gets on",
    "whoever was taught nothing falls",
    "a wounded one is on a dragon",
    "nobody sneaks in the saddle",
    "the mount reads who is on it",
    "somebody else reads who falls",
];

fn rider(g: &mut Source) -> Person {
    let mut rider = user(g, Skill::Ride);
    if !rider.knows.is_empty() {
        let known = *g.pick(&[255, 100, 90, 51, 50, 49, 30, 10, 0]);
        rider.knows = vec![(Skill::Ride, known)];
    }
    // One of a kind keeps the race of its kind.
    if rider.body == Body::Monster && !rarely(g, 5) {
        rider.race = 0;
    }
    // One of a kind has as many as its kind.
    if matches!(rider.body, Body::Monster | Body::Player) && rarely(g, 3) {
        rider.hit_points = *g.pick(&[1, 3, 20]);
        rider.most.hit_points = *g.pick(&[20, 60, 100]);
    }
    if !rarely(g, 8) {
        rider.position = Position::Standing;
    }
    rider
}

/// What a mount looks at when somebody wants to ride it: a beast of half that level is their equal.
fn wits_of(rider: &Person, is_dragon: bool) -> i32 {
    let known = rider.knows.first().map_or(0, |(_, percent)| percent / 10);
    let [_, intelligence, wisdom, ..] = rider.abilities;
    let more = i32::from(rider.level()) + i32::from(intelligence) + i32::from(wisdom);
    i32::from(known) + if is_dragon { more / 2 } else { more }
}

/// Somebody whom others ride, most often as strong as who comes.
fn steed(g: &mut Source, others: &[Person]) -> Person {
    let mut steed = person(g, others);
    steed.place = Place::Here;
    steed.body = Body::Monster;
    steed.race = *g.weighted(&[(3, BEAST), (3, DRAGON), (1, 0)]);
    let near = wits_of(&others[0], steed.race == DRAGON) / 2 + g.int(-4..=6);
    let level = *g.weighted(&[(5, near.clamp(1, 120) as u8), (1, 15), (1, 16), (1, 5)]);
    steed.classes.set = Default::default();
    steed.classes.levels = Levels::one(Class::Warrior, level);
    steed.hit_points = *g.weighted(&[(4, 100), (1, 20), (1, 1), (1, 0), (1, -4)]);
    steed.most.hit_points = steed.hit_points.max(1) + g.pick(&[0, 7, 60, 1_000]);
    if !rarely(g, 10) {
        steed.nature = MonsterFlags::STEED;
    }
    for wild in [MonsterFlags::AGGRESSIVE, MonsterFlags::META_AGG] {
        if rarely(g, 5) {
            steed.nature = steed.nature.with(wild);
        }
    }
    if rarely(g, 10) {
        steed.position = *g.pick(&[Position::Sitting, Position::Resting, Position::Sleeping]);
    }
    steed
}

/// In daylight, with somebody there to see it, a wounded monster tries a dragon. Give each
/// refusal a turn, then let beginners try a small one and practiced riders a close match.
fn at_the_saddle(g: &mut Source) -> (Scene, String, u64) {
    let mut rider = somebody().into_monster();
    rider.classes.levels = Levels::one(Class::Warrior, 50);
    rider.hit_points = 60_000;
    rider.affected = AffectFlags::SNEAK;
    let mut dragon = somebody().into_monster();
    dragon.race = DRAGON;
    dragon.nature = MonsterFlags::STEED;
    dragon.classes.levels = Levels::one(Class::Warrior, 5);
    let mut other = somebody();
    let mut line = "mount person1";
    match g.int(0..15) {
        0 => rider.race = BEAST,
        1 => dragon.nature = MonsterFlags::default(),
        2 => dragon.position = Position::Resting,
        3 => {
            other.rides = Some(1);
            other.position = Position::Mounted;
        }
        4 => {
            other = dragon.clone();
            rider.rides = Some(2);
            rider.position = Position::Mounted;
        }
        5 => {
            rider.rides = Some(1);
            rider.position = Position::Mounted;
            line = "dismount";
        }
        6 | 7 => {} // Nobody taught them anything.
        8..=10 => rider.knows.push((Skill::Ride, 1)),
        _ => {
            rider.knows.push((Skill::Ride, 100));
            dragon.classes.levels = Levels::one(Class::Warrior, g.int(26..=28));
        }
    }
    let scene = in_a_field(vec![rider, dragon, other]);
    (scene, line.to_owned(), g.int(0..u64::MAX))
}

/// Who is in a room, and what the first of them types there.
fn scene(g: &mut Source) -> (Scene, String, u64) {
    if !rarely(g, 4) {
        return at_the_saddle(g);
    }
    let mut people = vec![rider(g)];
    let steed = steed(g, &people);
    people.push(steed);
    for _ in 0..g.int(0..3) {
        let mut other = person(g, &people);
        other.hit_points = other.hit_points.max(1);
        people.push(other);
    }
    let gets_off = rarely(g, 8);
    if gets_off {
        people[0].rides = Some(1);
        people[0].position = Position::Mounted;
    } else {
        let beside = |other: &usize| people[*other].place == Place::Here;
        match (2..people.len()).find(beside) {
            Some(other) if rarely(g, 6) => {
                people[other].rides = Some(1);
                people[other].position = Position::Mounted;
            }
            Some(other) if rarely(g, 6) => {
                people[0].rides = Some(other);
                people[0].position = Position::Mounted;
            }
            _ => {}
        }
    }
    let whom = match g.weighted(&[(12, 0), (2, 1), (1, 2), (1, 3), (1, 4)]) {
        0 => String::from("person1"),
        1 => format!("person{}", g.int(0..people.len())),
        2 => String::from("person1 now"),
        3 => String::from("the person1"),
        _ => String::new(),
    };
    let line = match gets_off && !rarely(g, 4) {
        true => String::from("dismount"),
        false => format!("{} {whom}", g.pick(&["mount", "ride"])),
    };
    let scene = Scene {
        sector: Sector::Field,
        flags: RoomFlags::default(),
        rooms: Vec::new(),
        without: None,
        doors: Vec::new(),
        sky: 0,
        sun: g.int(0..4),
        is_dark: rarely(g, 10),
        snows: false,
        people,
        things: Vec::new(),
        kinds: Kinds::Some,
    };
    (scene, line, g.int(0..u64::MAX))
}

fn notes(scene: &Scene, seen: &Seen) {
    let reads = |who: &dyn Fn(i64) -> bool, part: &str| {
        seen.events.iter().any(|event| match event {
            Event::Reads { who: reader, text } => who(*reader) && text.contains(part),
            _ => false,
        })
    };
    let own = |part| reads(&|who| who == 0, part);
    for part in READ {
        cover(own(part), part);
    }
    let (before, after) = (&scene.people[0], &seen.people[0]);
    let is_dragon = scene.people[1].race == DRAGON;
    let is_on = own("You hop on ");
    let is_wounded = before.hit_points < before.most.hit_points;
    let sneaks = before.affected.has(AffectFlags::SNEAK);
    let came = [
        is_dragon && own("snarls and attacks!"),
        is_dragon && own("moves out of the way"),
        is_dragon && is_on,
        before.is_monster() && is_on,
        before.knows.is_empty() && own("You try to ride "),
        is_dragon && is_wounded && is_on,
        sneaks && is_on && !after.affected.has(AffectFlags::SNEAK),
        reads(&|who| who == 1, " hops on your back!"),
        reads(&|who| who > 1, " tries to ride "),
    ];
    for (outcome, came) in HAPPENS.into_iter().zip(came) {
        cover(came, outcome);
    }
}

/// Who may get on whom, what a mount does with them, whether they stay on, what everybody reads, how they
/// sit or stand then, for how long they wait, and what a mistake has taught them.
#[test]
fn a_mount_lets_them_on_as_in_the_server() {
    let outcomes = [&READ[..], &HAPPENS].concat();
    let mut server = rig();
    reaches(&outcomes, 5_000, scene, |(scene, line, seed)| {
        let (theirs, _) = scene.server_reads(&mut server, &line, seed);
        notes(&scene, &theirs);
        scene.enter(&mut server);
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");
    });
}
