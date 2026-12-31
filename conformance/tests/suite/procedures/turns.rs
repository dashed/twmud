//! What the procedures of monsters do by themselves, every thirty pulses and in the rounds of a fight, with
//! those of the server beside `game::monsters::procedures::turn`.

use std::collections::BTreeMap;

use conformance::inventory::behavior::{Observation, shows_behaviors};
use conformance::inventory::list as inventory_list;
use conformance::properties::turns::{self, CAST, SENT};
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

/// Every listed procedure. The keeper is assigned separately by the shops.
const HERE: usize = 105;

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

/// Exact `inventory.tsv` name for a compiled monster special procedure.
fn inventory_name(procedure: Compiled) -> String {
    let wanted = format!("{procedure:?}").to_lowercase();
    inventory_list()
        .into_iter()
        .find(|row| row.kind == "mob special" && row.name.replace('_', "").to_lowercase() == wanted)
        .unwrap_or_else(|| panic!("no mob special row for {procedure:?}"))
        .name
}

fn turn_summary((seen, took): &(Seen, bool)) -> String {
    format!(
        "took={took};events={};drawn={}",
        seen.events.len(),
        seen.drawn
    )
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

/// Exactly one example for every possible draw of the liar, then the
/// sentry at both sides of each cutoff and with someone else in the way.
fn in_the_labyrinth(all: &BTreeMap<Compiled, MonsterNumber>) {
    use conformance::world::Seeded;
    use game::random::Random;
    let mut server = rig();
    let visitor = |level| {
        let mut p = crate::spells::somebody();
        has_a_level(&mut p, level);
        // No saving throw can spare them here.
        p.saving_throws = [30; 5];
        p
    };
    let liar = all[&Compiled::TempleLabrynthLiar];
    let room = crate::spells::in_a_field(vec![visitor(10).into_monster(), visitor(11)]);
    for advice in 0..=15 {
        let seed = (0..256)
            .find(|seed| Seeded::new(*seed).number(0, 15) == advice)
            .expect("a seed for every draw");
        let (seen, took) = room.server_turns(&mut server, liar, seed);
        let lines = seen
            .events
            .iter()
            .filter(|e| matches!(e, Event::Says(_)))
            .count();
        assert_eq!(
            (took, lines, seen.drawn),
            (true, if advice == 14 { 2 } else { 1 }, 1)
        );
        assert_eq!(room.ours_turns(liar, seed), Some((seen, took)));
    }
    let sentry = all[&Compiled::TempleLabrynthSentry];
    let guard = Person {
        fights: Some(1),
        ..visitor(24).into_monster()
    };
    let seated = Person {
        position: Position::Sitting,
        ..visitor(11)
    };
    let hidden = Person {
        affected: AffectFlags::INVISIBLE,
        ..visitor(11)
    };
    let young = visitor(10);
    let first = visitor(11);
    for (who, people, hits, lines, taken) in [
        (
            guard.clone(),
            vec![first.clone(), young.clone(), hidden],
            vec![1; 4],
            3,
            true,
        ),
        (guard.clone(), vec![young], vec![0; 4], 2, true),
        (guard.clone(), vec![first.clone(), seated], vec![], 1, true),
        (
            guard.clone(),
            vec![Person {
                hit_points: 1,
                ..first.clone()
            }],
            vec![1],
            1,
            true,
        ),
        (
            guard.clone(),
            vec![Person {
                shield: Shield::Kills,
                ..first.clone()
            }],
            vec![1],
            1,
            true,
        ),
        (
            Person {
                falls: Some(Position::Sitting),
                ..guard.clone()
            },
            vec![first.clone()],
            vec![],
            0,
            false,
        ),
        (
            Person {
                affected: AffectFlags::SILENCE,
                ..guard
            },
            vec![first],
            vec![],
            0,
            false,
        ),
    ] {
        let mut scene = crate::spells::in_a_field(vec![who]);
        scene.people.extend(people);
        let (seen, took) = scene.server_turns(&mut server, sentry, 0);
        let shots: Vec<_> = seen
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Hurt { by: 0, who, .. } => Some(*who),
                _ => None,
            })
            .collect();
        let said = seen
            .events
            .iter()
            .filter(|e| matches!(e, Event::Says(_)))
            .count();
        assert_eq!((shots, said, took), (hits, lines, taken));
        assert_eq!(scene.ours_turns(sentry, 0), Some((seen, took)));
    }
}

/// Who picks up what on the floor, and which of those things is worn.
/// A helmet, a weapon, a medal nobody can take, a ten-coin apple and
/// a five hundred coin keg all come from the shipped file.
fn janitor(all: &BTreeMap<Compiled, MonsterNumber>) {
    use conformance::spells::Does;
    use game::slot::Slot;
    use game::world::flags::ItemFlags;

    let mut server = rig();
    let kind = all[&Compiled::Janitor];
    let floor = |number| Thing::new(At::OnTheFloor(Place::Here), ItemNumber(number));
    let mut janitor = crate::spells::somebody();
    has_a_level(&mut janitor, 10);
    let janitor = janitor.into_monster();
    let asleep = Person {
        position: Position::Sleeping,
        ..janitor.clone()
    };
    let fights = Person {
        fights: Some(1),
        ..janitor.clone()
    };
    let vanished = Thing {
        program: Some(Does::Vanish),
        ..floor(1)
    };
    let unsuitable = Thing {
        flags: ItemFlags::ANTI_NEUTRAL,
        ..floor(1)
    };
    let unseen = Thing {
        flags: ItemFlags::INVISIBLE,
        ..floor(1)
    };
    let carries = Some(-1);
    let on = Some(Slot::Head.number() as i64);
    for (who, things, number, used, where_after) in [
        (
            janitor.clone(),
            vec![floor(1), floor(17), floor(19)],
            1,
            true,
            on,
        ),
        (janitor.clone(), vec![floor(1), floor(3)], 3, true, carries),
        (
            janitor.clone(),
            vec![floor(17), floor(19)],
            17,
            false,
            Some(-2),
        ),
        (janitor.clone(), vec![floor(544)], 544, true, carries),
        (fights, vec![floor(712)], 712, true, carries),
        (asleep, vec![floor(1)], 1, false, Some(-2)),
        (janitor.clone(), vec![unsuitable], 1, true, carries),
        (janitor.clone(), vec![unseen], 1, true, carries),
        (janitor, vec![vanished], 1, true, None),
    ] {
        let mut scene = crate::spells::in_a_field(vec![who, crate::spells::somebody()]);
        scene.things = things;
        let (seen, took) = scene.server_turns(&mut server, kind, 0);
        let after = seen
            .things
            .iter()
            .find(|t| t.number == number)
            .map(|t| t.at[0]);
        assert_eq!((took, after), (used, where_after));
        assert_eq!(scene.ours_turns(kind, 0), Some((seen, took)));
    }
}

/// Only the newer corpse is touched. Vary which comes first inside
/// and what happens as the troll puts on the helmet.
fn troll(all: &BTreeMap<Compiled, MonsterNumber>) {
    use conformance::spells::Does;
    use game::slot::Slot;
    let mut server = rig();
    let kind = all[&Compiled::LoneTroll];
    let mut troll = crate::spells::somebody();
    has_a_level(&mut troll, 18);
    let mut room = crate::spells::in_a_field(vec![troll.into_monster(), crate::spells::somebody()]);
    let floor = At::OnTheFloor(Place::Here);
    for helmet_first in [false, true] {
        for program in [None, Some(Does::Vanish), Some(Does::DropAll)] {
            let mut scene = room.clone();
            scene.things = vec![
                Thing::new(floor, CORPSE),
                Thing::new(At::Inside(0), ItemNumber(8)),
                Thing::new(floor, CORPSE),
                Thing::new(At::Inside(2), ItemNumber(19)),
                Thing {
                    program,
                    ..Thing::new(At::Inside(2), ItemNumber(1))
                },
                Thing::new(At::Inside(2), ItemNumber(3)),
            ];
            if helmet_first {
                scene.things.swap(4, 5);
            }
            let (seen, took) = scene.server_turns(&mut server, kind, 0);
            let at = |number| {
                seen.things
                    .iter()
                    .find(|t| t.number == number)
                    .map(|t| t.at)
            };
            let corpses = seen
                .things
                .iter()
                .filter(|t| t.number == i64::from(CORPSE.0))
                .count();
            let floor = Some([-2, Place::Here.room().0]);
            let drops = program == Some(Does::DropAll) && !helmet_first;
            let vanished = program == Some(Does::Vanish);
            assert!(took);
            assert_eq!(corpses, 1);
            assert_eq!(at(8), Some([-3, 0]));
            assert_eq!(at(19), floor);
            assert_eq!(
                at(1),
                (!vanished).then_some([Slot::Head.number() as i64, 0])
            );
            assert_eq!(at(3), if drops { floor } else { Some([-1, 0]) });
            assert_eq!(scene.ours_turns(kind, 0), Some((seen, took)));
        }
    }
    room.people[0].fights = Some(1);
    room.things.push(Thing::new(floor, CORPSE));
    let (seen, took) = room.server_turns(&mut server, kind, 0);
    assert!(!took);
    assert_eq!(room.ours_turns(kind, 0), Some((seen, took)));
}

/// The second move teaches bash but attempts trip. A fighter that
/// never learned trip spends nothing. One that knows it tries it.
fn fighter_moves(all: &BTreeMap<Compiled, MonsterNumber>) {
    use conformance::world::Seeded;
    use game::random::Random;
    use game::slot::Slot;
    use game::world::flags::MonsterFlags;
    let mut server = rig();
    let mut monster = crate::spells::somebody();
    has_a_level(&mut monster, 18);
    let mut monster = monster.into_monster();
    monster.fights = Some(1);
    let field = |actor| crate::spells::in_a_field(vec![actor, crate::spells::somebody()]);
    let seed_for = |roll, rage: Option<bool>| {
        (0..4096)
            .find(|seed| {
                let mut draws = Seeded::new(*seed);
                draws.number(1, 4) == roll
                    && rage.is_none_or(|yes| (draws.number(1, 15) == 5) == yes)
            })
            .expect("a seed for the move")
    };
    for procedure in [Compiled::Flame, Compiled::Jabberwocky] {
        let kind = all[&procedure];
        for trained in [false, true] {
            let mut actor = monster.clone();
            if trained {
                actor.knows = vec![(Skill::Trip, 90)];
            }
            let scene = field(actor);
            let seed = seed_for(2, None);
            let (seen, took) = scene.server_turns(&mut server, kind, seed);
            assert!(took);
            assert_eq!(seen.people[0].moves, if trained { 90 } else { 100 });
            assert!(seen.known.contains(&[0, Skill::Bash.number().into(), 82]));
            assert_eq!(scene.ours_turns(kind, seed), Some((seen, took)));
        }
        // A fighter with empty hands learns disarm better. A lesson already taken stays.
        for (armed, taught, expected) in [(false, false, 132), (true, false, 82), (true, true, 47)]
        {
            let mut actor = monster.clone();
            if taught {
                actor.knows = vec![(Skill::Disarm, 47)];
            }
            let mut scene = field(actor);
            if armed {
                let sword = Thing::new(At::Worn(0, Slot::Wielded), ItemNumber(3022));
                scene.things.push(sword);
            }
            let seed = seed_for(3, None);
            let (seen, took) = scene.server_turns(&mut server, kind, seed);
            assert!(took);
            let lesson = [0, Skill::Disarm.number().into(), expected];
            assert!(seen.known.contains(&lesson));
            assert_eq!(scene.ours_turns(kind, seed), Some((seen, took)));
        }
        let shy = Person {
            nature: MonsterFlags::WIMPY,
            ..monster.clone()
        };
        let asleep = Person {
            falls: Some(Position::Sleeping),
            ..monster.clone()
        };
        for (actor, seed) in [
            (shy.clone(), seed_for(1, Some(false))),
            (shy, seed_for(1, Some(true))),
            (monster.clone(), seed_for(1, None)),
            (monster.clone(), seed_for(3, None)),
            (monster.clone(), seed_for(4, None)),
            (asleep, seed_for(4, None)),
        ] {
            let scene = field(actor);
            let (seen, took) = scene.server_turns(&mut server, kind, seed);
            assert!(took);
            assert_eq!(scene.ours_turns(kind, seed), Some((seen, took)));
        }
    }
}

/// On either side of zero the slatherer gets a different amount back.
/// The comparison includes position, silence when full and both readers.
fn regeneration(all: &BTreeMap<Compiled, MonsterNumber>) {
    let mut server = rig();
    let kind = all[&Compiled::Regenerator];
    let other = crate::spells::somebody;
    for (has, most, after) in [
        (-1, 100, 4),
        (0, 100, 20),
        (1, 100, 21),
        (5, 100, 25),
        (6, 100, 22),
        (1, 24, 6),
        (90, 100, 95),
        (99, 100, 100),
        (100, 100, 100),
        (101, 100, 101),
    ] {
        let mut actor = other();
        has_a_level(&mut actor, 40);
        let mut actor = actor.into_monster();
        actor.hit_points = has;
        actor.most.hit_points = most;
        actor.fights = (has == 6).then_some(1);
        let scene = crate::spells::in_a_field(vec![actor, other()]);
        let (seen, took) = scene.server_turns(&mut server, kind, 0);
        assert_eq!((seen.people[0].hit_points, took), (after, has < most));
        assert_eq!(scene.ours_turns(kind, 0), Some((seen, took)));
    }
}

/// Number twenty-five comes, and number twenty-six does not.
/// Some are in another room. A different kind there does not count.
fn replicants() {
    use conformance::spells::REPLICANTS;
    let mut server = rig();
    let other = crate::spells::somebody;
    for (i, kind) in REPLICANTS.into_iter().enumerate() {
        let one = other().of_kind(kind);
        let another = REPLICANTS[(i + 1) % REPLICANTS.len()];
        for (total, wounded, comes) in [
            (1, false, false),
            (1, true, true),
            (24, true, true),
            (25, true, false),
        ] {
            let mut first = one.clone();
            first.moves = 7;
            first.mana = 3;
            first.gold = 42;
            if wounded {
                first.hit_points = 1;
            }
            let before = first.hit_points;
            let mut room = crate::spells::in_a_field(vec![first, other()]);
            let away = |person| Person {
                place: Place::Far,
                is_away: true,
                ..person
            };
            room.people.extend((1..total).map(|_| away(one.clone())));
            room.people.push(away(other().of_kind(another)));
            if total == 24 {
                // A player in that shape leaves the slot free.
                room.people.push(away(other().in_shape_of(kind)));
            }
            let seed = 31;
            let (seen, took) = room.server_turns(&mut server, kind, seed);
            assert_eq!((seen.built.len(), took), (usize::from(comes), comes));
            if comes {
                assert_eq!(seen.built[0].kind, i64::from(kind.0));
            }
            let after = if comes { one.most.hit_points } else { before };
            assert_eq!(seen.people[0].hit_points, i64::from(after));
            assert_eq!((seen.people[0].mana, seen.people[0].moves), (3, 7));
            assert_eq!(room.ours_turns(kind, seed), Some((seen, took)));
        }
    }
}

/// A procedure does the same as in the server, to everybody, with the same random numbers, and everybody
/// reads the same. It says the same about whether that was all of the monster's turn.
#[test]
fn each_procedure_does_in_its_turn_what_it_does_in_the_server() {
    let all = all();
    replicants();
    regeneration(&all);
    fighter_moves(&all);
    janitor(&all);
    troll(&all);

    in_the_labyrinth(&all);

    // A monster of a kind in the usual generator begins with all its hit points.
    // A wounded one can blink before it fights or during a fight, even if magic cannot take it away.
    let mut server = rig();
    let kind = all[&Compiled::Blink];
    for (hit, fights, held, blinks) in [
        (32, None, false, true),
        (33, None, false, false),
        (32, Some(1), true, true),
        (32, Some(1), false, true),
    ] {
        let mut dog = crate::spells::somebody();
        dog.body = Body::Monster;
        dog.hit_points = hit;
        dog.most.hit_points = 100;
        dog.fights = fights;
        let mut scene = crate::spells::in_a_field(vec![dog, crate::spells::somebody()]);
        if held {
            scene.flags = RoomFlags::NO_TRAVEL_OUT;
        }
        let (seen, took) = scene.server_turns(&mut server, kind, 12);
        let told = seen
            .events
            .iter()
            .any(|e| matches!(e, Event::Reads { who: 1, text } if text.contains(" blinks!")));
        assert_eq!((told, took), (blinks, blinks));
        assert_eq!(scene.ours_turns(kind, 12), Some((seen, took)));
    }
    // The first blocker has no post. A resting guild guard gets up on
    // its turn even without an enemy. The hound of Hades stays down.
    let guard = Person {
        position: Position::Resting,
        is_away: true,
        ..crate::spells::somebody().of_kind(KINDS[0].0)
    };
    let field = crate::spells::in_a_field(vec![guard]);
    for (number, rises) in [(1172, false), (3027, true), (3032, true), (13757, false)] {
        let kind = MonsterNumber(number);
        assert_eq!(listed(kind), Some(Compiled::Blocker));
        let (seen, took) = field.server_turns(&mut server, kind, 12);
        assert_eq!(took, rises, "{number}");
        assert_eq!(seen.people[0].position == Position::Standing as i64, rises);
        assert_eq!(field.ours_turns(kind, 12), Some((seen, took)), "{number}");
    }
    drop(server);

    let here: Vec<_> = all
        .iter()
        .map(|(&procedure, &kind)| (procedure, kind))
        .collect();
    assert_eq!(here.len() + 1, Compiled::ALL.len());
    assert_eq!(here.len(), HERE);
    let druid = (
        Compiled::DruidGuildmasters,
        all[&Compiled::DruidGuildmasters],
    );
    let schedule = here.clone();
    let draw = move |g: &mut Source, requested: Option<(Compiled, MonsterNumber)>| {
        let (mut scene, seed) = occasion(g);
        has_consequences(g, &mut scene);
        if rarely(g, 40) && can_only_call(&mut scene) {
            return (druid, (scene, seed));
        }
        let chosen = requested.unwrap_or_else(|| *g.pick(&here));
        if chosen.0 == Compiled::GateProc {
            // An unpaired gate is extracted. Give it no player or descriptor, as in the game.
            scene.people[0] = scene.people[0].clone().of_kind(KINDS[0].0);
            scene.people[0].is_away = true;
        }
        if chosen.0 == Compiled::Golgar && scene.people[0].fights.is_none() {
            // The idle caller never runs this for a player in a shape.
            let god = conformance::spells::IN_THE_CAVE[1];
            scene.people[0] = Person {
                is_away: true,
                ..scene.people[0].clone().of_kind(god)
            };
            gives_each_flag_once(&mut scene.people);
        }
        if chosen.0 == Compiled::Shaman && matches!(scene.kinds, Kinds::None) {
            // The shaman's world, as shipped, has the kind it summons.
            scene.kinds = Kinds::Some;
        }
        if chosen.0 == Compiled::Lattimore {
            scene.people[0] = Person {
                is_away: true,
                ..scene.people[0].clone().of_kind(chosen.1)
            };
            gives_each_flag_once(&mut scene.people);
        }
        if chosen.0 == Compiled::Ghostsoldier {
            // The guard recognises itself by the procedure of its kind.
            let actor = scene.people[0].clone();
            scene.people[0] = if actor.is_shape() {
                actor.in_shape_of(chosen.1)
            } else {
                actor.of_kind(chosen.1)
            };
            gives_each_flag_once(&mut scene.people);
        }
        if chosen.0 == Compiled::Replicant {
            // The procedure asks for the kind the actor actually is.
            let kind = *g.pick(&conformance::spells::REPLICANTS);
            let actor = scene.people[0].clone();
            let shape = actor.is_shape();
            let mut actor = if shape {
                actor.in_shape_of(kind)
            } else {
                actor.of_kind(kind)
            };
            if !rarely(g, 4) {
                actor.hit_points = 1;
            }
            scene.people[0] = actor;
            gives_each_flag_once(&mut scene.people);
        }
        (chosen, (scene, seed))
    };
    let ordinary = draw.clone();
    let (mut turns, mut observed) = agree_with_observations(
        turns::EACH,
        "procedures::turns::each_procedure_does_in_its_turn_what_it_does_in_the_server",
        move |g| ordinary(g, None),
    );

    // Keep every broad draw and its checks. If a kind is still short,
    // ask for more of that kind on a fixed stream of ordinary scenes.
    // Only successful comparisons count towards the minimum.
    let mut extra = None;
    for choice in schedule {
        let count = turns.entry(choice.0).or_default();
        for seed in 1..=256 {
            if *count > 20 {
                break;
            }
            let (which, (scene, cast)) = draw(&mut Source::new(seed, 30), Some(choice));
            if which != choice {
                continue;
            }
            let server = extra.get_or_insert_with(rig);
            let (theirs, ours) = compared_turn_both(server, which, &scene, cast);
            record_turn_observation(
                &mut observed,
                "procedures::turns::each_procedure_does_in_its_turn_what_it_does_in_the_server",
                which,
                &theirs,
                &ours,
            );
            *count += 1;
        }
    }
    assert!(turns.len() == HERE && turns.values().all(|times| *times > 20));
    let observations: Vec<Observation> = observed.into_values().collect();
    assert_eq!(observations.len(), HERE);
    shows_behaviors(
        "procedures::turns::each_procedure_does_in_its_turn_what_it_does_in_the_server",
        &observations,
    );
}

/// Only a soldier the captain can see blocks the call. The soldiers
/// of the shipped world arrive invisible, and a lieutenant lacks "gds".
fn captain() {
    use conformance::spells::{OUTPOST, Turns};

    let [soldier, lieutenant, leader] = OUTPOST;
    let other = crate::spells::somebody;
    let troop = |kind| Person {
        is_away: true,
        ..other().of_kind(kind)
    };
    let commander = troop(leader);
    let watchful = Person {
        affected: commander.affected.with(AffectFlags::DETECT_INVISIBLE),
        ..commander.clone()
    };
    let asleep = Person {
        position: Position::Sleeping,
        ..commander.clone()
    };
    let seated = Person {
        falls: Some(Position::Sitting),
        fights: Some(1),
        ..watchful.clone()
    };
    let field = |captain, guard| {
        let mut scene = crate::spells::in_a_field(vec![
            captain,
            other(),
            Person {
                place: Place::Near,
                ..other()
            },
            Person {
                place: Place::Far,
                ..other()
            },
            Person {
                place: Place::Far,
                ..troop(guard)
            },
        ]);
        scene.flags = RoomFlags::PEACEFUL.with(RoomFlags::SILENCE);
        scene
    };
    for (actor, fellow, takes_turn, calls) in [
        (asleep, soldier, false, false),
        (watchful.clone(), soldier, false, false),
        (seated, soldier, true, false),
        (watchful, lieutenant, true, true),
    ] {
        let scene = field(actor, fellow);
        let mut both = Turns::new(&scene, rig());
        both.outpost();
        both.hour(22);
        let (seen, took) = both.acts(0, leader, 0);
        assert_eq!((took, !seen.built.is_empty()), (takes_turn, calls));
    }
    let scene = field(commander, soldier);
    let mut both = Turns::new(&scene, rig());
    for hour in [21, 23] {
        both.hour(hour);
        let (seen, took) = both.acts(0, leader, 0);
        assert!(!took && seen.built.is_empty());
    }
    let mut first = false;
    let mut last = false;
    let mut ranks = [false; 2];
    for seed in 0..24 {
        both.reset();
        both.outpost();
        both.hour(22);
        let (seen, took) = both.acts(0, leader, seed);
        let reads = |reader, part: &str| {
            seen.events
                .iter()
                .any(|e| matches!(e,Event::Reads{who,text} if *who==reader && text.contains(part)))
        };
        assert!(took && reads(1, "Awaken my soldiers!") && reads(1, "very, very afraid."));
        assert!(!reads(2, "Awaken my soldiers!"));
        let cry = "strange cry";
        assert!(reads(1, cry) && reads(2, cry) && !reads(3, cry));
        let arrivals = &seen.people[scene.people.len()..];
        for (one, built) in arrivals.iter().zip(&seen.built) {
            assert!(matches!(one.room, Some(0 | 21277..=21332)));
            first |= one.room == Some(0);
            last |= one.room == Some(21332);
            ranks[0] |= built.kind == 21138;
            ranks[1] |= built.kind == 21139;
        }
        if first && last && ranks == [true, true] {
            return;
        }
    }
    panic!("both ranks and the ends of the route");
}

/// Only the soldiers leave at dawn. They can strike a hidden
/// player but will pass over their captain.
fn soldiers() {
    use conformance::spells::{OUTPOST, Turns};
    use conformance::world::Seeded;
    use game::random::Random;
    use game::world::number::Direction;

    let [soldier, lieutenant, captain] = OUTPOST;
    let other = crate::spells::somebody;
    let troop = |kind| Person {
        is_away: true,
        ..other().of_kind(kind)
    };
    let room = crate::spells::in_a_field;
    let hit = |after: &Seen| {
        after.events.iter().find_map(|e| match e {
            Event::Struck { by: 0, who, .. } => Some(*who),
            _ => None,
        })
    };
    let visitor = Person {
        race: 4,
        alignment: -1000,
        ..other()
    };
    let hidden = Person {
        affected: AffectFlags::INVISIBLE,
        ..visitor.clone()
    };
    let god = Person {
        is_god: true,
        alignment: 1000,
        ..visitor.clone()
    };
    let captain = Person {
        alignment: 900,
        ..troop(captain)
    };
    let excluded = Person {
        race: 3,
        alignment: 800,
        ..other()
    };
    let mut scene = room(vec![
        Person {
            position: Position::Sleeping,
            ..troop(soldier)
        },
        visitor.clone(),
        hidden,
        captain,
        excluded,
        god,
        troop(lieutenant),
    ]);
    for (hour, flags, wanted, shouts) in [
        (4, RoomFlags::default(), Some(2), true),
        (22, RoomFlags::SILENCE, Some(2), false),
        (23, RoomFlags::PEACEFUL, None, false),
    ] {
        scene.flags = flags;
        let mut both = Turns::new(&scene, rig());
        both.hour(hour);
        let (seen, took) = both.acts(0, soldier, 0);
        let cried = seen
            .events
            .iter()
            .any(|e| matches!(e,Event::Reads{who:2,text} if text.contains("unholy scream")));
        assert_eq!(
            (hit(&seen), took, cried),
            (wanted, wanted.is_some(), shouts)
        );
    }
    let busy = Person {
        fights: Some(1),
        ..troop(lieutenant)
    };
    let mut scene = room(vec![busy, visitor]);
    let mut both = Turns::new(&scene, rig());
    assert_eq!(hit(&both.acts(0, lieutenant, 0).0), Some(1));
    drop(both);
    scene.flags = RoomFlags::PEACEFUL;
    let mut both = Turns::new(&scene, rig());
    assert!(!both.acts(0, lieutenant, 0).1);
    for hour in [5, 21] {
        both.reset();
        both.hour(hour);
        let (seen, took) = both.acts(0, lieutenant, 0);
        assert!(took && seen.people[0].room.is_none() && seen.fights.is_empty());
        assert!(
            seen.events
                .iter()
                .any(|e| matches!(e,Event::Reads{who:1,text} if text.contains("slowly fades")))
        );
    }

    // Only the master they see draws them away. Otherwise
    // they rise and call for help across the silence.
    let seed = (0..128)
        .find(|seed| Seeded::new(*seed).number(1, 6) == 1)
        .unwrap();
    for (friend, blind) in [(soldier, true), (lieutenant, true), (soldier, false)] {
        let guard = Person {
            falls: Some(Position::Sitting),
            fights: Some(2),
            ..troop(lieutenant)
        };
        let pet = Person {
            follows: Some(1),
            ..other().into_monster()
        };
        let away = Person {
            place: Place::Near,
            ..troop(friend)
        };
        let mut scene = room(vec![guard, other(), pet, away]);
        if blind {
            scene.people[0].affected = scene.people[0].affected.with(AffectFlags::BLIND);
        }
        scene.flags = RoomFlags::SILENCE;
        let mut both = Turns::new(&scene, rig());
        both.exit(
            Place::Near.room(),
            Direction::East,
            Place::Here.room(),
            Default::default(),
        );
        let (seen, took) = both.acts(0, lieutenant, seed);
        assert!(took);
        assert_eq!(hit(&seen), (!blind).then_some(1));
        assert_eq!(both.sought(3), blind.then_some(2));
    }
}

/// A guard can try even when rescue itself refuses. It learns on
/// the first try, but a player in that shape never learns by this.
fn rescue() {
    use conformance::world::Seeded;
    use game::pulse::ROUND;
    use game::random::Random;

    let mut server = rig();
    let kind = all()[&Compiled::Cityguard];
    let mut both = |scene: &Scene, roll, knows, strikes| {
        let seed = (0..4096)
            .find(|seed| Seeded::new(*seed).number(1, 101) == roll)
            .unwrap();
        let reply = scene.server_turns(&mut server, kind, seed);
        assert!(
            scene.ours_turns(kind, seed).as_ref() == Some(&reply),
            "a guard, roll {roll}"
        );
        let (seen, did) = reply;
        assert_eq!(did, strikes);
        assert!(
            seen.known
                .contains(&[0, Skill::Rescue.number().into(), knows])
        );
        seen
    };
    let other = crate::spells::somebody;
    let guard = |level| {
        let mut own = other();
        has_a_level(&mut own, level);
        Person {
            is_away: true,
            hit_points: 100,
            ..own.into_monster()
        }
    };
    let friend = Person {
        hit_points: 100,
        fights: Some(2),
        ..other()
    };
    let attacker = Person {
        alignment: -100,
        fights: Some(1),
        ..guard(10)
    };
    let room = crate::spells::in_a_field(vec![guard(20), friend, attacker]);
    let rescued = both(&room, 90, 90, false);
    assert_eq!(rescued.fights, [(0, 2), (2, 0)]);
    assert_eq!(rescued.people[0].moves, 90);
    assert_eq!(rescued.people[1].waits, i64::from(2 * ROUND));
    let failure = both(&room, 91, 90, false);
    assert_eq!(failure.fights, [(1, 2), (2, 1)]);
    assert_eq!(failure.people[0].moves, 95);
    assert_eq!(failure.people[1].waits, 0);

    let mut scene = room.clone();
    scene.people[0].knows.push((Skill::Rescue, 1));
    assert_eq!(both(&scene, 2, 1, false).people[0].moves, 95);
    scene.people[0] = guard(76);
    assert_eq!(both(&scene, 101, 255, false).people[0].moves, 90);
    scene.people[0] = guard(20);
    scene.people[0].moves = 9;
    assert_eq!(both(&scene, 1, 90, false).drawn, 0);
    scene.people[0].moves = 10;
    scene.flags = RoomFlags::SILENCE;
    assert_eq!(both(&scene, 1, 90, false).people[0].moves, 0);
    scene.flags = RoomFlags::PEACEFUL;
    assert_eq!(both(&scene, 1, 0, false).drawn, 0);

    // In a borrowed monster, the short description is that of the
    // body. The name of the one inside would find nobody here.
    let mut scene = room.clone();
    scene.people[1] = scene.people[1].clone().into_monster();
    assert_eq!(both(&scene, 1, 90, false).fights, [(0, 2), (2, 0)]);
    scene.people[1].affected = AffectFlags::INVISIBLE;
    assert_eq!(both(&scene, 1, 90, false).drawn, 0);

    let mut scene = room.clone();
    let mut player = other();
    has_a_level(&mut player, 20);
    scene.people[0] = Person {
        hit_points: 100,
        ..player.in_shape_of(KINDS[0].0)
    };
    assert_eq!(both(&scene, 1, 0, false).drawn, 0);
    scene.people[0].knows.push((Skill::Rescue, 55));
    assert_eq!(both(&scene, 55, 55, false).fights, [(0, 2), (2, 0)]);

    // The skill finds the first attacker, even if another fighter
    // was the reason the guard came to help.
    let mut scene = room.clone();
    let more = Person {
        alignment: -10,
        ..scene.people[2].clone()
    };
    scene.people.push(more.clone());
    assert_eq!(
        both(&scene, 1, 90, false).fights,
        [(0, 3), (1, 2), (2, 1), (3, 0)]
    );
    scene.people.push(more.clone());
    assert_eq!(both(&scene, 1, 90, false).drawn, 0);
    scene.people.push(more);
    let strikes = |seen: &Seen| {
        seen.events
            .iter()
            .any(|e| matches!(e, Event::Struck { by: 0, who: 2, .. }))
    };
    assert!(strikes(&both(&scene, 1, 0, true)));
    let mut scene = room;
    scene.people[1].hit_points = 101;
    assert!(strikes(&both(&scene, 1, 0, true)));
    scene.people[1].alignment = -1;
    assert_eq!(both(&scene, 1, 0, false).drawn, 0);
}

/// The cave guard watches the room even with nothing to see,
/// and only a guard or a clansman comes when called.
fn cave_guard() {
    use conformance::spells::TROGS;
    use conformance::world::Seeded;
    use game::random::Random;
    let mut server = rig();
    let kind = all()[&Compiled::Troguard];
    let other = crate::spells::somebody;
    let mut guard = other();
    has_a_level(&mut guard, 18);
    let guard = Person {
        race: 37,
        ..guard.into_monster()
    };
    let mortal = Person {
        alignment: -1000,
        ..other()
    };
    let hidden = Person {
        affected: AffectFlags::INVISIBLE,
        ..mortal.clone()
    };
    let god = Person {
        is_god: true,
        alignment: 1000,
        ..other()
    };
    let friend = Person {
        alignment: 900,
        ..guard.clone()
    };
    let sleeping = Person {
        position: Position::Sleeping,
        ..guard.clone()
    };
    let peace = RoomFlags::default();
    for (actor, flags, visitors, wanted) in [
        (
            guard.clone(),
            peace,
            vec![mortal.clone(), hidden, friend.clone(), god.clone()],
            Some(2),
        ),
        (guard.clone(), peace, vec![friend, god], None),
        (
            guard.clone(),
            RoomFlags::SILENCE,
            vec![mortal.clone()],
            Some(1),
        ),
        (
            guard.clone(),
            RoomFlags::PEACEFUL,
            vec![mortal.clone()],
            None,
        ),
        (sleeping, peace, vec![mortal], None),
    ] {
        let mut room = crate::spells::in_a_field(vec![actor]);
        room.people.extend(visitors);
        room.flags = flags;
        let (seen, took) = room.server_turns(&mut server, kind, 0);
        let hit = seen.events.iter().find_map(|e| match e {
            Event::Struck { by: 0, who, .. } => Some(*who),
            _ => None,
        });
        assert_eq!((hit, took), (wanted, wanted.is_some()));
        assert_eq!(room.ours_turns(kind, 0), Some((seen, took)));
    }
    let seed = (0..128)
        .find(|seed| Seeded::new(*seed).number(1, 6) == 1)
        .expect("a guard comes");
    for fellow in TROGS {
        let fighter = Person {
            fights: Some(1),
            ..guard.clone()
        };
        let seated = Person {
            falls: Some(Position::Sitting),
            ..fighter.clone()
        };
        let paralysed = Person {
            affected: AffectFlags::PARALYSIS,
            ..seated.clone()
        };
        let brother = Person {
            place: Place::Near,
            ..other().of_kind(fellow)
        };
        for (actor, flags, free, comes, takes_turn) in [
            (seated.clone(), peace, true, true, true),
            (seated.clone(), RoomFlags::SILENCE, true, false, true),
            (seated, peace, false, false, true),
            (paralysed, peace, true, false, false),
        ] {
            let mut fellow = brother.clone();
            if !free {
                fellow.place = Place::Here;
                fellow.fights = Some(1);
            }
            let mut room = crate::spells::in_a_field(vec![actor, other(), fellow]);
            room.flags = flags;
            let (seen, took) = room.server_turns(&mut server, kind, seed);
            assert_eq!((seen.people[2].roams, took), (comes, takes_turn));
            assert_eq!(room.ours_turns(kind, seed), Some((seen, took)));
        }
        let room = crate::spells::in_a_field(vec![fighter, other(), brother]);
        let (seen, took) = room.server_turns(&mut server, kind, seed);
        assert!(took);
        assert_eq!(room.ours_turns(kind, seed), Some((seen, took)));
    }

    // The guard leaves the game during its kick. A god would hear an
    // attempt to shout for help from a room that no longer exists.
    let mut room = crate::spells::in_a_field(vec![guard, other(), other()]);
    room.people[0].fights = Some(1);
    room.people[1].shield = Shield::Kills;
    room.people[2].is_god = true;
    let kick = 270;
    let (seen, took) = room.server_turns(&mut server, kind, kick);
    assert!(took && seen.people[0].room.is_none() && seen.people[1].room.is_some());
    assert!(
        !seen.events.iter().any(
            |e| matches!(e, Event::Reads { who: 2, text } if text.contains("non-existent room"))
        )
    );
    assert_eq!(room.ours_turns(kind, kick), Some((seen, took)));
}

/// Whom a guard goes for in peace, and who comes when one calls. Among all the others few have the chance.
#[test]
fn a_guard_does_what_it_does_in_the_server() {
    the_rounds();
    bounty_hunters();
    one_ring();
    ambush();
    golgar();
    cave_guard();
    soldiers();
    captain();
    // The guard of Rivendell has a different duty. People arrive at the
    // head of the list. A marked killer is first, a tie for evil goes last.
    let mut server = rig();
    let mut guard_obs: BTreeMap<Compiled, Observation> = BTreeMap::new();
    // Explicit AGGRESSIVE passing control: an aggressive monster in a room with a mortal player
    // independently strikes the player in both patched C++ and Rust.
    {
        let aggressive_kind = all()[&Compiled::Aggressive];
        let mut agg_mob = crate::spells::somebody().of_kind(DEVIL);
        agg_mob.fights = None;
        agg_mob.falls = None;
        agg_mob.position = Position::Standing;
        let victim = crate::spells::somebody();
        let agg_scene = crate::spells::in_a_field(vec![agg_mob, victim]);
        let (theirs, ours) = compared_turn_both(
            &mut server,
            (Compiled::Aggressive, aggressive_kind),
            &agg_scene,
            7,
        );
        assert!(
            theirs.1
                && theirs.0.events.iter().any(|e| matches!(
                    e,
                    Event::Struck { by: 0, .. }
                        | Event::Hurt { by: 0, .. }
                        | Event::Attacked { who: 0, .. }
                )),
            "AGGRESSIVE must strike the mortal in both C++ and Rust: {theirs:?}"
        );
        record_turn_observation(
            &mut guard_obs,
            "procedures::turns::a_guard_does_what_it_does_in_the_server",
            (Compiled::Aggressive, aggressive_kind),
            &theirs,
            &ours,
        );
    }
    let kind = all()[&Compiled::RivendellGuard];
    let other = crate::spells::somebody;
    let evil = Person {
        alignment: -350,
        ..other()
    };
    let hidden = Person {
        alignment: -900,
        affected: AffectFlags::INVISIBLE,
        ..other()
    };
    let god = Person {
        alignment: -1000,
        is_god: true,
        ..other()
    };
    let killer = Person {
        kills: true,
        ..hidden.clone()
    };
    // The driver starts at the idle turn. In the game the guard has
    // already had the paladin lessons from its first turn.
    let base = Person {
        body: Body::Monster,
        classes: Classes {
            set: game::class::ClassSet::of(Class::Paladin),
            levels: game::class::Levels::one(Class::Paladin, 3),
        },
        knows: vec![(Skill::Bash, 95)],
        ..other()
    };
    let sitting = Person {
        position: Position::Sitting,
        ..base.clone()
    };
    let field = RoomFlags::default();
    for (guard, flags, visitors, struck, used) in [
        (
            base.clone(),
            field,
            vec![evil.clone(), evil.clone(), hidden.clone(), god],
            Some(1),
            true,
        ),
        (
            base.clone(),
            field,
            vec![Person {
                alignment: -349,
                ..other()
            }],
            None,
            false,
        ),
        (
            base.clone(),
            RoomFlags::PEACEFUL,
            vec![evil.clone()],
            None,
            false,
        ),
        (sitting.clone(), field, vec![evil.clone()], None, true),
        (
            sitting,
            RoomFlags::PEACEFUL,
            vec![killer.clone(), killer, evil.clone()],
            Some(2),
            true,
        ),
        (base, RoomFlags::SILENCE, vec![evil], Some(1), true),
    ] {
        let mut scene = crate::spells::in_a_field(vec![guard]);
        scene.people.extend(visitors);
        scene.flags = flags;
        let (seen, took) = scene.server_turns(&mut server, kind, 21);
        let hit = seen.events.iter().find_map(|e| match e {
            Event::Struck { by: 0, who, .. } => Some(*who),
            _ => None,
        });
        assert_eq!((hit, took), (struck, used));
        if struck == Some(1) && flags == field {
            assert!(!seen.read_by(1).contains("Thy heart is EVIL!"));
            assert!(seen.read_by(2).contains("Thy heart is EVIL!"));
        }
        if struck == Some(2) {
            assert!(seen.read_by(2).contains("Thou art a murderer"));
        }
        let ours = scene.ours_turns(kind, 21).expect("a choice has an action");
        assert_eq!(ours, (seen.clone(), took));
        record_turn_observation(
            &mut guard_obs,
            "procedures::turns::a_guard_does_what_it_does_in_the_server",
            (Compiled::RivendellGuard, kind),
            &(seen, took),
            &ours,
        );
    }
    drop(server);

    rescue();
    let all = all();
    let guards = [
        Compiled::Cityguard,
        Compiled::SultanGuard,
        Compiled::MordGuard,
    ];
    let guards = guards.map(|guard| (guard, all[&guard]));
    let (_, agreed_obs) = agree_with_observations(
        turns::GUARD,
        "procedures::turns::a_guard_does_what_it_does_in_the_server",
        move |g| {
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
        },
    );
    guard_obs.extend(agreed_obs);
    let observations: Vec<Observation> = guard_obs.into_values().collect();
    shows_behaviors(
        "procedures::turns::a_guard_does_what_it_does_in_the_server",
        &observations,
    );
}

/// The other mage, with its own spells and a turn even in peace.
fn old_mage() {
    use conformance::world::Seeded;
    use game::random::Random;
    use game::world::flags::MonsterFlags;

    // First a number up to its level. The rest select a branch by
    // drawing zero or a nonzero number. Check the actual words as well.
    let seed_for = |n, choices: &[(i32, bool)]| {
        (0..16384)
            .find(|seed| {
                let mut rng = Seeded::new(*seed);
                rng.number(0, 34) == n
                    && choices
                        .iter()
                        .all(|&(max, zero)| (rng.number(0, max) == 0) == zero)
            })
            .expect("a seed for the mage")
    };
    let other = crate::spells::somebody;
    let mut mage = other();
    has_a_level(&mut mage, 34);
    let mage = Person {
        fights: Some(1),
        hit_points: 50_000,
        ..mage.into_monster()
    };
    let base = crate::spells::in_a_field(vec![mage, other(), other(), other()]);
    let mut server = rig();
    let kind = all()[&Compiled::MagicUser];
    let heard = |seen: &Seen, words: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e, Event::Reads {text,..} if text.contains(words)))
    };
    let mut check = |room: &Scene, seed, takes| {
        let (seen, took) = room.server_turns(&mut server, kind, seed);
        assert_eq!(took, takes);
        assert_eq!(room.ours_turns(kind, seed), Some((seen.clone(), took)));
        seen
    };
    for count in [2, 3] {
        let mut room = base.clone();
        for enemy in &mut room.people[1..=count] {
            enemy.fights = Some(0);
        }
        for n in 0..=34 {
            let seed = seed_for(n, &[]);
            check(&room, seed, true);
            if n == 18 || n == 19 {
                room.people[0].alignment = -350;
                assert!(heard(&check(&room, seed, true), "slllrrrrrrpppp"));
                room.people[0].alignment = 0;
            }
        }
    }
    let mut shape = base.clone();
    let mut one = base.people[0].clone().in_shape_of(KINDS[0].0);
    has_a_level(&mut one, 34);
    one.hit_points = one.most.hit_points / 2;
    shape.people[0] = one;
    for next in 1..=3 {
        let seed = (0..4096)
            .find(|seed| {
                let mut rng = Seeded::new(*seed);
                rng.number(0, 34) == 34 && rng.number(1, 3) == next
            })
            .unwrap();
        assert_eq!(heard(&check(&shape, seed, true), "disrupt"), next == 2);
    }
    let plain = AffectFlags::default();
    let blind = AffectFlags::BLIND;
    let fire = AffectFlags::FIRESHIELD;
    for (mine, theirs, n, hit, angry, took, words) in [
        (blind, fire, 10, 1, false, false, ""),
        (blind, fire, 11, 1, false, true, "Let me see the light!"),
        (plain, fire, 6, 1, false, true, "ZAP!"),
        (plain, fire, 7, 1, false, false, "Use MagicAway"),
        (
            plain,
            AffectFlags::SANCTUARY,
            11,
            1,
            false,
            false,
            "Use MagicAway",
        ),
        (plain, plain, 11, 24_999, false, false, "outta here!"),
        (plain, plain, 11, 24_999, true, true, "Im such a Pyro!"),
        (plain, plain, 11, 25_000, false, true, "Im such a Pyro!"),
    ] {
        let mut room = base.clone();
        room.flags = RoomFlags::NO_TRAVEL_OUT;
        room.people[0].hit_points = hit;
        room.people[0].affected = mine;
        room.people[1].affected = theirs;
        if angry {
            room.people[0].nature = MonsterFlags::AGGRESSIVE;
        }
        let seen = check(&room, seed_for(n, &[]), took);
        if !words.is_empty() {
            assert!(heard(&seen, words));
        }
    }
    let mut well = base.clone();
    well.people[0].hit_points = 50_001;
    let trick = |n, rolls: &[(i32, bool)]| seed_for(n, &[&[(1, false)][..], rolls].concat());
    for (n, rolls, words) in [
        (4, &[(6, true)][..], "Icky Sticky!"),
        (6, &[(6, false), (6, true)], "You wimp"),
        (
            6,
            &[(6, false), (6, false), (7, true)],
            "Bippety boppity Boom",
        ),
        (13, &[(6, false), (7, true)], "&#%^^@%*#"),
        (
            8,
            &[(6, false), (6, false), (7, false), (5, true)],
            "yabba dabba do",
        ),
        (0, &[], "Here boy!"),
    ] {
        assert!(heard(&check(&well, trick(n, rolls), true), words));
    }
    let charm = trick(20, &[(6, false), (5, true)]);
    for fights in [None, Some(0), Some(2)] {
        let mut room = well.clone();
        room.people[1] = Person {
            fights,
            follows: Some(0),
            affected: AffectFlags::CHARM,
            ..other().into_monster()
        };
        let seen = check(&room, charm, true);
        assert!(heard(&seen, "Here boy!"));
        assert_eq!(heard(&seen, "getting sleepy"), fights != Some(0));
        assert_eq!(heard(&seen, "kill person1"), fights.is_none());
        assert_eq!(heard(&seen, "remove all"), fights == Some(2));
    }

    // The target selected by hate stays here even when the walk succeeds.
    for (level, hit, away, flags, acts) in [
        (16, 100_000, true, RoomFlags::default(), false),
        (17, 75_000, true, RoomFlags::default(), false),
        (17, 75_001, false, RoomFlags::default(), false),
        (17, 75_001, true, RoomFlags::SILENCE, false),
        (17, 75_001, true, RoomFlags::default(), true),
        (17, 75_001, true, RoomFlags::NO_TRAVEL_OUT, true),
    ] {
        let mut room = base.clone();
        let mut own = other();
        has_a_level(&mut own, level);
        room.people[0] = Person {
            hates: Some(1),
            is_away: away,
            hit_points: hit,
            ..own.into_monster()
        };
        room.flags = flags;
        let (mut seen, took) = room.server_turns(&mut server, kind, 31);
        assert_eq!(took, acts);
        if flags == RoomFlags::NO_TRAVEL_OUT {
            // The server calls hit with zero here. Both zero and
            // TYPE_UNDEFINED are ordinary blows in fight.c.
            let blow = seen
                .events
                .iter_mut()
                .find(|e| matches!(e, Event::Struck { .. }))
                .unwrap();
            assert_eq!(
                *blow,
                Event::Struck {
                    by: 0,
                    who: 1,
                    with: 0
                }
            );
            *blow = Event::Struck {
                by: 0,
                who: 1,
                with: -1,
            };
        } else {
            assert_eq!(seen.people[0].room != seen.people[1].room, acts);
        }
        assert_eq!(room.ours_turns(kind, 31), Some((seen, took)));
    }
}

/// In Tyrsis two magicians are put in the streets. Only one gets
/// the ball, a staff of fear. The other tries the command too.
fn crystal_ball() {
    use conformance::world::Seeded;
    use game::random::Random;
    use game::slot::Slot;

    let kind = all()[&Compiled::TyrsisMagician];
    let other = crate::spells::somebody;
    let mut mage = other();
    has_a_level(&mut mage, 15);
    let awake = Person {
        fights: Some(1),
        is_away: true,
        ..mage.into_monster()
    };
    let field = crate::spells::in_a_field(vec![awake, other(), other()]);
    let mut server = rig();
    let mut both = |scene: &Scene, seed| {
        let (seen, done) = scene.server_turns(&mut server, kind, seed);
        assert!(
            scene.ours_turns(kind, seed) == Some((seen.clone(), done)),
            "the street magician, seed {seed}"
        );
        (seen, done)
    };
    let choose = |n| {
        (0..256)
            .find(|seed| Seeded::new(*seed).number(0, 1) == n)
            .unwrap()
    };
    let (casts, uses) = (choose(0), choose(1));
    let tapped = |seen: &Seen| {
        seen.events.iter().any(|e|matches!(e,Event::Reads{who:2,text} if text.contains("taps ")&&text.contains("crystal ball")))
    };
    let mut empty = field.clone();
    empty.people[0].is_away = false;
    let (seen, done) = both(&empty, uses);
    assert!(
        done && seen.drawn == 1
            && seen
                .events
                .iter()
                .any(|e| matches!(e,Event::Reads{who:0,text} if text.contains("do not hold")))
    );
    let mut room = field;
    room.kinds = Kinds::All;
    room.things = vec![Thing {
        values: [50, 20, 20, 66],
        ..Thing::new(At::Worn(0, Slot::Held), ItemNumber(2706))
    }];
    let (seen, done) = both(&room, casts);
    assert!(done && !tapped(&seen) && seen.things[0].values[2] == 20 && seen.drawn >= 2);
    for (flags, charges, left) in [
        (RoomFlags::default(), 20, 19),
        (RoomFlags::default(), 0, 0),
        (RoomFlags::NO_MAGIC, 1, 1),
        (RoomFlags::PEACEFUL, 2, 2),
    ] {
        let mut street = room.clone();
        street.flags = flags;
        street.things[0].values[2] = charges;
        let (seen, done) = both(&street, uses);
        assert!(done && tapped(&seen) && seen.things[0].values[2] == left);
    }
    room.people[0].falls = Some(Position::Resting);
    let (rest, done) = both(&room, uses);
    assert!(done && !tapped(&rest) && rest.things[0].values[2] == 20);
    assert_eq!(rest.people[0].position, Position::Resting as i64);
    room.people[0].fights = None;
    room.people[0].falls = None;
    let (idle, done) = both(&room, uses);
    assert!(!done && idle.drawn == 0 && !tapped(&idle));
}

/// Among all the others nearly every mage has a level at which it draws the same.
#[test]
fn a_mage_casts_what_it_casts_in_the_server() {
    crystal_ball();
    old_mage();
    let mage = (Compiled::MagicUser2, all()[&Compiled::MagicUser2]);
    agree(turns::MAGE, move |g| {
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

/// The generic cleric has a separate table from the one taught
/// skills at birth. Run each draw and both kinds of weather.
fn cleric() {
    use conformance::world::Seeded;
    use game::random::Random;
    let mut server = rig();
    let kind = all()[&Compiled::GenericCleric];
    let other = crate::spells::somebody;
    let mut caster = other();
    has_a_level(&mut caster, 34);
    let caster = Person {
        fights: Some(1),
        hates: Some(2),
        hit_points: 12_000,
        ..caster.into_monster()
    };
    let base = crate::spells::in_a_field(vec![caster, other(), other()]);
    let seed_for = |draw, weather: Option<bool>| {
        (0..4096)
            .find(|seed| {
                let mut draws = Seeded::new(*seed);
                if draws.number(0, 34) != draw {
                    return false;
                }
                let _ = draws.number(1, 34);
                weather.is_none_or(|lightning| (draws.number(0, 5) == 0) == lightning)
            })
            .expect("a seed for the prayer")
    };
    for draw in 0..=34 {
        let seed = seed_for(draw, None);
        let (seen, took) = base.server_turns(&mut server, kind, seed);
        assert!(took);
        if draw == 3 {
            assert!(
                seen.events
                    .iter()
                    .any(|e| matches!(e, Event::Hurt { by: 0, who: 2, .. }))
            );
        }
        assert_eq!(base.ours_turns(kind, seed), Some((seen, took)));
    }
    let field = RoomFlags::default();
    for (flags, sky, draw, rolled, strikes) in [
        (field, 2, 14, true, false),
        (field, 2, 15, true, true),
        (field, 3, 15, false, false),
        (field, 3, 34, true, true),
        (RoomFlags::INDOORS, 2, 15, true, false),
        (field, 1, 15, true, false),
    ] {
        let room = Scene {
            flags,
            sky,
            ..base.clone()
        };
        let seed = seed_for(draw, Some(rolled));
        let (seen, took) = room.server_turns(&mut server, kind, seed);
        let lightning = seen
            .events
            .iter()
            .any(|e| matches!(e, Event::Reads { text, .. } if text.contains("Here Lightning!")));
        assert_eq!((took, lightning), (true, strikes));
        assert_eq!(room.ours_turns(kind, seed), Some((seen, took)));
    }
    for (idle, quiet, hidden) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mut room = base.clone();
        if idle {
            room.people[0].fights = None;
            room.people[0].position = Position::Sitting;
        }
        if quiet {
            room.flags = RoomFlags::SILENCE;
        }
        if hidden {
            room.people[2].affected = AffectFlags::INVISIBLE;
        }
        let seed = seed_for(3, None);
        let (seen, took) = room.server_turns(&mut server, kind, seed);
        assert_eq!(took, !quiet);
        if hidden {
            assert!(
                seen.events
                    .iter()
                    .any(|e| matches!(e, Event::Hurt { by: 0, who: 1, .. }))
            );
        }
        assert_eq!(room.ours_turns(kind, seed), Some((seen, took)));
    }
}

/// The interval between the god's arrival and its first ordinary fight.
fn golgar() {
    use conformance::spells::{IN_THE_CAVE, TROGS};
    use conformance::world::Seeded;
    use game::random::Random;

    let [priest, god] = IN_THE_CAVE;
    let other = crate::spells::somebody;
    let monster = |n, fights| Person {
        is_away: true,
        fights,
        ..other().of_kind(n)
    };
    let room = crate::spells::in_a_field(vec![
        monster(god, None),
        other(),
        other(),
        monster(TROGS[0], Some(1)),
        monster(TROGS[1], Some(2)),
    ]);
    let seed_for = |draw| {
        (0..256)
            .find(|seed| Seeded::new(*seed).number(0, 5) == draw)
            .unwrap()
    };
    let mut server = rig();
    let mut take = |room: &Scene, seed, took| {
        let (seen, done) = room.server_turns(&mut server, god, seed);
        assert_eq!(done, took);
        assert_eq!(room.ours_turns(god, seed), Some((seen.clone(), done)));
        seen
    };
    let strikes = |seen: &Seen, target| {
        assert!(
            seen.events
                .iter()
                .any(|e| matches!(e,Event::Struck{by:0,who,with:-1} if *who==target))
        );
    };
    let seed = seed_for(0);
    for fights in [None, Some(1), Some(3)] {
        let mut summoned = room.clone();
        summoned.people.push(monster(priest, fights));
        strikes(&take(&summoned, seed, true), fights.unwrap_or(5) as i64);
    }
    strikes(&take(&room, seed, true), 2);
    let mut shape = room.clone();
    shape.people[2] = other().in_shape_of(KINDS[0].0);
    strikes(&take(&shape, seed, true), 1);
    shape.people[1] = other().into_monster();
    for draw in 0..=5 {
        let seen = take(&shape, seed_for(draw), draw == 0);
        assert_eq!(seen.people[0].room.is_none(), draw == 0);
    }
    let mut busy = room.clone();
    busy.people[0].fights = Some(1);
    busy.people[0].hit_points = busy.people[0].most.hit_points / 2;
    let seed = (0..4096)
        .find(|seed| Seeded::new(*seed).number(0, 40) == 2)
        .unwrap();
    let seen = take(&busy, seed, true);
    assert!(
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{text,..} if text.contains("ZZZZzzzzzzTTTT")))
    );
}

/// The player who calls down the god need not be the shaman's opponent.
fn shaman() {
    use conformance::spells::IN_THE_CAVE;
    use conformance::world::Seeded;
    use game::random::Random;
    let [priest, god] = IN_THE_CAVE;
    let mut server = rig();
    let other = crate::spells::somebody;
    let mut strong = other();
    has_a_level(&mut strong, 21);
    let enemy = Person {
        fights: Some(1),
        is_away: true,
        ..other().of_kind(priest)
    };
    let room = crate::spells::in_a_field(vec![enemy, other(), strong.clone()]);
    let seed_for = |first, high, second| {
        (0..4096)
            .find(|seed| {
                let mut rng = Seeded::new(*seed);
                rng.number(0, 3) == first && rng.number(0, high) == second
            })
            .unwrap()
    };
    let mut take = |room: &Scene, seed| {
        let (seen, took) = room.server_turns(&mut server, priest, seed);
        assert!(took);
        assert_eq!(room.ours_turns(priest, seed), Some((seen.clone(), took)));
        seen
    };
    let heard = |seen: &Seen, words: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{text,..} if text.contains(words)))
    };
    let called = "I summon thee";
    for result in 0..=8 {
        let seen = take(&room, seed_for(0, 8, result));
        assert!(heard(&seen, called));
        assert_eq!(seen.built.len(), usize::from(result == 0));
        if result == 0 {
            assert_eq!(seen.built[0].kind, i64::from(god.0));
        }
    }
    let mut answered = room.clone();
    answered.people.push(Person {
        is_away: true,
        ..other().of_kind(god)
    });
    for result in 0..=2 {
        let seen = take(&answered, seed_for(0, 2, result));
        assert_eq!(heard(&seen, "Now you will die!"), result == 0);
        assert!(!heard(&seen, called) && seen.built.is_empty());
    }
    let mut young = strong.clone();
    has_a_level(&mut young, 20);
    let unseen = Person {
        affected: AffectFlags::INVISIBLE,
        ..strong.clone()
    };
    let shape = strong.clone().in_shape_of(KINDS[0].0);
    for one in [young, unseen, shape, strong.into_monster()] {
        let mut room = room.clone();
        room.people[2] = one;
        let seen = take(&room, seed_for(0, 20, 1));
        assert!(heard(&seen, "Getting Hot in Here!"));
    }
    for first in 1..=3 {
        let seen = take(&room, seed_for(first, 20, 1));
        assert!(heard(&seen, "Getting Hot in Here!"));
    }
}

/// The throw comes before the web or the escape. Somebody standing
/// beside the spider sees it too, with the name of the one it targets.
fn sticky_webs() {
    let kind = all()[&Compiled::WebSlinger];
    let other = crate::spells::somebody;
    let mut spider = other();
    has_a_level(&mut spider, 3);
    let spider = Person {
        fights: Some(1),
        is_away: true,
        ..spider.into_monster()
    };
    let field = crate::spells::in_a_field(vec![spider, other(), other()]);
    let mut server = rig();
    let (seen, done) = field.server_turns(&mut server, kind, 4);
    assert!(done && seen.read_by(2).contains("throws sticky webs at "));
    let victim = seen.read_by(1);
    let result = victim.find("sticky webbing").expect("the spell");
    assert!(
        victim[..result].contains("throws sticky webs at you!"),
        "the throw"
    );
    assert!(
        field.ours_turns(kind, 4) == Some((seen, done)),
        "the cave spider"
    );
}

/// The Chaos Lord and the energetic imp are above all the levels of
/// the table. Both still use the first spell in the tie, even in a crowd.
fn energy() {
    let other = crate::spells::somebody;
    let mut server = rig();
    // The Chaos Lord has -116 in tinyworld.mob, stored in a byte.
    // At fifteen the first choice ties Wither. At the two shipped
    // levels Vampyric Touch wins its tie with Disintegrate.
    for (kind, level, spell) in [
        (32114, 140, Skill::VampyricTouch),
        (32215, 120, Skill::VampyricTouch),
        (32114, 15, Skill::EnergyDrain),
    ] {
        let kind = MonsterNumber(kind);
        let mut caster = other();
        has_a_level(&mut caster, level);
        let caster = Person {
            fights: Some(1),
            is_away: true,
            ..caster.into_monster()
        };
        let foe = Person {
            fights: Some(0),
            ..other()
        };
        let field = crate::spells::in_a_field(vec![caster, foe.clone(), foe]);
        let (seen, done) = field.server_turns(&mut server, kind, 4);
        let tried = |event: &Event| match event {
            Event::Hurt {
                by: 0,
                who: 1,
                with,
                ..
            } => *with == spell as i64,
            // A successful save prevents all damage from Energy Drain.
            Event::Reads { who: 1, text } => spell == Skill::EnergyDrain && text.contains("drain"),
            _ => false,
        };
        assert!(done && seen.events.iter().any(tried));
        assert!(
            field.ours_turns(kind, 4) == Some((seen, done)),
            "the level {level} caster"
        );
    }
}

/// Taragarth can afford the shield only at fifty, but the
/// shield and the shroud have their own prices and upkeep.
fn taragarth() {
    use conformance::world::Seeded;
    use game::random::Random;
    use game::world::flags::MonsterFlags;

    let kind = MonsterNumber(40);
    let mut server = rig();
    let mut taragarth = crate::spells::somebody();
    has_a_level(&mut taragarth, 22);
    let mut taragarth = taragarth.into_monster();
    taragarth.takes_up(Class::Psionicist);
    taragarth.is_away = true;
    taragarth.nature = MonsterFlags::SENTINEL;
    taragarth.knows = vec![
        (Skill::Vanish, 95),
        (Skill::IllusionaryShroud, 95),
        (Skill::SpellShield, 95),
    ];
    for (mana, roll, left, effect) in [
        (49, 95, 49, Some(Skill::IllusionaryShroud)),
        (50, 95, 20, Some(Skill::SpellShield)),
        (50, 96, 35, None),
    ] {
        // Even when only one choice wins, picking it takes a draw.
        let seed = (0..2000)
            .find(|seed| {
                let mut random = Seeded::new(*seed);
                random.number(0, 0);
                random.number(1, 101) == roll
            })
            .unwrap();
        taragarth.mana = mana;
        let scene = crate::spells::in_a_field(vec![taragarth.clone(), crate::spells::somebody()]);
        let (seen, took) = scene.server_turns(&mut server, kind, seed);
        let after = &seen.people[0];
        assert!(took && seen.drawn == 2);
        assert_eq!(after.mana, left);
        assert_eq!(after.waits, 2 * i64::from(game::pulse::ROUND));
        assert_eq!(after.effects.len(), usize::from(effect.is_some()));
        if let Some(what) = effect {
            let active = after.effects[0];
            assert_eq!((active[0], active[5], active[6]), (what as i64, 10, 0));
        }
        assert_eq!(scene.ours_turns(kind, seed), Some((seen, took)));
    }
}

/// The eye tyrant of Alkian, a psionicist and a player in a
/// monster's shape have different things to give back afterwards.
fn a_borrowed_blast() {
    use conformance::spells::Turns;
    use conformance::world::Seeded;
    use game::random::Random;

    let kind = all()[&Compiled::Mindflayer];
    let other = crate::spells::somebody;
    let mut one = other();
    has_a_level(&mut one, 120);
    // Draw the highest possible check. Even a skill of 100 would fail.
    let seed = (0..2000)
        .find(|seed| {
            let mut random = Seeded::new(*seed);
            random.dice(120, 9);
            random.number(1, 101) == 101
        })
        .unwrap();
    let eye = Person {
        fights: Some(1),
        is_away: true,
        mana: -3,
        ..one.clone().into_monster()
    };
    let foe = Person {
        is_away: true,
        ..other().into_monster()
    };
    let unused = Person {
        knows: vec![(Skill::Blast, 1)],
        ..eye.clone()
    };
    let mut psi = eye.clone();
    psi.takes_up(Class::Psionicist);
    let own = Person {
        knows: vec![(Skill::Blast, 100)],
        ..psi.clone()
    };
    let scene = crate::spells::in_a_field(vec![eye.clone(), foe.clone(), unused, psi, own]);
    let mut both = Turns::new(&scene, rig());
    let hurt = |seen: &Seen| {
        seen.events.iter().find_map(|e| match e {
            Event::Hurt {
                who: 1,
                with,
                points,
                ..
            } if *with == Skill::Blast as i64 => Some(*points),
            _ => None,
        })
    };
    assert_eq!(both.blast_of(0), (false, 0, 0, 0));
    for actor in [0, 2, 0] {
        let (seen, done) = both.acts(actor, kind, seed);
        assert!(done && hurt(&seen).is_some_and(|points| points > 0));
        assert_eq!(seen.people[actor].mana, -3);
        assert_eq!(seen.people[actor].waits, i64::from(game::pulse::ROUND));
        assert_eq!(both.blast_of(actor), (true, 0, 0, 0));
    }
    for actor in [3, 4] {
        let before = both.blast_of(actor);
        let (seen, done) = both.acts(actor, kind, seed);
        assert!(done && seen.people[actor].mana == -3);
        assert_eq!(hurt(&seen), (actor == 4).then_some(0));
        assert_eq!(both.blast_of(actor), before);
    }

    let shape = Person {
        fights: Some(1),
        ..one.in_shape_of(KINDS[2].0)
    };
    let learned = Person {
        knows: vec![(Skill::Blast, 101)],
        ..shape.clone()
    };
    let shape = crate::spells::in_a_field(vec![shape, foe.clone(), learned]);
    let mut both = Turns::new(&shape, rig());
    for actor in [0, 2] {
        let before = both.blast_of(actor);
        let (seen, done) = both.acts(actor, kind, seed);
        assert!(done);
        assert_eq!(hurt(&seen).is_some_and(|points| points > 0), actor == 2);
        assert_eq!(both.blast_of(actor), before);
    }

    let resting = Person {
        falls: Some(Position::Resting),
        ..eye.clone()
    };
    let idle = Person {
        fights: None,
        ..eye.clone()
    };
    let held = Person {
        affected: AffectFlags::PARALYSIS,
        ..eye.clone()
    };
    let charmed = Person {
        affected: AffectFlags::CHARM,
        ..eye.clone()
    };
    let scene = crate::spells::in_a_field(vec![idle, foe.clone(), resting, held, charmed]);
    let mut both = Turns::new(&scene, rig());
    for actor in [0, 2, 3, 4] {
        let (seen, done) = both.acts(actor, kind, seed);
        assert_eq!(done, actor == 4);
        assert!(hurt(&seen).is_none());
        assert_eq!(both.blast_of(actor), (done, 0, 0, 0));
    }

    let mut server = rig();
    for peaceful in [false, true] {
        let mut scene = crate::spells::in_a_field(vec![eye.clone(), foe.clone()]);
        scene.people[1].shield = Shield::Kills;
        if peaceful {
            scene.flags = RoomFlags::PEACEFUL;
        }
        let (seen, done) = scene.server_turns(&mut server, kind, seed);
        assert!(done && seen.people[0].room.is_some() == peaceful);
        assert!(
            scene.ours_turns(kind, seed) == Some((seen, done)),
            "the eye tyrant after the blast"
        );
    }
}

/// The corpse possessed with a spirit can touch another undead
/// even after it has been charmed and left without mana.
fn the_possessed() {
    use conformance::world::Seeded;
    use game::effects::race::UNDEAD;
    use game::random::Random;

    let kind = all()[&Compiled::PossessionMob];
    let other = crate::spells::somebody;
    let mut caster = other();
    has_a_level(&mut caster, 25);
    let spirit = Person {
        is_away: true,
        race: UNDEAD,
        follows: Some(1),
        affected: AffectFlags::CHARM,
        mana: 0,
        hit_points: 195,
        ..caster.clone().into_monster()
    };
    let undead = Person {
        race: UNDEAD,
        ..other()
    };
    // The last one to arrive comes first in the room.
    let mut scene = crate::spells::in_a_field(vec![
        spirit,
        caster,
        undead.clone(),
        undead.clone(),
        Person {
            is_god: true,
            ..undead.clone()
        },
        Person {
            affected: AffectFlags::INVISIBLE,
            ..undead
        },
        other(),
    ]);
    let seed = |wanted| {
        (0..4096)
            .find(|seed| Seeded::new(*seed).number(1, 3) == wanted)
            .unwrap()
    };
    let mut server = rig();
    let mut both = |scene: &Scene, roll| {
        let seed = seed(roll);
        let result = scene.server_turns(&mut server, kind, seed);
        assert!(
            scene.ours_turns(kind, seed).as_ref() == Some(&result),
            "a possessed corpse, roll {roll}"
        );
        result
    };
    let touched = |seen: &Seen| {
        seen.events.iter().find_map(|e| match e {
            Event::Hurt {
                by: 0, who, with, ..
            } if *with == Skill::VampyricTouch as i64 => Some(*who),
            _ => None,
        })
    };
    let warned = |seen: &Seen| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{who:6,text} if text.contains("clawed black hand")))
    };
    let (seen, took) = both(&scene, 1);
    assert!(!took && seen.drawn == 1 && !warned(&seen));
    for roll in [2, 3] {
        let (seen, took) = both(&scene, roll);
        assert!(took && warned(&seen) && touched(&seen) == Some(3));
    }
    // A monster protected like an immortal still has no player trust.
    scene.people[5] = Person {
        race: UNDEAD,
        is_god: true,
        is_away: true,
        ..other().into_monster()
    };
    let (seen, did) = both(&scene, 2);
    assert!(did && touched(&seen) == Some(5));
    scene.people[5].race = 0;
    scene.people[0].position = Position::Resting;
    let (seen, took) = both(&scene, 3);
    assert!(took && seen.drawn == 0 && seen.people[0].position == Position::Standing as i64);
    scene.people[2].race = 0;
    scene.people[3].race = 0;
    let (seen, took) = both(&scene, 3);
    assert!(!took && seen.drawn == 0 && seen.people[0].position == Position::Resting as i64);
    scene.people[0].position = Position::Standing;
    scene.people[0].fights = Some(6);
    scene.people[3].race = UNDEAD;
    scene.flags = RoomFlags::PEACEFUL;
    let (seen, took) = both(&scene, 3);
    assert!(!took && seen.drawn == 0);
    scene.flags = RoomFlags::SILENCE.with(RoomFlags::NO_MAGIC);
    let (seen, took) = both(&scene, 2);
    assert!(took && touched(&seen) == Some(6));
    scene.people[0].affected = scene.people[0].affected.with(AffectFlags::INVISIBLE);
    let (seen, took) = both(&scene, 2);
    assert!(took && !warned(&seen));
    let mut own = other();
    has_a_level(&mut own, 25);
    scene.people[0] = Person {
        fights: Some(6),
        falls: Some(Position::Resting),
        ..own.in_shape_of(KINDS[0].0)
    };
    let (seen, took) = both(&scene, 3);
    assert!(took && seen.drawn == 0 && seen.people[0].position == Position::Standing as i64);
}

/// The crimson death is level 40. Its grasp has no warning.
fn the_crimson_death() {
    let kind = all()[&Compiled::Vampire];
    let other = crate::spells::somebody;
    let mut vampire = other();
    has_a_level(&mut vampire, 40);
    vampire.most.hit_points = 1700;
    let enemy = Person {
        fights: Some(0),
        ..other()
    };
    let monster = Person {
        fights: Some(1),
        is_away: true,
        hit_points: 700,
        mana: 0,
        affected: AffectFlags::SILENCE,
        ..vampire.into_monster()
    };
    let mut scene = crate::spells::in_a_field(vec![monster.clone(), enemy.clone(), enemy]);
    scene.flags = RoomFlags::SILENCE.with(RoomFlags::NO_MAGIC);
    let mut server = rig();
    let mut both = |room: &Scene| {
        let turn = room.server_turns(&mut server, kind, 4);
        assert!(
            room.ours_turns(kind, 4).as_ref() == Some(&turn),
            "the crimson death"
        );
        turn
    };
    let touches = |seen: &Seen| {
        seen.events
            .iter()
            .filter_map(|event| match event {
                Event::Hurt {
                    by: 0,
                    who: 1,
                    with,
                    points,
                    ..
                } if *with == Skill::VampyricTouch as i64 => Some(*points),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let (hurt, done) = both(&scene);
    let blows = touches(&hurt);
    assert!(done && blows.len() == 1 && blows[0] > 0);
    assert_eq!(hurt.people[0].hit_points, 700 + blows[0] / 2);
    assert_eq!((hurt.people[0].mana, hurt.people[0].alignment), (0, -20));
    assert!(
        !hurt
            .events
            .iter()
            .any(|e| matches!(e,Event::Reads{text,..} if text.contains("grasps")))
    );
    // A fatal touch can only draw on what life was left. With a
    // single point there is no gain and no change of alignment.
    let mut last = scene.clone();
    for (life, hit, alignment) in [(1, 700, 0), (9, 704, -20)] {
        last.people[1].hit_points = life;
        let (seen, done) = both(&last);
        assert!(done && seen.people[1].room.is_none() && touches(&seen).len() == 1);
        assert_eq!(
            (seen.people[0].hit_points, seen.people[0].alignment),
            (hit, alignment)
        );
    }
    scene.people[0].falls = Some(Position::Resting);
    let (up, done) = both(&scene);
    assert!(done && touches(&up).is_empty() && up.people[0].position == Position::Standing as i64);
    scene.people[0].fights = None;
    assert!(!both(&scene).1);

    let mut player = other();
    has_a_level(&mut player, 125);
    scene.people[0] = Person {
        fights: Some(1),
        falls: Some(Position::Resting),
        ..player.in_shape_of(KINDS[2].0)
    };
    let (down, done) = both(&scene);
    assert!(!done && down.people[0].position == Position::Resting as i64);
    scene.people[0].falls = None;
    assert_eq!(touches(&both(&scene).0).len(), 4);
    scene.people[1].shield = Shield::Kills;
    let (gone, done) = both(&scene);
    assert!(done && gone.people[0].room.is_none() && touches(&gone).len() == 1);
}

/// Among all the others hardly anybody who fights more than one is just at the level for the spell that they
/// have for that.
#[test]
fn a_caster_casts_what_its_level_lets_it_in_the_server() {
    the_possessed();
    the_crimson_death();
    taragarth();
    a_borrowed_blast();
    energy();
    sticky_webs();
    shaman();
    cleric();
    let casters = [
        Compiled::Acidcaster,
        Compiled::Energycaster,
        Compiled::Poisoncaster,
        Compiled::Coldcaster,
        Compiled::Firecaster,
        Compiled::Eleccaster,
    ];
    let all = all();
    let casters = casters.map(|caster| (caster, all[&caster]));
    agree(turns::CASTER, move |g| {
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
    let thief = (Compiled::Thief, all()[&Compiled::Thief]);
    agree(turns::THIEF, move |g| {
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

/// The cook takes what it can, and tries to put what is then in hand in the pot.
fn cook() {
    use conformance::spells::{Does, Left};
    use game::program::Handled;
    use game::world::flags::ItemFlags;

    let mut server = rig();
    let kind = all()[&Compiled::Trogcook];
    let other = crate::spells::somebody;
    let mut cook = other();
    has_a_level(&mut cook, 10);
    let cook = Person {
        is_away: true,
        race: 37,
        ..cook.into_monster()
    };
    let mut base = crate::spells::in_a_field(vec![cook, other()]);
    let floor = At::OnTheFloor(Place::Here);
    base.things = vec![
        Thing::new(floor, ItemNumber(21111)),
        Thing::new(floor, CORPSE),
    ];
    let mut take = |room: &Scene, takes| {
        let (seen, took) = room.server_turns(&mut server, kind, 31);
        assert_eq!(took, takes);
        assert_eq!(room.ours_turns(kind, 31), Some((seen.clone(), took)));
        seen
    };
    let heard = |seen: &Seen, words: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{text,..} if text.contains(words)))
    };
    let seen = take(&base, true);
    assert_eq!(seen.things[1].at, [-3, 0]);
    assert!(seen.events.iter().any(|e| matches!(
        e,
        Event::Handled {
            thing: 1,
            who: 0,
            how: Handled::Taken
        }
    )));
    // Silence suppresses the cry over live prey alone.
    let mut quiet = base.clone();
    quiet.flags = RoomFlags::SILENCE;
    let seen = take(&quiet, true);
    assert!(heard(&seen, "Into the soup with it!"));
    assert_eq!(seen.things[1].at, [-3, 0]);
    for program in [Some(Does::Vanish), Some(Does::DropAll), None] {
        let mut room = base.clone();
        room.things[1].program = program;
        room.things.push(Thing::new(At::Carried(0), CORPSE));
        if program.is_none() {
            room.things[1].left = Some(Left {
                what: "corpse",
                name: "ox",
                level: 1,
                weight: 20_000,
            });
        }
        let seen = take(&room, true);
        assert!(heard(&seen, "Into the soup"));
        let was = seen.things.last().unwrap();
        assert_eq!(was.at == [-3, 0], program != Some(Does::DropAll));
    }
    let mut hidden = base.clone();
    hidden.things[1].flags = ItemFlags::INVISIBLE;
    take(&hidden, false);
    let mut busy = base.clone();
    busy.people[0].fights = Some(1);
    busy.people[0].falls = Some(Position::Resting);
    take(&busy, false);
    for race in [8, 11, 14] {
        let mut room = base.clone();
        let prey = Person {
            race,
            ..other().into_monster()
        };
        room.people.push(prey.clone());
        room.people.push(Person {
            race: 13,
            ..prey.clone()
        });
        room.people.push(Person {
            affected: AffectFlags::INVISIBLE,
            ..prey
        });
        room.people.push(Person { race, ..other() });
        for quiet in [false, true] {
            if quiet {
                room.flags = RoomFlags::SILENCE;
            }
            let seen = take(&room, true);
            assert!(seen.events.iter().any(|e| matches!(
                e,
                Event::Struck {
                    by: 0,
                    who: 2,
                    with: -1
                }
            )));
            assert_eq!(heard(&seen, "Something else for the pot!"), !quiet);
        }
    }
}

/// A trapper can catch even an unseen monster. After that it is
/// too late to fly. The damage is to equipment, and death is all
/// or nothing after that.
fn trapper() {
    use conformance::world::Seeded;
    use game::fight::{Means, Strike};
    use game::random::Random;
    use game::scraps::{self, Suffers};
    use game::slot::Slot;
    use game::world::flags::{ItemFlags, PlayerFlags};

    let mut server = rig();
    let kind = all()[&Compiled::Trapper];
    let mut both = |scene: &Scene, seed, all| {
        let result = scene.server_turns(&mut server, kind, seed);
        assert_eq!(result.1, all);
        assert!(
            scene.ours_turns(kind, seed).as_ref() == Some(&result),
            "the trapper, seed {seed}"
        );
        result.0
    };
    let other = crate::spells::somebody;
    let mut prey = other();
    has_a_level(&mut prey, 24);
    let beast = Person {
        is_away: true,
        ..prey.clone().into_monster()
    };
    let mut room = crate::spells::in_a_field(vec![
        beast.clone(),
        Person {
            chosen: PlayerFlags::NOHASSLE,
            ..prey.clone()
        },
        Person {
            affected: AffectFlags::INVISIBLE.with(AffectFlags::SNEAK),
            ..beast.clone()
        },
        Person {
            is_god: true,
            ..beast
        },
        Person {
            is_god: true,
            ..prey
        },
    ]);
    room.flags = RoomFlags::PEACEFUL;
    room.people[0].position = Position::Sleeping;
    assert_eq!(both(&room, 0, false).drawn, 0);
    room.people[0].position = Position::Standing;
    let seen = both(&room, 0, true);
    assert_eq!(seen.drawn, 0);
    assert!(matches!(
        seen.events.as_slice(),
        [Event::Attacked { who: 0, whom: 2 }]
    ));
    room.people[2].affected = AffectFlags::FLYING;
    assert_eq!(both(&room, 0, true).fights, [(0, 1)]);
    room.people[1].affected = AffectFlags::FLYING;
    assert!(both(&room, 0, false).fights.is_empty());
    room.people[0].fights = Some(4);
    assert_eq!(both(&room, 0, false).drawn, 0);

    // Nothing to break, then a two on the saving throw.
    room.people[0].fights = Some(1);
    let little = (0..4096)
        .find(|seed| {
            let mut rng = Seeded::new(*seed);
            rng.number(0, 7) == 0 && rng.number(1, 20) == 2
        })
        .unwrap();
    let read = |seen: &Seen, line: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{who:1,text} if text.contains(line)))
    };
    room.people[1].saving_throws[0] = -40;
    let seen = both(&room, little, true);
    assert_eq!(seen.drawn, 2);
    assert_eq!(seen.fights, [(0, 1)]);
    assert_eq!(seen.people[1].hit_points, 100_000);
    assert!(read(&seen, "hardly breathe"));

    // Six is enough to crush what they hold. Use the same draw in
    // the arena, where their things are safe.
    let hard = (0..65536)
        .find(|seed| {
            let mut rng = Seeded::new(*seed);
            let hit = rng.number(0, 7);
            hit == 6
                && scraps::suffers(Means::Strike(Strike::Crush), hit, &mut rng)
                    == Some(Suffers::At(Slot::Held))
                && rng.number(1, 20) > 1
        })
        .unwrap();
    room.kinds = Kinds::All;
    room.things.push(Thing {
        flags: ItemFlags::BRITTLE,
        ..Thing::new(At::Worn(1, Slot::Held), ItemNumber(62))
    });
    room.flags = RoomFlags::ARENA;
    let seen = both(&room, hard, true);
    assert!(!read(&seen, " is crushed."));
    assert!(seen.people[1].room.is_some());
    room.flags = RoomFlags::default();
    room.people[1].saving_throws[0] = 40;
    let seen = both(&room, hard, true);
    assert!(read(&seen, " is crushed."));
    assert!(seen.things.iter().any(|thing| thing.at == [-2, 1]
        && thing.number < 0
        && thing.values[3] == 5
        && thing.hours == 15));
    assert!(read(&seen, "asphyxiate"));
    assert!(seen.people[1].room.is_none());
    assert!(seen.fights.is_empty());
    assert!(!seen.events.iter().any(|e| matches!(e, Event::Hurt { .. })));
}

/// An occupied place takes the turn, even when what is worn there is safe.
fn rust_monster() {
    use game::slot::Slot;
    use game::world::code::ItemKind;
    use game::world::flags::ItemFlags;

    let mut server = rig();
    let kind = all()[&Compiled::RustMonster];
    let other = crate::spells::somebody;
    let rust = Person {
        is_away: true,
        ..other().of_kind(DEVIL)
    };
    let mut prey = other();
    has_a_level(&mut prey, 25);
    let mut room = crate::spells::in_a_field(vec![rust, prey]);
    let mut act = |scene: &Scene, all| {
        let (seen, did) = scene.server_turns(&mut server, kind, 31);
        assert_eq!(did, all);
        assert_eq!(scene.ours_turns(kind, 31), Some((seen.clone(), did)));
        seen
    };
    let worn = |slot, n, flags| Thing {
        flags,
        ..Thing::new(At::Worn(1, slot), n)
    };
    let damaged = |seen: &Seen| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{who:1,text} if text.contains(" is corroded.")))
    };
    let brittle = ItemFlags::BRITTLE;
    let hard = ItemFlags::HARDEN;
    room.things.push(worn(Slot::Held, CORPSE, brittle));
    act(&room, false);
    room.things.push(worn(Slot::Shield, CORPSE, brittle));
    room.things.push(Thing {
        flags: hard,
        ..Thing::new(At::Inside(1), ItemNumber::NONE)
    });
    room.people[0].position = Position::Sleeping;
    act(&room, false);
    room.people[0].position = Position::Standing;
    let seen = act(&room, true);
    assert!(damaged(&seen));
    assert!(seen.things.iter().any(|thing| thing.at == [-2, 1]
        && thing.number < 0
        && thing.values[3] == 5
        && thing.hours == 15));
    assert!(
        seen.things
            .iter()
            .any(|thing| thing.at == [-2, 1] && thing.number < 0 && thing.flags.has(hard))
    );
    room.people[0].fights = Some(1);
    room.flags = RoomFlags::ARENA;
    assert!(!damaged(&act(&room, true)));
    room.flags = RoomFlags::default();
    let number = |kind: ItemKind| {
        Kinds::Some
            .known()
            .items
            .iter()
            .find(|it| it.kind == kind.into())
            .unwrap()
            .number
    };
    for (item, flags, hurt) in [
        (ItemNumber::NONE, hard, false),
        (number(ItemKind::SpellBook), brittle, false),
        (number(ItemKind::Weapon), brittle, true),
        (number(ItemKind::Armor), brittle, true),
    ] {
        let mut scene = room.clone();
        scene.things.push(worn(Slot::Wielded, item, flags));
        let seen = act(&scene, true);
        assert_eq!(damaged(&seen), hurt);
        assert_eq!(seen.things[1].at, [11, 1]);
        assert_eq!(seen.things[3].at, [16, 1]);
    }
    room.people[1].affected = AffectFlags::SNEAK;
    room.things = vec![worn(Slot::Head, ItemNumber::NONE, brittle)];
    assert!(damaged(&act(&room, true)));
    room.people[0].fights = None;
    act(&room, false);
}

/// The knight and the patrol care about the order in the room. They can
/// find a player in a shape, and care only about their own sneaking.
fn ambush() {
    use game::world::flags::PlayerFlags;
    let other = crate::spells::somebody;
    let mut victim = other();
    has_a_level(&mut victim, 30);
    let shape = victim.clone().in_shape_of(KINDS[0].0);
    let attacker = Person {
        is_away: true,
        ..victim.clone().into_monster()
    };
    let mut room = crate::spells::in_a_field(vec![
        attacker.clone(),
        victim.clone(),
        Person {
            affected: AffectFlags::SNEAK,
            ..shape.clone()
        },
        Person {
            chosen: PlayerFlags::NOHASSLE,
            ..victim.clone()
        },
        Person {
            affected: AffectFlags::INVISIBLE,
            ..victim
        },
        attacker,
    ]);
    let mut server = rig();
    let mut strikes = |room: &Scene, victim: Option<i64>| {
        for kind in [MonsterNumber(6610), MonsterNumber(6644)] {
            let (seen, did) = room.server_turns(&mut server, kind, 11);
            let hit = seen.events.iter().find_map(|e| match e {
                Event::Struck {
                    by: 0,
                    who,
                    with: -1,
                } => Some(*who),
                _ => None,
            });
            assert_eq!(hit, victim);
            assert_eq!(did, victim.is_some());
            assert_eq!(room.ours_turns(kind, 11), Some((seen, did)));
        }
    };
    strikes(&room, Some(2));
    room.people[2].chosen = PlayerFlags::NOHASSLE;
    strikes(&room, Some(1));
    room.people[0].affected = AffectFlags::SNEAK;
    strikes(&room, None);
    room.people[0].affected = AffectFlags::default();
    room.people[0].position = Position::Sleeping;
    strikes(&room, None);
    room.people[0].position = Position::Standing;
    room.people[0].fights = Some(1);
    strikes(&room, None);
    room.people[0].fights = None;
    room.people[1].shield = Shield::Kills;
    strikes(&room, Some(1));
    strikes(&crate::spells::in_a_field(vec![shape]), None);
}

/// The Nine share a count, but remember separately which ring they seek.
fn one_ring() {
    use conformance::spells::{Door, Elsewhere, Turns};
    use conformance::world::Seeded;
    use game::random::Random;
    use game::slot::Slot;
    use game::world::flags::{DoorFlags, ItemFlags, MonsterFlags};
    use game::world::number::Direction;

    let kind = all()[&Compiled::Ringwraith];
    let other = crate::spells::somebody;
    let mut hunter = other();
    has_a_level(&mut hunter, 75);
    let hunter = Person {
        is_away: true,
        ..hunter.into_monster()
    };
    let ring = |at| Thing::new(at, ItemNumber(1105));
    let heard = |seen: &Seen, who: i64, words: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{who:i,text} if *i==who && text.contains(words)))
    };
    let blows = |seen: &Seen| {
        seen.events.iter().any(|e| {
            matches!(
                e,
                Event::Struck {
                    by: 0,
                    who: 1,
                    with: -1
                }
            )
        })
    };
    // One visible ring gives two choices. After a successful choice
    // there are three until another wraith misses and counts again.
    let seed = (0..256)
        .find(|seed| Seeded::new(*seed).number(1, 2) == 1 && Seeded::new(*seed).number(1, 3) == 3)
        .unwrap();
    let sleeper = Person {
        position: Position::Sleeping,
        ..other()
    };
    let mut field = crate::spells::in_a_field(vec![hunter.clone(), sleeper, hunter, other()]);
    for flags in [
        RoomFlags::default(),
        RoomFlags::SILENCE,
        RoomFlags::PEACEFUL,
        RoomFlags::PEACEFUL.with(RoomFlags::SILENCE),
    ] {
        let silent = flags.has(RoomFlags::SILENCE);
        let safe = flags.has(RoomFlags::PEACEFUL);
        let mut room = field.clone();
        room.flags = flags;
        room.things = vec![Thing::new(At::Carried(1), CORPSE), ring(At::Inside(0))];
        let mut both = Turns::new(&room, rig());
        let (first, over) = both.acts(0, kind, seed);
        assert!(over && first.drawn == 1);
        assert_eq!(first.people[1].position, Position::Sitting as i64);
        for who in [1, 3] {
            assert!(heard(
                &first,
                who,
                if silent {
                    "pokes you in the ribs."
                } else {
                    "give me The Ring"
                }
            ));
        }
        let (miss, over) = both.acts(2, kind, seed);
        assert!(!over && miss.drawn == 1 && miss.events.is_empty());
        let (retry, over) = both.acts(2, kind, seed);
        assert!(over && retry.drawn == 1 && !blows(&retry));
        let (next, over) = both.acts(0, kind, seed);
        assert!(over && next.drawn == 0);
        let warning = if silent {
            "very painfully."
        } else {
            "The Ring *NOW*"
        };
        assert!(heard(&next, 1, warning) && heard(&next, 3, warning));
        let (last, over) = both.acts(0, kind, seed);
        assert!(!over && last.drawn == 0);
        assert_eq!(blows(&last), !safe);
        let answer = if safe {
            "stay here forever"
        } else {
            "have to get it myself"
        };
        assert_eq!(heard(&last, 1, answer), !silent);
    }
    field.people[1].position = Position::Standing;
    for at in [At::Inside(0), At::Worn(0, Slot::LeftFinger)] {
        let mut room = field.clone();
        room.things = vec![Thing::new(At::OnTheFloor(Place::Here), CORPSE), ring(at)];
        let mut both = Turns::new(&room, rig());
        if at == At::Inside(0) {
            let (seen, over) = both.acts(0, kind, seed);
            assert!(over && heard(&seen, 1, "gets the One Ring."));
            assert_eq!(seen.things[1].at, [-1, 0]);
        }
        let (gone, over) = both.acts(0, kind, seed);
        assert!(!over && heard(&gone, 1, "grimaces happily."));
        assert_eq!(gone.things.len(), 1);
    }
    let mut hidden = field.clone();
    hidden.things = vec![Thing {
        flags: ItemFlags::INVISIBLE,
        ..ring(At::Carried(1))
    }];
    let (miss, over) = Turns::new(&hidden, rig()).acts(0, kind, seed);
    assert!(!over && miss.events.is_empty() && miss.drawn == 1);
    let there = Place::Far.room();
    field.things = vec![ring(At::OnTheFloor(Place::Far))];
    for (flags, closed, stays, track, walks) in [
        (RoomFlags::default(), false, false, true, true),
        (RoomFlags::NO_MOB, false, false, true, false),
        (RoomFlags::default(), false, true, true, false),
        (RoomFlags::DEATH, false, false, false, false),
        (RoomFlags::default(), true, false, false, false),
    ] {
        let mut room = field.clone();
        if stays {
            room.people[0].nature = MonsterFlags::STAY_ZONE;
        }
        room.rooms = vec![Elsewhere {
            number: there,
            sector: Sector::Field,
            flags,
            most: 0,
        }];
        room.doors = vec![Door {
            from: Place::Here,
            way: Direction::East,
            to: there,
            names: "passage",
            flags: if closed {
                DoorFlags::CLOSED
            } else {
                DoorFlags::default()
            },
            key: ItemNumber::NONE,
        }];
        let mut both = Turns::new(&room, rig());
        // They are in the same room. The search ends at once, but the
        // patience left can still carry the hunter along a new path.
        both.hunts(0, 1);
        assert!(both.left_on_trail(0).is_none());
        for attempt in 0..2 {
            let (seen, over) = both.acts(0, kind, seed);
            assert_eq!(over, track);
            assert_eq!(both.left_on_trail(0), track.then_some(75));
            assert_eq!(seen.drawn == 1, attempt == 0 || !track);
            let went = seen
                .events
                .iter()
                .any(|e| matches!(e, Event::Walks { who: 0, way: 1 }));
            assert_eq!(went, walks);
        }
    }
}

/// The extra conditions for a search do not apply to a strike in
/// the same room. The closed door lets a hunt begin.
fn bounty_hunters() {
    use conformance::spells::{Door, Turns};
    use game::world::flags::DoorFlags;
    use game::world::number::Direction;

    // A name gives a new trail without changing the patience left on the old one.
    fn again(both: &mut Turns<'_>, left: Option<i16>) {
        assert_eq!(both.sought(0), None);
        assert!(left.is_some_and(|turns| turns > 0));
        both.reads("track person1");
        assert_eq!(both.sought(0), Some(1));
        assert_eq!(both.left_on_trail(0), left);
    }

    let hunter = all()[&Compiled::BountyHunter];
    let other = crate::spells::somebody;
    let player = |level, place| {
        let mut p = other();
        has_a_level(&mut p, level);
        Person {
            place,
            kills: true,
            ..p
        }
    };
    let own = Person {
        kills: false,
        is_away: true,
        // The driver starts after the hunter has had its warrior lessons.
        knows: vec![(Skill::Bash, 95)],
        ..player(20, Place::Here).into_monster()
    };
    let exact = player(20, Place::Near);
    let far = player(8, Place::Far);
    let high = player(21, Place::Near);
    let animal = Person {
        is_away: true,
        ..player(10, Place::Near).into_monster()
    };
    let mut field = crate::spells::in_a_field(vec![own, exact, far, high, animal, other()]);
    field.doors = vec![Door {
        from: Place::Here,
        way: Direction::East,
        to: Place::Near.room(),
        names: "gate",
        flags: DoorFlags::CLOSED,
        key: ItemNumber::NONE,
    }];
    for in_shape in [false, true] {
        let mut room = field.clone();
        if in_shape {
            room.people[1] = room.people[1].clone().in_shape_of(KINDS[0].0);
        }
        let mut both = Turns::new(&room, rig());
        let (seen, done) = both.acts(0, hunter, 1);
        assert!(done && seen.people[0].roams);
        assert_eq!(both.sought(0), Some(1));
        let left = both.left_on_trail(0);
        both.marked(1, false);
        let (seen, _) = both.acts(0, hunter, 2);
        assert!(
            seen.events.iter().any(
                |e| matches!(e,Event::Reads{who:5,text} if text.contains("spits in disgust."))
            )
        );
        again(&mut both, left);
    }
    let mut nowhere = field.clone();
    nowhere.doors.clear();
    let mut both = Turns::new(&nowhere, rig());
    let (seen, _) = both.acts(0, hunter, 3);
    assert!(seen.people[0].roams);
    assert_eq!(both.sought(0), None);
    // Two killers arrive. The newest one in the room is invisible,
    // a level higher and already there when the old trail is checked.
    field.people[2].place = Place::Here;
    field.people[3].place = Place::Here;
    field.people[3].affected = AffectFlags::INVISIBLE;
    field.flags = RoomFlags::SILENCE.with(RoomFlags::PEACEFUL);
    let mut both = Turns::new(&field, rig());
    both.hunts(0, 1);
    assert_eq!(both.sought(0), Some(1));
    let left = both.left_on_trail(0);
    let (seen, done) = both.acts(0, hunter, 4);
    assert!(
        done && seen.events.iter().any(|e| matches!(
            e,
            Event::Struck {
                by: 0,
                who: 3,
                with: -1
            }
        ))
    );
    assert!(
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{who:5,text} if text.contains("Scum of the earth!")))
    );
    again(&mut both, left);
}

/// The juggler in room 1428 starts with bread and a cup, in that order.
fn the_juggler() {
    use game::slot::Slot;
    use game::world::flags::ItemFlags;

    let kind = all()[&Compiled::Jugglernaut];
    let other = crate::spells::somebody;
    let juggler = Person {
        is_away: true,
        ..other().into_monster()
    };
    let mut scene = crate::spells::in_a_field(vec![juggler, other()]);
    scene.kinds = Kinds::All;
    let bread = Thing::new(At::Carried(0), ItemNumber(3010));
    let cup = Thing::new(At::Carried(0), ItemNumber(3102));
    scene.things = vec![
        bread,
        cup,
        Thing::new(At::Worn(0, Slot::Head), ItemNumber(1)),
    ];
    let mut server = rig();
    let mut both = |scene: &Scene, seed| {
        let (seen, done) = scene.server_turns(&mut server, kind, seed);
        assert!(
            scene.ours_turns(kind, seed) == Some((seen.clone(), done)),
            "the juggler, seed {seed}"
        );
        (seen, done)
    };
    let hears = |seen: &Seen, part: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{who:1,text} if text.contains(part)))
    };
    let (mut waits, mut catches, mut whirls) = (false, false, false);
    let mut drops = [None; 2];
    for seed in 0..256 {
        let (seen, done) = both(&scene, seed);
        assert_eq!(seen.things[2].at, [Slot::Head.number() as i64, 0]);
        if !done {
            assert_eq!(seen.drawn, 1);
            waits = true;
        } else if hears(&seen, "fumbles it!") {
            assert_eq!(seen.drawn, 3);
            let dropped = seen.things.iter().position(|t| t.at == [-2, 1]).unwrap();
            assert!(hears(&seen, ["a loaf of bread", "a cup"][dropped]));
            assert_eq!(seen.things[1 - dropped].at, [-1, 0]);
            drops[dropped] = Some(seed);
        } else {
            assert_eq!(seen.drawn, 4);
            catches |= hears(&seen, "catches it.");
            whirls |= hears(&seen, "whirling.");
        }
        if waits && catches && whirls && drops.iter().all(Option::is_some) {
            break;
        }
    }
    assert!(waits && catches && whirls);
    let [Some(seed), Some(_)] = drops else {
        panic!("each item must fall")
    };
    scene.things.truncate(1);
    scene.things[0].flags = ItemFlags::NODROP.with(ItemFlags::INVISIBLE);
    let (one, done) = both(&scene, seed);
    assert!(done && hears(&one, "something") && one.things[0].at == [-2, 1]);
    scene.things.clear();
    let (nothing, done) = both(&scene, seed);
    assert!(!done && nothing.drawn == 1);
    scene.people[0].position = Position::Sitting;
    let (seated, done) = both(&scene, seed);
    assert!(!done && seated.drawn == 0);
}

/// The beast bakes in its sleep, the elf fetches the two kinds
/// and the baker gets the requested quantity of each by name.
fn deliveries() {
    use conformance::spells::Turns;
    use conformance::world::Seeded;
    use game::random::Random;
    use game::world::flags::DoorFlags;
    use game::world::live::Delivery::*;
    use game::world::number::{Direction, RoomNumber};

    let all = all();
    let (elf, beast) = (all[&Compiled::DeliveryElf], all[&Compiled::DeliveryBeast]);
    let (home, bakery, dump, gate) = (
        RoomNumber(1414),
        RoomNumber(3009),
        RoomNumber(3030),
        RoomNumber(1499),
    );
    let other = crate::spells::somebody;
    let monster = |level| {
        let mut own = other();
        has_a_level(&mut own, level);
        Person {
            is_away: true,
            ..own.into_monster()
        }
    };
    let courier = Person {
        gold: 40,
        ..monster(10)
    };
    let oil = Person {
        position: Position::Sleeping,
        ..monster(4)
    };
    let baker = Person {
        is_away: true,
        gold: 100,
        ..other().of_kind(MonsterNumber(3001))
    };
    let mut scene = crate::spells::in_a_field(vec![courier.clone(), oil, baker, other()]);
    scene.kinds = Kinds::All;
    for _ in 0..6 {
        for kind in [3012, 3013] {
            scene
                .things
                .push(Thing::new(At::Carried(1), ItemNumber(kind)));
        }
    }
    let mut both = Turns::new(&scene, rig());
    for who in [0, 1, 3] {
        both.arrives(who, home);
    }
    both.arrives(2, bakery);
    assert_eq!(both.delivery(0), (New, home, None));
    let at = |seen: &Seen, where_, kind| {
        seen.things
            .iter()
            .filter(|thing| thing.at == where_ && thing.number == kind)
            .count()
    };
    let says = |seen: &Seen, words: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Says(text) if text==words))
    };
    let seed = |coin| {
        (0..256)
            .find(|s| Seeded::new(*s).number(0, 1) == coin)
            .unwrap()
    };
    for (hour, coin, kind) in [(0, 1, 3012), (1, 0, 3013)] {
        both.hour(hour);
        let (seen, done) = both.acts(1, beast, seed(coin));
        assert!(!done && at(&seen, [-1, 1], kind) == 7);
    }
    both.hour(2);
    assert!(!both.acts(1, beast, 1).1);
    both.hour(6);
    let (bread, done) = both.acts(1, beast, 1);
    assert!(
        done && bread.things.len() == 14 && bread.things.iter().all(|thing| thing.at == [-2, 1414])
    );
    assert!(both.acts(0, elf, 1).1);
    for hour in [6, 9] {
        both.hour(hour);
        assert!(!both.acts(0, elf, 1).1 && both.delivery(0) == (Resting, home, None));
    }
    both.hour(8);
    assert!(both.acts(0, elf, 1).1 && both.delivery(0) == (Gathering, home, None));
    let (gathered, done) = both.acts(0, elf, 1);
    assert!(done && gathered.things.iter().all(|thing| thing.at == [-1, 0]));
    let closed = DoorFlags::CLOSED;
    both.exit(
        home,
        Direction::East,
        bakery,
        closed.with(DoorFlags::LOCKED),
    );
    assert!(!both.acts(0, elf, 1).1 && both.delivery(0) == (ToBaker, home, None));
    both.exit(home, Direction::East, bakery, closed);
    for _ in 0..2 {
        assert!(!both.acts(0, elf, 1).1 && both.delivery(0) == (ToBaker, home, Some(bakery)));
    }
    for who in [0, 3] {
        both.arrives(who, bakery);
    }
    let (given, done) = both.acts(0, elf, 1);
    assert_eq!(both.delivery(0), (ToDump, bakery, None));
    assert!(done && says(&given, "That'll be 33 coins, please."));
    for kind in [3012, 3013] {
        assert_eq!(at(&given, [-1, 2], kind), 6);
        assert_eq!(at(&given, [-1, 0], kind), 1);
    }
    assert_eq!((given.people[0].gold, given.people[2].gold), (40, 100));
    for who in [0, 3] {
        both.arrives(who, dump);
    }
    let (left, done) = both.acts(0, elf, 1);
    assert_eq!(both.delivery(0), (ToGate, dump, None));
    assert!(done && at(&left, [-2, 3030], 3012) == 1 && at(&left, [-2, 3030], 3013) == 1);
    both.arrives(0, gate);
    assert!(!both.acts(0, elf, 1).1 && both.delivery(0) == (ToHome, gate, None));
    both.arrives(0, home);
    both.hour(21);
    let (again, done) = both.acts(0, elf, 1);
    assert!(!done && says(&again, "An elf's work is never done."));
    assert_eq!(both.delivery(0), (Gathering, home, None));
    // Another trip with nothing to deliver.
    for room in [home, bakery, dump, gate] {
        both.arrives(0, room);
        both.acts(0, elf, 1);
    }
    both.arrives(0, home);
    both.hour(22);
    let (bed, done) = both.acts(0, elf, 1);
    assert!(done && says(&bed, "Done at last!") && both.delivery(0) == (Resting, home, None));
    assert_eq!(bed.people[0].position, Position::Sleeping as i64);

    let lost = Person {
        position: Position::Sleeping,
        ..courier.clone()
    };
    let room = crate::spells::in_a_field(vec![lost, other(), other()]);
    let mut both = Turns::new(&room, rig());
    both.arrives(1, home);
    let (found, done) = both.acts(0, elf, 1);
    let hears = |by, words: &str| {
        found
            .events
            .iter()
            .any(|e| matches!(e,Event::Reads{who,text} if *who==by && text.contains(words)))
    };
    assert!(
        done && says(&found, "Woah! How did i get here!")
            && hears(2, "waves his arm")
            && hears(1, "arrives with a Bamf!")
    );
    assert_eq!(found.people[0].position, Position::Sleeping as i64);
    assert_eq!(both.delivery(0), (Resting, home, None));

    // No baker. As for a player the command '10*loaf' drops nine.
    let mut surplus = crate::spells::in_a_field(vec![courier, other()]);
    surplus.things = vec![Thing::new(At::Carried(0), ItemNumber(3012)); 10];
    let mut both = Turns::new(&surplus, rig());
    both.hour(7);
    for room in [home, home, home, bakery] {
        both.arrives(0, room);
        both.acts(0, elf, 1);
    }
    both.arrives(0, dump);
    let (extra, done) = both.acts(0, elf, 1);
    assert!(done && at(&extra, [-2, 3030], 3012) == 9 && at(&extra, [-1, 0], 3012) == 1);

    // A fight or another trail delays even the very first turn.
    let mut busy = crate::spells::in_a_field(vec![monster(10), other()]);
    busy.people[0].fights = Some(1);
    let mut both = Turns::new(&busy, rig());
    assert!(!both.acts(0, elf, 1).1);
    busy.people[0].fights = None;
    busy.people[0].hunts = Some(1);
    busy.people[1].place = Place::Near;
    busy.doors.push(conformance::spells::Door {
        from: Place::Here,
        way: Direction::East,
        to: Place::Near.room(),
        names: "gate",
        flags: DoorFlags::default(),
        key: ItemNumber::NONE,
    });
    let mut both = Turns::new(&busy, rig());
    assert_eq!(both.sought(0), Some(1));
    assert!(!both.acts(0, elf, 1).1 && both.sought(0) == Some(1));

    // Only the posture matters to the beast when it is time for bed.
    let mut room = crate::spells::in_a_field(vec![monster(4), other()]);
    room.people[0].affected = AffectFlags::PARALYSIS;
    room.kinds = Kinds::None;
    let mut both = Turns::new(&room, rig());
    both.hour(2);
    assert!(both.acts(0, beast, 1).1);
    both.hour(1);
    let (missing, done) = both.acts(0, beast, 1);
    assert!(!done && missing.drawn == 1 && missing.things.is_empty());
}

/// The two mayors share the very same route. A fight can start
/// the rounds. The other mayor steps in, even after the clock has
/// moved on. A quiet mayor can walk but cannot say the greeting.
fn the_rounds() {
    use conformance::spells::{Door, Turns};
    use game::world::flags::DoorFlags;
    use game::world::number::Direction;

    let kind = all()[&Compiled::Mayor];
    let other = crate::spells::somebody;
    let mut mayor = other();
    has_a_level(&mut mayor, 25);
    let mayor = Person {
        is_away: true,
        ..mayor.into_monster()
    };
    let sleeping = Person {
        position: Position::Sleeping,
        ..mayor.clone()
    };
    let quiet = Person {
        affected: AffectFlags::SILENCE,
        ..mayor.clone()
    };
    let fighting = Person {
        fights: Some(2),
        ..mayor
    };
    let mut scene = crate::spells::in_a_field(vec![sleeping, quiet, other(), fighting]);
    scene.kinds = Kinds::All;
    let key = ItemNumber(3120);
    let shut = DoorFlags::ISDOOR
        .with(DoorFlags::CLOSED)
        .with(DoorFlags::LOCKED);
    let gate = |from, way, to| Door {
        from,
        way,
        to,
        names: "gate",
        flags: shut,
        key,
    };
    scene.doors = vec![
        gate(Place::Here, Direction::East, Place::Near.room()),
        gate(Place::Near, Direction::West, Place::Here.room()),
    ];
    let reads = |seen: &Seen, line: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads { who:2,text } if text.contains(line)))
    };
    for (has_key, carries_gate) in [(false, false), (true, false), (true, true)] {
        scene.things.clear();
        if has_key {
            scene.things.push(Thing::new(At::Carried(0), key));
        }
        if carries_gate {
            // The other key has the name "gate" and comes before the exit.
            scene
                .things
                .push(Thing::new(At::Carried(0), ItemNumber(1201)));
        }
        let mut both = Turns::new(&scene, rig());
        both.hour(5);
        assert!(!both.acts(0, kind, 1).1);
        for (hour, line) in [
            (6, "declare the bazaar open!"),
            (20, "declare Sanctuary closed!"),
        ] {
            both.hour(hour);
            assert!(!both.acts(3, kind, 1).1);
            both.hour(hour + 1);
            let (start, done) = both.acts(0, kind, 1);
            assert!(done && reads(&start, "awakens and groans loudly."));
            assert_eq!(start.people[0].position, Position::Standing as i64);
            let (west, done) = both.acts(1, kind, 1);
            assert!(
                done && west
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::Walks { who: 1, way: 3 }))
            );
            assert!(!both.acts(1, kind, 1).1);
            let (hello, done) = both.acts(0, kind, 1);
            assert!(done && reads(&hello, "Hello Honey!") && reads(&hello, "smirks."));
            let mut steps = 1;
            let mut gates = 0;
            let mut slept = false;
            for _ in 3..52 {
                let (turn, done) = both.acts(0, kind, 1);
                assert!(done);
                if turn
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::Walks { who: 0, .. }))
                {
                    steps += 1;
                }
                if reads(&turn, line) {
                    gates += 1;
                    let want = if has_key && !carries_gate && hour == 6 {
                        DoorFlags::ISDOOR
                    } else {
                        shut
                    };
                    assert!(
                        turn.doors.len() == 2
                            && turn.doors.iter().all(|side| side[2] == i64::from(want.0))
                    );
                }
                if reads(&turn, "instantly falls asleep.") {
                    assert_eq!(turn.people[0].position, Position::Sleeping as i64);
                    slept = true;
                }
            }
            assert!(steps == 38 && gates == 2 && slept);
            assert!(!both.acts(0, kind, 1).1);
        }
    }
}

/// A single outpost across meals, presents and trouble, including
/// the trip on which the item he promised does not exist.
fn lattimore() {
    use conformance::spells::Turns;
    use game::slot::Slot;
    use game::world::flags::{DoorFlags, ItemFlags};
    use game::world::number::{Direction, RoomNumber};

    let orc = all()[&Compiled::Lattimore];
    let (barracks, kitchen, store, table, earthquake, trap) = (
        RoomNumber(21277),
        RoomNumber(21310),
        RoomNumber(21319),
        RoomNumber(21322),
        RoomNumber(21334),
        RoomNumber(21335),
    );
    let other = crate::spells::somebody;
    let actor = Person {
        is_away: true,
        ..other().of_kind(orc)
    };
    let mut giver = other();
    has_a_level(&mut giver, 20);
    let mut scene = crate::spells::in_a_field(vec![actor, giver, other()]);
    scene.kinds = Kinds::All;
    for number in [62, 3012, 5228, 3102, 21114] {
        let mut item = Thing::new(At::Carried(1), ItemNumber(number));
        if number == 5228 {
            item.values[3] = 1;
        }
        scene.things.push(item);
    }
    let mut both = Turns::new(&scene, rig());
    assert_eq!(both.orc(), (false, None, String::new()));
    for who in [1, 2] {
        both.arrives(who, barracks);
    }
    for (hour, all, looks) in [
        (0, false, "cowering"),
        (5, false, "cowering"),
        (6, false, "sleeps"),
        (11, true, "sleeps"),
        (12, true, "locker"),
        (16, false, "locker"),
        (17, false, "walking"),
    ] {
        both.hour(hour);
        let (seen, took) = both.acts(0, orc, 1);
        assert_eq!(seen.people[0].room, Some(21277));
        assert_eq!(took, all);
        let (remembers, trail, text) = both.orc();
        assert!(remembers && trail.is_none() && text.contains(looks));
    }
    both.exit(barracks, Direction::East, kitchen, DoorFlags::CLOSED);
    assert!(both.acts(0, orc, 1).1);
    assert_eq!(both.orc().1, Some(kitchen));
    assert!(!both.acts(0, orc, 1).1); // The trail gets this turn.
    for who in [0, 1] {
        both.arrives(who, kitchen);
    }
    assert!(both.acts(0, orc, 1).1);
    assert!(both.orc().2.contains("rat stew"));
    both.hour(18);
    let mut bread = [false; 2];
    for seed in 0..32 {
        let (seen, took) = both.acts(0, orc, seed);
        assert!(took && seen.drawn == 1);
        let eats = seen
            .events
            .iter()
            .any(|e| matches!(e,Event::Reads{who:1,text} if text.contains("bread")));
        bread[usize::from(eats)] = true;
        if bread == [true, true] {
            break;
        }
    }
    assert_eq!(bread, [true, true]);
    both.hour(19);
    assert!(both.acts(0, orc, 1).1);
    assert!(both.orc().2.contains("walking"));
    // No return path. He goes home anyway.
    let (seen, took) = both.acts(0, orc, 1);
    assert!(took && seen.people[0].room == Some(21277));
    assert!(both.acts(0, orc, 1).1);
    both.hour(22);
    assert!(both.acts(0, orc, 1).1);
    assert!(both.orc().2.contains("cowering"));
    both.reset();
    assert!(!both.gift(1, "key to orc").1);
    assert!(!both.gift(1, "the cup person2").1);
    assert!(!both.orc().0);
    assert!(both.gift(1, "key orc").1);
    assert!(both.orc().0);
    assert!(both.gift(1, "the loaf lattimore").1);
    let (seen, taken) = both.gift(1, "arm orc");
    assert!(taken && seen.events.contains(&Event::Saved { who: 1 }));
    assert!(both.orc().2.contains("high speed"));
    both.arrives(0, earthquake);
    assert!(!both.acts(0, orc, 1).1);
    both.arrives(0, store);
    assert!(both.acts(0, orc, 1).1);
    for who in [0, 1] {
        both.arrives(who, trap);
    }
    let flies = |seen: &Seen| seen.people[0].affected.has(AffectFlags::FLYING);
    for elapsed in 0..=50 {
        let (seen, done) = both.acts(0, orc, 1);
        assert!(done && flies(&seen) == (elapsed < 50));
        assert_eq!(both.orc().2.contains("barrel"), elapsed < 50);
    }
    // Four, then minus five, then twenty leaves him one short.
    let (seen, took) = both.gift(1, "rod orc");
    assert!(
        took && seen
            .things
            .iter()
            .any(|item| item.number == 21114 && item.at == [Slot::Held.number() as i64, 1])
    );
    assert!(both.orc().2.contains("walking"));
    assert!(both.gift(1, "cup orc").1);
    assert!(both.orc().2.contains("high speed"));
    for who in [0, 1] {
        both.arrives(who, table);
    }
    for _ in 0..2 {
        let (seen, done) = both.acts(0, orc, 1);
        assert!(
            !done
                && seen
                    .events
                    .iter()
                    .any(|e| matches!(e,Event::Logged(text) if text.contains("21150")))
        );
    }
    // An absent visitor releases him from the promise.
    both.arrives(1, barracks);
    assert!(both.acts(0, orc, 1).1);
    assert_eq!(both.acts(0, orc, 1).0.people[0].room, Some(21277));

    // With a free hand he tries to hold even a rod that zaps him.
    let zapped = |seen: &Seen| {
        seen.events.iter().any(
            |e| matches!(e, Event::Reads { who: 1, text } if text.contains("You are zapped by")),
        )
    };
    let mut full = scene.clone();
    full.people[1].alignment = -350;
    let rod = full
        .things
        .iter_mut()
        .find(|t| t.number == ItemNumber(21114))
        .unwrap();
    rod.flags = ItemFlags::MAGIC.with(ItemFlags::ANTI_EVIL);
    {
        let mut both = Turns::new(&full, rig());
        let (seen, taken) = both.gift(1, "rod orc");
        assert!(
            taken
                && seen
                    .things
                    .iter()
                    .any(|t| t.number == 21114 && t.at == [-2, 1])
        );
        assert!(zapped(&seen));
        assert!(both.orc().2.contains("high speed"));
    }

    // With a full hand he never tries to hold it. The rod has no
    // holder or room, but is still among the things in the world.
    full.things
        .push(Thing::new(At::Worn(1, Slot::Held), ItemNumber(62)));
    let mut both = Turns::new(&full, rig());
    let (seen, taken) = both.gift(1, "rod orc");
    assert!(
        taken
            && seen
                .things
                .iter()
                .any(|thing| thing.number == 21114 && thing.at == conformance::spells::LOST)
    );
    assert!(!zapped(&seen));
    assert!(both.orc().2.contains("high speed"));
    both.removes_unclaimed(1, b"rod");

    // Fighting somebody else leaves his attention on the giver.
    scene.people[0].fights = Some(2);
    let mut both = Turns::new(&scene, rig());
    assert!(both.gift(1, "cup orc").1);
    assert!(!both.acts(0, orc, 1).1);
    assert!(both.orc().2.is_empty());
    both.reset();
    assert!(!both.acts(0, orc, 1).1);
    assert!(both.orc().2.contains("high speed"));
    scene.people[2].affected = scene.people[2].affected.with(AffectFlags::INVISIBLE);
    let mut both = Turns::new(&scene, rig());
    assert!(!both.acts(0, orc, 1).1);
    assert!(both.orc().2.is_empty());
}

/// A visitor and a witness. With the ordinary flags of the
/// Nudge Nudge Guy they can wait as long as they please.
fn nudges() {
    use conformance::spells::Turns;
    use conformance::world::Seeded;
    use game::random::Random;
    use game::world::flags::{MonsterFlags, PlayerFlags};

    let kind = all()[&Compiled::NudgeNudge];
    let other = crate::spells::somebody;
    let mut visitor = other();
    has_a_level(&mut visitor, 20);
    let watch = Person {
        chosen: PlayerFlags::NOHASSLE,
        ..other()
    };
    let first = Person {
        is_away: true,
        ..other().of_kind(kind)
    };
    let mut scene = crate::spells::in_a_field(vec![first, visitor, watch]);
    let mut both = Turns::new(&scene, rig());
    assert!(!both.acts(0, kind, 0).1);
    assert_eq!(both.nudging(), 0);

    // In a scene with an aggressive body the same procedure can
    // find a visitor. A god inside it can read the words to itself.
    scene.people[0] = Person {
        nature: MonsterFlags::AGGRESSIVE,
        is_away: false,
        ..other().into_monster()
    };
    scene.people[1].follows = Some(0);
    let mut both = Turns::new(&scene, rig());
    let (seen, did) = both.acts(0, kind, 0);
    assert!(!did && seen.people[1].leader == 0 && both.nudging() == 0);
    scene.people[1].follows = None;

    scene.people[0].position = Position::Sleeping;
    let mut both = Turns::new(&scene, rig());
    assert!(!both.acts(0, kind, 0).1 && both.nudging() == 0);
    scene.people[0].position = Position::Standing;
    scene.people[0].fights = Some(1);
    let mut both = Turns::new(&scene, rig());
    assert!(!both.acts(0, kind, 0).1 && both.nudging() == 0);
    scene.people[0].fights = None;

    let seed = |wanted| {
        (0..4096)
            .find(|seed| Seeded::new(*seed).number(0, 20) == wanted)
            .unwrap()
    };
    let says = |seen: &Seen| seen.events.iter().any(|e| matches!(e, Event::Says(_)));
    let reads = |seen: &Seen, who: i64, part: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e,Event::Reads{who:i,text} if *i==who && text.contains(part)))
    };
    for silent in [false, true] {
        scene.flags = if silent {
            RoomFlags::SILENCE
        } else {
            RoomFlags::default()
        };
        let mut both = Turns::new(&scene, rig());
        for roll in 0..=20 {
            both.reset();
            let (seen, did) = both.acts(0, kind, 0);
            assert!(did && seen.people[0].leader == 1 && seen.drawn == 0);
            assert_eq!(both.nudging(), 1);
            assert_eq!(says(&seen), !silent);
            assert!(reads(&seen, 0, "nudges you."));
            assert!(!reads(&seen, 1, "nudges"));
            assert!(reads(&seen, 2, "nudges"));
            let (seen, did) = both.acts(0, kind, seed(roll));
            assert!(did && seen.people[0].leader == 1 && seen.drawn == 1);
            assert_eq!(says(&seen), !silent && roll <= 6);
            if roll == 7 || roll == 8 {
                assert_eq!(both.nudging(), 2);
                let (seen, did) = both.acts(0, kind, 0);
                assert!(did && seen.people[0].leader == -1 && seen.drawn == 0);
                assert_eq!(says(&seen), !silent);
                assert_eq!(both.nudging(), 0);
            } else {
                assert_eq!(both.nudging(), 1);
            }
        }
        // The leader is gone before he decides to say goodbye.
        both.loses_leader();
        let (seen, did) = both.acts(0, kind, seed(1));
        assert!(did && seen.people[0].leader == -1 && reads(&seen, 2, "$N"));
        assert_eq!(both.nudging(), 1);
        assert!(both.acts(0, kind, seed(8)).1);
        assert!(both.acts(0, kind, 0).1);
        assert_eq!(both.nudging(), 0);
    }
}

/// A real animation and the very next turn. Dust stays with what is in it.
/// A plain monster of the same kind still has the race of its file.
fn the_dog_and_the_dead() {
    use conformance::spells::{Cast, On, Turns};
    use game::slot::Slot;
    use game::spells::working::Source as MagicSource;

    let kinds = all();
    let kind = kinds[&Compiled::Fido];
    let other = crate::spells::somebody;
    let mut caster = other();
    has_a_level(&mut caster, 40);
    let dog = Person {
        is_away: true,
        ..caster.clone().into_monster()
    };
    let floor = At::OnTheFloor(Place::Here);
    let cast = Cast {
        spell: Skill::AnimateDead,
        level: 40,
        source: MagicSource::Spell,
        on: Some(On::Thing(0)),
        seed: 17,
    };
    for another in [false, true] {
        let mut scene = crate::spells::in_a_field(vec![caster.clone(), dog.clone()]);
        scene.kinds = Kinds::All;
        scene.things = vec![
            Thing::new(floor, CORPSE),
            Thing::new(At::Inside(0), ItemNumber(62)),
        ];
        if another {
            scene.things.push(Thing::new(floor, CORPSE));
        }
        let (mut both, raised) = Turns::after_spell(&scene, rig(), &cast);
        assert!(matches!(raised.built.as_slice(), [new] if new.kind==109 && new.race==25));
        assert!(
            raised
                .things
                .iter()
                .any(|thing| thing.number == 62 && thing.at == [-1, 2])
        );
        let (seen, did) = both.acts(1, kind, 19);
        assert_eq!(did, another);
        assert!(seen.built.is_empty());
        // With this seed the zombie starts with 46 gold. The coins
        // stay in the dust alongside the key it took from the corpse.
        assert_eq!(seen.things.len(), 3);
        assert!(seen.things.iter().any(|thing| thing.at == [-3, -1]
            && thing.texts[0] == "coins gold"
            && thing.values[0] == 46));
        assert!(
            seen.things
                .iter()
                .any(|thing| thing.number == 62 && thing.at == [-3, -1])
        );
        assert!(seen.things.iter().any(|thing| thing.at == [-2, 1]
            && thing.texts[0] == "dust pile"
            && thing.hours == 5
            && thing.rots == 0));
        assert_eq!(
            seen.events
                .iter()
                .any(|e| matches!(e,Event::Reads{who:0,text} if text.contains("savagely devours"))),
            another
        );
    }

    // Both things are cheap enough. The janitor takes the one that
    // came out of the corpse last, at the head of the heap.
    let mut hall = crate::spells::in_a_field(vec![dog.clone(), dog.clone(), caster.clone()]);
    hall.things = vec![
        Thing::new(floor, CORPSE),
        Thing::new(At::Inside(0), ItemNumber(3)),
        Thing::new(At::Inside(0), ItemNumber(544)),
    ];
    let mut both = Turns::new(&hall, rig());
    assert!(both.acts(0, kind, 19).1);
    let (seen, took) = both.acts(1, kinds[&Compiled::Janitor], 20);
    assert!(took && seen.things.len() == 2);
    assert!(seen.things.iter().any(|t| t.number == 3 && t.at == [-1, 1]));
    assert!(
        seen.things
            .iter()
            .any(|t| t.number == 544 && t.at == [-2, 1])
    );

    // One of three, the first it sees. The fight ends. What the pet
    // wore, carried and had in gold comes out on the floor, and an
    // older corpse is left alone.
    let pet = Person {
        is_away: true,
        ..other().of_kind(MonsterNumber(109))
    };
    let mut room = crate::spells::in_a_field(vec![
        dog,
        caster,
        pet.clone(),
        Person {
            gold: 1073,
            fights: Some(0),
            ..pet.clone()
        },
        Person {
            affected: AffectFlags::INVISIBLE,
            ..pet
        },
    ]);
    room.people[0].fights = Some(3);
    room.kinds = Kinds::All;
    room.things = vec![
        Thing::new(floor, CORPSE),
        Thing::new(At::Worn(3, Slot::Held), ItemNumber(62)),
        Thing::new(At::Carried(3), ItemNumber::NONE),
    ];
    let (seen, did) = Turns::new(&room, rig()).acts(0, kind, 29);
    assert!(did && seen.fights.is_empty());
    assert!(
        seen.people[2].room.is_some()
            && seen.people[3].room.is_none()
            && seen.people[4].room.is_some()
    );
    assert_eq!(seen.things.len(), 4);
    assert!(seen.things.iter().all(|thing| thing.at == [-2, 1]));
    assert!(
        seen.things
            .iter()
            .any(|thing| thing.number == i64::from(CORPSE.0))
    );
    assert!(seen.things.iter().any(|thing| thing.values[0] == 1073));
}

/// The others seldom find a corpse.
#[test]
fn a_dog_eats_what_it_eats_in_the_server() {
    the_dog_and_the_dead();
    nudges();
    lattimore();
    deliveries();
    the_juggler();
    trapper();
    rust_monster();
    cook();
    let dog = (Compiled::Fido, all()[&Compiled::Fido]);
    let (_, dog_obs) = agree_with_observations(
        turns::DOG,
        "procedures::turns::a_dog_eats_what_it_eats_in_the_server",
        move |g| {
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
        },
    );
    let observations: Vec<Observation> = dog_obs.into_values().collect();
    shows_behaviors(
        "procedures::turns::a_dog_eats_what_it_eats_in_the_server",
        &observations,
    );
}

type Occasion = ((Compiled, MonsterNumber), (Scene, u64));

fn record_turn_observation(
    observed: &mut BTreeMap<Compiled, Observation>,
    test: &str,
    (procedure, kind): (Compiled, MonsterNumber),
    theirs: &(Seen, bool),
    ours: &(Seen, bool),
) {
    let should_replace = match observed.get(&procedure) {
        None => true,
        Some(prev) => prev.cpp_result.starts_with("took=false") && theirs.1,
    };
    if should_replace {
        let name = inventory_name(procedure);
        let registration = format!("mob {} {name}", kind.0);
        observed.insert(
            procedure,
            Observation::paired(
                "mob special",
                name,
                test,
                registration,
                "turn",
                turn_summary(theirs),
                turn_summary(ours),
            ),
        );
    }
}

/// Every turn agrees with the server. Count how often each procedure had one.
fn agree(
    plan: turns::Turns,
    occasions: impl Fn(&mut Source) -> Occasion + Send + Sync + 'static,
) -> BTreeMap<Compiled, u32> {
    agree_with_observations(plan, "", occasions).0
}

fn agree_with_observations(
    plan: turns::Turns,
    test: &str,
    occasions: impl Fn(&mut Source) -> Occasion + Send + Sync + 'static,
) -> (BTreeMap<Compiled, u32>, BTreeMap<Compiled, Observation>) {
    let mut server = rig();
    let mut turns: BTreeMap<Compiled, u32> = BTreeMap::new();
    let mut observed: BTreeMap<Compiled, Observation> = BTreeMap::new();
    reaches(
        plan.labels,
        plan.cases,
        occasions,
        |((procedure, kind), (scene, seed))| {
            let (theirs, ours) = compared_turn_both(&mut server, (procedure, kind), &scene, seed);
            if !test.is_empty() {
                record_turn_observation(&mut observed, test, (procedure, kind), &theirs, &ours);
            }
            for outcome in what_came(&scene, &theirs.0) {
                if plan.labels.contains(&outcome) {
                    cover(true, outcome);
                }
            }
            *turns.entry(procedure).or_default() += 1;
        },
    );
    println!("{turns:?}");
    (turns, observed)
}

fn compared_turn_both(
    server: &mut conformance::drive::Program,
    (procedure, kind): (Compiled, MonsterNumber),
    scene: &Scene,
    seed: u64,
) -> ((Seen, bool), (Seen, bool)) {
    let theirs = scene.server_turns(server, kind, seed);
    let ours = scene
        .ours_turns(kind, seed)
        .expect("a choice has an action");
    assert_eq!(ours, theirs, "{procedure:?}");
    (theirs, ours)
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
