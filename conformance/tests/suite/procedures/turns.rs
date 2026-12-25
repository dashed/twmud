//! What the procedures of monsters do by themselves, every thirty pulses and in the rounds of a fight, with
//! those of the server beside `game::monsters::procedures::turn`.

use std::collections::BTreeMap;

use conformance::spells::{Body, Event, KINDS, Person, Place, Scene, Seen, Shield};
use ephyra::Source;
use game::monsters::procedures::{Compiled, listed};
use game::skills::Skill;
use game::world::flags::AffectFlags;
use game::world::number::MonsterNumber;
use rules::position::Position;

use crate::spells::{gives_each_flag_once, rarely, rig};
use crate::{cover, reaches};

/// So many of them have their turns here. The others say that they are missing.
const HERE: usize = 59;

/// The kind that attacks whomever it meets.
const DEVIL: MonsterNumber = KINDS[2].0;

/// Each procedure that some kind of monster has, and the first of these kinds.
fn all() -> BTreeMap<Compiled, MonsterNumber> {
    let mut all = BTreeMap::new();
    for kind in (0..100_000).map(MonsterNumber) {
        if let Some(procedure) = listed(kind) {
            all.entry(procedure).or_insert(kind);
        }
    }
    all
}

/// A monster, or a player in the shape of one, that fights, or could.
fn occasion(g: &mut Source) -> (Scene, u64) {
    // Those around have what these are about.
    const SPELLS: [Skill; 5] = [
        Skill::Fireball,
        Skill::ChillTouch,
        Skill::Paralyze,
        Skill::Poison,
        Skill::LavaStorm,
    ];
    let (mut scene, cast) = crate::spells::scene(g, &SPELLS);
    let here: Vec<usize> = (1..scene.people.len())
        .filter(|who| scene.people[*who].place == Place::Here)
        .collect();
    let mut own = Person {
        place: Place::Here,
        is_god: false,
        fights: None,
        ..scene.people[0].clone()
    };
    // Only a player in a shape can have any level here.
    let level = own.classes.set;
    for class in game::class::Class::ALL {
        if level.has(class) {
            own.classes.levels.0[class as usize] = g.int(1..=70);
        }
    }
    let kind = g.pick(&KINDS).0;
    own = match rarely(g, 3) {
        true => own.in_shape_of(kind),
        false => own.of_kind(kind),
    };
    // Its procedure has taught a monster all that it does, and most of it well. A player knows what they do.
    if own.is_monster() || rarely(g, 2) {
        let known = *g.weighted(&[(3, 95), (1, 40)]);
        own.knows = Skill::ALL.iter().map(|skill| (*skill, known)).collect();
    }
    own.position = *g.weighted(&[
        (8, Position::Standing),
        (1, Position::Sitting),
        (1, Position::Sleeping),
    ]);
    if rarely(g, 12) {
        own.affected = own.affected.with(AffectFlags::PARALYSIS);
    }
    if rarely(g, 12) {
        own.affected = own.affected.with(AffectFlags::SILENCE);
    }
    if !here.is_empty() && !rarely(g, 5) {
        own.fights = Some(*g.pick(&here));
        own.falls = match g.weighted(&[(7, 0), (1, 1), (1, 2)]) {
            0 => None,
            1 => Some(Position::Sitting),
            _ => Some(Position::Resting),
        };
    }
    scene.people[0] = own;
    for who in here.iter().copied() {
        let foe = *g.pick(&here);
        let other = &mut scene.people[who];
        if rarely(g, 3) {
            other.fights = Some(0);
        } else if foe != who && rarely(g, 3) {
            other.fights = Some(foe);
        }
        other.kills = rarely(g, 8);
        if rarely(g, 4) {
            other.affected = other.affected.with(AffectFlags::SANCTUARY);
        }
    }
    gives_each_flag_once(&mut scene.people);
    (scene, cast.seed)
}

/// What hardly ever comes about by itself: a devil meets a player, and whoever is struck strikes back or is
/// nearly dead.
fn has_consequences(g: &mut Source, scene: &mut Scene) {
    let (own, others) = scene.people.split_first_mut().expect("the monster");
    for other in others.iter_mut() {
        other.shield = *g.weighted(&[(6, Shield::None), (1, Shield::Rocks), (3, Shield::Kills)]);
        if rarely(g, 4) {
            other.hit_points = 1;
        }
    }
    let is_prey =
        |other: &Person| other.place == Place::Here && other.body == Body::Player && !other.is_god;
    if own.is_monster() && others.iter().any(is_prey) && rarely(g, 2) {
        *own = Person {
            fights: None,
            falls: None,
            ..own.clone().of_kind(DEVIL)
        };
    }
}

/// A procedure does the same as in the server, to everybody, with the same random numbers, and everybody
/// reads the same. It says the same about whether that was all of the monster's turn.
#[test]
fn each_procedure_does_in_its_turn_what_it_does_in_the_server() {
    let all = all();
    let mut here = BTreeMap::new();
    reaches(&[], 20, occasion, |(scene, seed)| {
        for (procedure, kind) in &all {
            if scene.ours_turns(*kind, seed).is_some() {
                here.insert(*procedure, *kind);
            }
        }
    });
    let here: Vec<(Compiled, MonsterNumber)> = here.into_iter().collect();
    println!("{here:?}");
    assert_eq!(here.len(), HERE);
    let mut server = rig();
    let expected = [
        "it does something to its enemy",
        "more than one fights it",
        "it does not fight",
        "it attacks somebody of its own will",
        "it lies on the ground",
        "a player in its shape lies on the ground",
        "it cannot move",
        "it dies of it",
        "its enemy dies",
        "a guard is sent out",
        "it saves the good",
    ];
    let mut turns: BTreeMap<Compiled, u32> = BTreeMap::new();
    let mut missing = 0;
    let occasions = move |g: &mut Source| {
        let (mut scene, seed) = occasion(g);
        has_consequences(g, &mut scene);
        (*g.pick(&here), (scene, seed))
    };
    reaches(
        &expected,
        6000,
        occasions,
        |((procedure, kind), (scene, seed))| {
            let (theirs, is_all) = scene.server_turns(&mut server, kind, seed);
            let Some(ours) = scene.ours_turns(kind, seed) else {
                missing += 1;
                return;
            };
            for outcome in what_came(&scene, &theirs) {
                cover(true, outcome);
            }
            *turns.entry(procedure).or_default() += 1;
            assert_eq!(ours, (theirs, is_all), "{procedure:?}");
        },
    );
    println!("{turns:?}, and {missing} needed what is missing");
    assert!(turns.len() == HERE && turns.values().all(|times| *times > 20));
}

fn what_came(scene: &Scene, seen: &Seen) -> Vec<&'static str> {
    let own = &scene.people[0];
    let is_shape = matches!(own.body, Body::ShapeOf(_));
    let is_gone = |who: usize| seen.people[who].room.is_none();
    let does = seen.events.iter().any(|event| {
        matches!(
            event,
            Event::Hurt { by: 0, .. } | Event::Attacked { who: 0, .. }
        )
    });
    let reads = |what| {
        let mut all = seen.events.iter();
        all.any(|event| matches!(event, Event::Reads { text, .. } if text.contains(what)))
    };
    let attackers = scene.people.iter().filter(|other| other.fights == Some(0));
    let cannot_move = own.affected.has(AffectFlags::PARALYSIS);
    let lies = own.falls.is_some() && !cannot_move;
    [
        (
            "it does something to its enemy",
            own.fights.is_some() && does,
        ),
        ("more than one fights it", attackers.count() > 1),
        ("it does not fight", own.fights.is_none()),
        (
            "it attacks somebody of its own will",
            own.fights.is_none() && does,
        ),
        ("it lies on the ground", lies && !is_shape),
        ("a player in its shape lies on the ground", lies && is_shape),
        ("it cannot move", cannot_move),
        ("it dies of it", is_gone(0)),
        ("its enemy dies", own.fights.is_some_and(is_gone)),
        (
            "a guard is sent out",
            seen.people.iter().any(|person| person.roams),
        ),
        ("it saves the good", reads("PROTECT THE INNOCENT")),
    ]
    .into_iter()
    .filter_map(|(outcome, is_so)| is_so.then_some(outcome))
    .collect()
}
