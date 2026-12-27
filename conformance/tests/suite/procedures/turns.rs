//! What the procedures of monsters do by themselves, every thirty pulses and in the rounds of a fight, with
//! those of the server beside `game::monsters::procedures::turn`.

use std::collections::BTreeMap;

use conformance::spells::{
    At, Body, CORPSE, Event, FELLOWS, KINDS, Kinds, Person, Place, Scene, Seen, Shield, Thing,
};
use ephyra::Source;
use game::class::{Class, Classes};
use game::monsters::procedures::{Compiled, listed};
use game::skills::Skill;
use game::world::code::Sector;
use game::world::flags::{AffectFlags, RoomFlags};
use game::world::live::money::MOST;
use game::world::number::{ItemNumber, MonsterNumber};
use game::world::template::Immunity;
use rules::position::Position;

use crate::spells::{gives_each_flag_once, rarely, rig};
use crate::{cover, reaches};

/// So many of them have their turns here. The others say that they are missing.
const HERE: usize = 67;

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
    for class in Class::ALL {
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

/// A player in the shape of a monster fights, and knows nothing but how to call an animal, and there are
/// none in this world. Those who run the server read that. Without anybody whom they can fight all is as it
/// was. (A monster itself can do all that its procedure has, and would hardly ever choose this.)
fn can_only_call(scene: &mut Scene) -> bool {
    let mut others = scene.people.iter_mut().enumerate().skip(1);
    let Some((enemy, is)) = others.find(|(_, other)| other.place == Place::Here) else {
        return false;
    };
    is.immunity = Immunity::default();
    scene.sector = Sector::Forest;
    scene.flags = RoomFlags::default();
    scene.kinds = Kinds::None;
    let mut own = scene.people[0].clone().in_shape_of(KINDS[3].0);
    own.is_also(Class::Druid, 30);
    scene.people[0] = Person {
        position: Position::Standing,
        hit_points: 1000,
        mana: 1000,
        affected: AffectFlags::default(),
        under: Vec::new(),
        grown: Vec::new(),
        follows: None,
        fights: Some(enemy),
        falls: None,
        knows: vec![(Skill::AnimalSummoning, 95)],
        ..own
    };
    true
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
        "it calls what does not exist",
    ];
    let druid = (
        Compiled::DruidGuildmasters,
        all[&Compiled::DruidGuildmasters],
    );
    let turns = agree(&expected, 6000, move |g| {
        let (mut scene, seed) = occasion(g);
        has_consequences(g, &mut scene);
        if rarely(g, 40) && can_only_call(&mut scene) {
            return (druid, (scene, seed));
        }
        let chosen = *g.pick(&here);
        if chosen.0 == Compiled::GateProc {
            // An unpaired gate is extracted. Give it no player or descriptor, as in the game.
            scene.people[0] = scene.people[0].clone().of_kind(KINDS[0].0);
            scene.people[0].is_away = true;
        }
        (chosen, (scene, seed))
    });
    assert!(turns.len() == HERE && turns.values().all(|times| *times > 20));
}

/// Whom a guard goes for in peace, and who comes when one calls. Among all the others few have the chance.
#[test]
fn a_guard_does_what_it_does_in_the_server() {
    let expected = [
        "it goes for the undead",
        "it goes for a killer",
        "it saves the good",
        "it calls whoever listens",
        "it calls those in the room",
        "whoever hunts already stays",
        SENT[0],
        SENT[1],
        SENT[2],
        SENT[3],
    ];
    let all = all();
    let guards = [
        Compiled::Cityguard,
        Compiled::SultanGuard,
        Compiled::MordGuard,
    ];
    let guards = guards.map(|guard| (guard, all[&guard]));
    agree(&expected, 2000, move |g| {
        let (mut scene, seed) = occasion(g);
        if rarely(g, 2) {
            scene.people[0].fights = None;
            scene.people[0].falls = None;
        }
        for other in &mut scene.people[1..] {
            other.kills = rarely(g, 6);
        }
        for kind in FELLOWS {
            let fellow = crate::spells::person(g, &scene.people);
            // Whoever fights or hunts already does not come.
            let is_free = !rarely(g, 4);
            let is_here = fellow.place == Place::Here;
            scene.people.push(Person {
                follows: None,
                flees: false,
                fights: (!is_free && is_here).then_some(0),
                hunts: (!is_free && !is_here).then_some(0),
                ..fellow.of_kind(kind)
            });
        }
        gives_each_flag_once(&mut scene.people);
        (*g.pick(&guards), (scene, seed))
    });
}

/// What comes up when one of [`FELLOWS`] is sent out.
const SENT: [&str; 4] = [
    "the first guard of Sanctuary comes",
    "the second guard of Sanctuary comes",
    "the first guard of the sultan comes",
    "the second guard of the sultan comes",
];

/// What a mage of this kind casts, by the number that is drawn up to its level: `magic_user2`.
const CAST: [&str; 12] = [
    "'Chill Touch'",
    "'Shocking Grasp'",
    "'Frost Cloud'",
    "'Burning Hands'",
    "'Dispel Magic'",
    "'Acid Blast'",
    "'electrocute'",
    "'Fire Wind'",
    "'Electric Fire'",
    "'Flamestrike'",
    "'Fireball'",
    "'Lava Storm'",
];

/// Among all the others nearly every mage has a level at which it draws the same.
#[test]
fn a_mage_casts_what_it_casts_in_the_server() {
    let mage = (Compiled::MagicUser2, all()[&Compiled::MagicUser2]);
    agree(&CAST, 2000, move |g| {
        let (mut scene, seed) = occasion(g);
        has_a_level(&mut scene.people[0], g.int(6..=40));
        for enemy in &mut scene.people[1..] {
            if rarely(g, 2) {
                enemy.affected = enemy.affected.with(AffectFlags::SANCTUARY);
            }
        }
        gives_each_flag_once(&mut scene.people);
        (mage, (scene, seed))
    });
}

/// Among all the others hardly anybody who fights more than one is just at the level for the spell that they
/// have for that.
#[test]
fn a_caster_casts_what_its_level_lets_it_in_the_server() {
    let casters = [
        Compiled::Acidcaster,
        Compiled::Poisoncaster,
        Compiled::Coldcaster,
        Compiled::Firecaster,
        Compiled::Eleccaster,
    ];
    let all = all();
    let casters = casters.map(|caster| (caster, all[&caster]));
    let expected = ["more than one fights it", "it does something to its enemy"];
    agree(&expected, 1500, move |g| {
        let (mut scene, seed) = occasion(g);
        has_a_level(&mut scene.people[0], g.int(1..=60));
        for other in &mut scene.people[1..] {
            if other.place == Place::Here && other.fights.is_none() && rarely(g, 2) {
                other.fights = Some(0);
            }
        }
        (*g.pick(&casters), (scene, seed))
    });
}

/// It stands, and is a player in a shape, who alone can have any level here.
fn has_a_level(own: &mut Person, level: u8) {
    own.falls = None;
    own.position = Position::Standing;
    own.classes = Classes::default();
    own.is_also(Class::Mage, level);
}

/// Among all the others hardly any thief is noticed.
#[test]
fn a_thief_takes_what_it_takes_in_the_server() {
    let expected = [
        "it takes gold",
        "it is noticed",
        "it has no room for more gold",
    ];
    let thief = (Compiled::Thief, all()[&Compiled::Thief]);
    agree(&expected, 1000, move |g| {
        let (mut scene, seed) = occasion(g);
        let own = &mut scene.people[0];
        own.fights = None;
        own.falls = None;
        own.position = Position::Standing;
        own.gold = *g.pick(&[0, 1000, MOST - 1]);
        if own.is_shape() {
            // The higher its level, the less is it noticed.
            own.classes
                .levels
                .0
                .iter_mut()
                .for_each(|level| *level = (*level).min(1));
        }
        for victim in &mut scene.people[1..] {
            victim.gold = *g.pick(&[9, 1000, MOST]);
        }
        (thief, (scene, seed))
    });
}

/// The others seldom find a corpse.
#[test]
fn a_dog_eats_what_it_eats_in_the_server() {
    let expected = [
        "it eats a corpse",
        "something was in the corpse",
        "there is no corpse",
    ];
    let dog = (Compiled::Fido, all()[&Compiled::Fido]);
    agree(&expected, 1000, move |g| {
        let (mut scene, seed) = occasion(g);
        for _ in 0..g.int(0..=2) {
            let place = *g.weighted(&[(4, Place::Here), (1, Place::Near)]);
            scene.things.push(Thing::new(At::OnTheFloor(place), CORPSE));
            for _ in 0..g.int(0..=2) {
                let corpse = At::Inside(scene.things.len() - 1);
                scene.things.push(Thing::new(corpse, ItemNumber::NONE));
            }
        }
        (dog, (scene, seed))
    });
}

type Occasion = ((Compiled, MonsterNumber), (Scene, u64));

/// So many turns are the same in both servers, but for those that need what is missing here. Says how often
/// each procedure had one.
fn agree(
    expected: &[&str],
    cases: u64,
    occasions: impl Fn(&mut Source) -> Occasion + Send + Sync + 'static,
) -> BTreeMap<Compiled, u32> {
    let mut server = rig();
    let mut turns: BTreeMap<Compiled, u32> = BTreeMap::new();
    let mut missing: u32 = 0;
    reaches(
        expected,
        cases,
        occasions,
        |((procedure, kind), (scene, seed))| {
            let (theirs, is_all) = scene.server_turns(&mut server, kind, seed);
            let Some(ours) = scene.ours_turns(kind, seed) else {
                missing += 1;
                return;
            };
            for outcome in what_came(&scene, &theirs) {
                if expected.contains(&outcome) {
                    cover(true, outcome);
                }
            }
            *turns.entry(procedure).or_default() += 1;
            assert_eq!(ours, (theirs, is_all), "{procedure:?}");
        },
    );
    let compared: u32 = turns.values().sum();
    println!("{turns:?}, and {missing} of {compared} needed what is missing");
    assert!(
        missing < compared / 8,
        "too few are compared: {missing} needed what is missing"
    );
    turns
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
    let inside = (scene.things.iter()).filter(|thing| matches!(thing.at, At::Inside(_)));
    let attackers = scene.people.iter().filter(|other| other.fights == Some(0));
    let cannot_move = own.affected.has(AffectFlags::PARALYSIS);
    let lies = own.falls.is_some() && !cannot_move;
    let comes = FELLOWS.map(|kind| {
        let mut all = scene.people.iter().zip(&seen.people);
        all.any(|(is, after)| is.body == Body::OfKind(kind) && after.roams)
    });
    let casts = CAST.map(|spell| (spell, reads(spell)));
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
            "it calls what does not exist",
            { seen.events.iter() }.any(|event| {
                matches!(event, Event::Logged(text) if text.contains("bad mob vnum in ansum"))
            }),
        ),
        ("it goes for the undead", reads("EVIL!!!")),
        ("it goes for a killer", reads("MURDERER!!!")),
        ("it saves the good", reads("PROTECT THE INNOCENT")),
        ("it calls whoever listens", reads("I am in need of thy aid")),
        ("it calls those in the room", reads("I need thy aid")),
        (
            "whoever hunts already stays",
            reads("thy aid") && scene.people.iter().any(|other| other.hunts.is_some()),
        ),
        ("it eats a corpse", reads("devours a corpse")),
        (
            "something was in the corpse",
            seen.things.iter().filter(|thing| thing.at[0] == -3).count() < inside.count(),
        ),
        (
            "there is no corpse",
            scene.things.iter().all(|thing| thing.number != CORPSE),
        ),
        ("it takes gold", seen.people[0].gold > own.gold.into()),
        ("it is noticed", reads("hands in your wallet")),
        (
            "it has no room for more gold",
            own.gold < MOST && seen.people[0].gold == i64::from(MOST),
        ),
    ]
    .into_iter()
    .chain(SENT.into_iter().zip(comes))
    .chain(casts)
    .filter_map(|(outcome, is_so)| is_so.then_some(outcome))
    .collect()
}
