//! `aura`: somebody gets one or gets rid of it, and pulses pass, in which it does something to everybody
//! around or to all that is dead there. The server's own skills.c and events beside `game::skills::auras`.

use conformance::spells::{At, Event, Next, Person, Place, Scene, Seen, Shield, Thing};
use ephyra::Source;
use game::class::Class;
use game::skills::Skill;
use game::skills::feats::feat;
use game::world::flags::{AffectFlags, PlayerFlags, RoomFlags};
use game::world::number::ItemNumber;
use rules::position::Position;

use crate::carving::corpse;
use crate::spells::{in_a_field, person, rarely, rig, somebody};
use crate::{cover, feats, reaches};

const NAMES: [&str; 8] = [
    "fire",
    "ice",
    "acid",
    "decompose",
    "protection",
    "lightning",
    "reflection",
    "nova",
];
/// A bag, a bottle, a head and scraps of paper.
const LIES_THERE: [ItemNumber; 4] = [
    ItemNumber(3032),
    ItemNumber(3042),
    ItemNumber(15),
    ItemNumber(3052),
];

/// What whoever has it reads.
const TEXTS: [&str; 36] = [
    "is enveloped in your fire aura!",
    "Your fire aura swirls around",
    "is chilled by your ice aura!",
    "Your ice aura melts away from",
    "skin corrodes from your acid aura!",
    "is protected from your acid aura!",
    "skin electrifies from your lightning aura!",
    "is protected from your lightning aura!",
    "skin fries from your nova aura!",
    "is protected from your nova aura!",
    "You create a fire aura",
    "You create an ice aura",
    "You create an acid aura",
    "You create a decompose aura",
    "You create a protection aura",
    "You create a lightning aura",
    "You create a reflection aura",
    "You create a nova aura",
    "Your fire aura has been extinguished.",
    "Your ice aura has melted away.",
    "Your acid aura has been neutralized.",
    "Your decomposition aura has ceased its work.",
    "Your protection aura has ceased its work.",
    "Your lightning aura has been neutralized.",
    "Your reflection aura has ceased its work.",
    "Your nova aura has been neutralized.",
    "De-activating",
    "You may not have multiple auras",
    "You're not high enough",
    "You do not have enough mana",
    "You no longer have enough mana to upkeep",
    "Due to the peaceful nature of the area",
    "aura breaks down all of the dead matter",
    "You must specify which aura",
    "*Activated*",
    "=-",
];

/// What they type for an aura, or for none.
fn line(g: &mut Source, name: &str) -> Next {
    let line = match g.weighted(&[(14, 0), (1, 1), (1, 2), (1, 3), (1, 4), (1, 5), (1, 6)]) {
        0 => format!("aura {name}"),
        1 => format!("aura {}", &name[..1]),
        2 => format!("aura   {}", name[..2].to_uppercase()),
        3 => format!("aura {name} now"),
        4 => format!("aura {name}s"),
        5 => "aura the fire".to_owned(),
        _ => "aura".to_owned(),
    };
    Next::Types(line)
}

type Encounter = (Scene, Vec<Next>, u64);

/// Whoever knows it has people and things around, and goes on for a few minutes.
fn scenes(g: &mut Source) -> Encounter {
    let melt = feat(Skill::Melt).expect("it is in the table");
    let (mut scene, _, seed) = feats::scene(g, Skill::Aura, melt, "aura");
    for one in &mut scene.people {
        // Nothing else ends here while pulses pass.
        one.under.clear();
        one.grown.clear();
    }
    let me = &mut scene.people[0];
    if !rarely(g, 8) {
        (me.position, me.fights) = (Position::Standing, None);
        me.mana = *g.weighted(&[(6, 200), (1, 20), (1, 25), (1, 45), (1, 60)]);
        for flag in [
            AffectFlags::BLIND,
            AffectFlags::CHARM,
            AffectFlags::PARALYSIS,
        ] {
            me.affected = me.affected.without(flag);
        }
        me.knows = vec![(Skill::Aura, *g.pick(&[20, 60, 101]))];
        let level = *g.pick(&[20, 30, 39, 50, 69, 70, 80, 99, 100, 127]);
        me.is_also(Class::Paladin, level);
    }
    // No monster chooses anything.
    if !me.is_monster() && rarely(g, 3) {
        me.chosen = me.chosen.with(PlayerFlags::SHOW_DAM);
    }
    if rarely(g, 12) {
        scene.flags = scene.flags.with(RoomFlags::PEACEFUL);
    }
    for _ in 0..*g.weighted(&[(1, 0), (3, 1), (2, 3)]) {
        let at = match rarely(g, 5) {
            true => At::Carried(0),
            false => At::OnTheFloor(Place::Here),
        };
        let one = match g.bool() {
            true => corpse(g, at),
            false => Thing::new(at, *g.pick(&LIES_THERE)),
        };
        scene.things.push(one);
        if rarely(g, 3) {
            let within = At::Inside(scene.things.len() - 1);
            scene.things.push(Thing::new(within, ItemNumber(3042)));
        }
    }

    let name = *g.pick(&NAMES);
    let mut all = vec![line(g, name)];
    for _ in 0..g.int(1..=5) {
        all.push(
            match g.weighted(&[(8, 0), (1, 1), (1, 2), (1, 3), (2, 4)]) {
                0 => Next::Pulses(*g.pick(&[1, 19, 20, 24, 28, 60, 90])),
                1 => line(g, name),
                2 => {
                    let other = *g.pick(&NAMES);
                    line(g, other)
                }
                3 => Next::Types("aura".to_owned()),
                _ => Next::GoesTo(0, *g.pick(&[Place::Here, Place::Near, Place::Far])),
            },
        );
    }
    all.push(Next::Pulses(30));
    let me = &mut scene.people[0];
    let seldom = *g.weighted(&[(10, 0), (1, 1), (1, 2), (1, 3)]);
    if seldom > 0 {
        me.is_also(Class::Paladin, 127);
    }
    match seldom {
        // What is seldom by chance: a god burns somebody in another zone,
        1 => {
            me.is_god = true;
            let there = person(g, &scene.people);
            scene.people.push(Person {
                place: Place::Far,
                ..there
            });
            let burns = NAMES[*g.pick(&[0, 1, 2, 5, 7])];
            all = vec![
                line(g, burns),
                Next::GoesTo(0, Place::Far),
                Next::Pulses(90),
            ];
        }
        // somebody has the mana for each aura but this one,
        2 => {
            me.mana = 20;
            all[0] = Next::Types("aura nova".to_owned());
        }
        // and what takes little of it goes on for a long time.
        3 => {
            me.mana = 20;
            all = vec![Next::Types("aura decompose".to_owned()), Next::Pulses(300)];
        }
        _ => {}
    }
    (scene, all, seed)
}

/// Each broad scene has a companion where the first beat is sure to come. The five
/// that burn find a monster and a god, except where peace ends them. The other three
/// have just enough mana to start and run out at different beats.
fn encounters(g: &mut Source) -> [Encounter; 2] {
    [scenes(g), first_beat(g)]
}

fn first_beat(g: &mut Source) -> Encounter {
    let name = *g.pick(&NAMES);
    let mut me = somebody();
    me.is_also(Class::Paladin, *g.pick(&[100, 110, 127]));
    me.knows = vec![(Skill::Aura, *g.pick(&[1, 101]))];
    let mut all = vec![Next::Types(format!("aura {name}"))];
    let seed = g.int(0..u64::MAX);
    if matches!(name, "decompose" | "protection" | "reflection") {
        me.mana = 20;
        all.push(Next::Pulses(220));
        return (in_a_field(vec![me]), all, seed);
    }

    me.mana = 200;
    me.chosen = me.chosen.with(PlayerFlags::SHOW_DAM);
    let monster = somebody().into_monster();
    let mut god = somebody();
    god.is_god = true;
    let mut scene = in_a_field(vec![me, monster, god]);
    match g.weighted(&[(1, 0), (2, 1), (2, 2), (3, 3)]) {
        0 => scene.flags = scene.flags.with(RoomFlags::PEACEFUL),
        1 => scene.people[1].shield = Shield::Kills,
        2 => {
            scene.people[0].is_god = true;
            scene.people[1].place = Place::Far;
            scene.people[2].place = Place::Far;
            all.push(Next::GoesTo(0, Place::Far));
        }
        // First it burns somebody. Then it ends at the next beat, in another zone.
        _ => {
            all.push(Next::Pulses(20));
            all.push(Next::GoesTo(0, Place::Far));
        }
    }
    all.push(Next::Pulses(28));
    (scene, all, seed)
}

const DIES: &str = "whoever has it dies of it";
const ABROAD: &str = "it ends in another zone";
const STAYS: &str = "and not for a god";
const SPARED: &str = "a god feels nothing";
const OUTCOMES: [&str; 4] = [DIES, ABROAD, STAYS, SPARED];

#[test]
fn an_aura_does_the_same_as_in_the_server() {
    let outcomes = [&TEXTS[..], &OUTCOMES].concat();
    let mut server = rig();
    energy(&mut server);
    charges(&mut server);
    upkeep(&mut server);
    server.tell("replaces_target");
    reaches(&outcomes, 2_000, encounters, |both| {
        for (scene, all, seed) in both {
            let theirs = scene.server_goes_on(&mut server, &all, seed);
            let ours = scene.ours_goes_on(&all, seed);
            for (place, (ours, theirs)) in ours.iter().zip(&theirs).enumerate() {
                assert_eq!(ours, theirs, "{place} of {all:?}");
            }
            assert_eq!(ours.len(), theirs.len());
            notes(&scene, &all, &theirs);
        }
    });

    let mut one = somebody();
    one.is_also(Class::Paladin, 60);
    one.knows = vec![(Skill::Aura, 100)];
    let mut scene = in_a_field(vec![one]);
    let (active, _) = scene.server_reads(&mut server, "aura ice", 4);
    let ice = active
        .events
        .iter()
        .any(|e| matches!(e, Event::Reads { who: 0, text } if text.contains("create an ice aura")));
    assert!(ice, "{:?}", active.events);
    assert_eq!(scene.ours_reads("aura ice", 4), active);

    // The last name ends the list. Nobody can start an aura by that name.
    let all = [Next::Types("aura error".to_owned()), Next::Pulses(80)];
    let seen = scene.server_goes_on(&mut server, &all, 4);
    assert_eq!(scene.ours_goes_on(&all, 4), seen);
    assert_eq!(seen.len(), 2);
    assert!(seen.iter().all(|one| one.rites.is_empty()));
    let listed = seen[0]
        .events
        .iter()
        .any(|e| matches!(e, Event::Reads { who: 0, text } if text.contains(TEXTS[33])));
    assert!(listed, "{:?}", seen[0].events);

    // A replacement under the same number is a different room. If the
    // original is still there its zone now is the one that counts.
    for (change, place) in [(Next::Rebuild, Place::Here), (Next::Rezone, Place::Near)] {
        let all = [
            Next::Types("aura fire".to_owned()),
            Next::GoesTo(0, Place::Near),
            change,
            Next::GoesTo(0, place),
            Next::Pulses(19),
            Next::Pulses(1),
            Next::Pulses(39),
            Next::Pulses(1),
        ];
        for god in [false, true] {
            let mut field = scene.clone();
            field.people[0].is_god = god;
            let seen = field.server_goes_on(&mut server, &all, 4);
            assert_eq!(field.ours_goes_on(&all, 4), seen, "{all:?}, god {god}");
            assert_eq!(seen.len(), 5);
            let ended = |is: &Seen| {
                is.events
                    .iter()
                    .any(|e| matches!(e, Event::Reads { who: 0, text } if text.contains(TEXTS[18])))
            };
            assert!(!ended(&seen[1]));
            assert_eq!(seen[1].rites.len(), 1);
            assert_eq!(ended(&seen[2]), !god);
            assert_eq!(seen[2].rites.len(), usize::from(god));
            assert_eq!(seen[3].people[0].mana, 95);
            assert_eq!(seen[4].people[0].mana, if god { 90 } else { 95 });
            assert_eq!(seen[4].rites.len(), usize::from(god));
        }
    }

    // A real head breaks down. Something without a kind stays.
    let floor = At::OnTheFloor(Place::Here);
    scene.things = vec![
        Thing::new(floor, ItemNumber::NONE),
        Thing::new(floor, ItemNumber(15)),
    ];
    let all = [Next::Types("aura decompose".to_owned()), Next::Pulses(20)];
    let theirs = scene.server_goes_on(&mut server, &all, 4);
    assert_eq!(theirs[1].things.len(), 1);
    assert_eq!(theirs[1].things[0].number, -1);
    let ours = scene.ours_goes_on(&all, 4);
    assert_eq!(ours, theirs);
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "auras::an_aura_does_the_same_as_in_the_server";
    let cpp_res = format!(
        "things={};first={}",
        theirs[1].things.len(),
        theirs[1].things[0].number
    );
    let rust_res = format!(
        "things={};first={}",
        ours[1].things.len(),
        ours[1].things[0].number
    );
    let names = [
        "acid aura",
        "decomposition aura",
        "fire aura",
        "ice aura",
        "light aura",
        "nova aura",
        "protection aura",
        "reflection aura",
        "charged elements",
        "pulse",
        "added charge",
    ];
    let obs: Vec<_> = names
        .iter()
        .map(|name| {
            Observation::paired(
                "timer",
                *name,
                TEST,
                format!("timer:{name}"),
                "aura_pulse",
                cpp_res.clone(),
                rust_res.clone(),
            )
        })
        .collect();
    shows_behaviors(TEST, &obs);
}

/// Four payments cover creation and nine beats. The next one must end it,
/// with one notice, even after another interval has passed.
fn upkeep(server: &mut conformance::drive::Program) {
    for (name, price, gap) in [
        ("fire", 5, 20),
        ("ice", 10, 24),
        ("acid", 15, 28),
        ("decompose", 5, 20),
        ("protection", 10, 20),
        ("lightning", 20, 28),
        ("reflection", 15, 20),
        ("nova", 25, 28),
    ] {
        let mut me = somebody();
        me.is_also(Class::Paladin, 100);
        me.knows = vec![(Skill::Aura, 100)];
        me.mana = price * 4;
        let scene = in_a_field(vec![me]);
        let all = [
            Next::Types(format!("aura {name}")),
            // The first beat always comes at twenty. Catch the third and ninth.
            Next::Pulses(19 + 2 * gap),
            Next::Pulses(1),
            Next::Pulses(6 * gap - 1),
            Next::Pulses(1),
            Next::Pulses(gap - 1),
            Next::Pulses(1),
            Next::Pulses(gap),
        ];
        let seen = scene.server_goes_on(server, &all, 4);
        assert_eq!(scene.ours_goes_on(&all, 4), seen, "{name}");
        assert_eq!(seen.len(), all.len(), "{name}");
        let runs_out = format!("You no longer have enough mana to upkeep your {name} aura.");
        for (i, paid) in [1, 1, 2, 3, 4, 4, 4, 4].into_iter().enumerate() {
            let one = &seen[i];
            assert_eq!(
                one.people[0].mana,
                i64::from(price) * (4 - paid),
                "{name} {i}"
            );
            assert_eq!(one.rites.len(), usize::from(i < 6), "{name} {i}");
            let notices = one.events.iter().filter(
                |event| matches!(event, Event::Reads { who: 0, text } if text.contains(&runs_out)),
            );
            assert_eq!(notices.count(), usize::from(i == 6), "{name} {i}");
        }
    }
}

/// What remains after a spell, who may claim it, and how the charges leave in a kick.
fn charges(server: &mut conformance::drive::Program) {
    use crate::spells::{in_a_field, somebody};
    use Skill::{AcidBlast, CallLightning, EnergyDrain, FrostCloud};
    use conformance::spells::Shield;

    let mut monk = somebody();
    monk.is_also(Class::Monk, 125);
    monk.knows = vec![(Skill::ChargeElements, 100), (Skill::MonkKick, 100)];
    monk.sees_colors = true;
    monk.affected = AffectFlags::GROUP;
    let friend = Person {
        follows: Some(0),
        affected: AffectFlags::GROUP,
        ..somebody()
    };
    let mut target = somebody().into_monster();
    target.saving_throws = [20; 5];
    let mut scene = in_a_field(vec![monk, friend, somebody(), target]);
    scene.sky = 2;
    let mut compare = |scene: &Scene, steps: &[Next], seed| {
        let theirs = scene.server_goes_on(server, steps, seed);
        assert_eq!(
            scene.ours_goes_on(steps, seed),
            theirs,
            "{steps:?}, seed {seed}"
        );
        theirs
    };
    let line = |text: &str| Next::Types(text.to_owned());
    let on = || line("charge on");
    let off = || line("charge off");
    let rep = || line("charge rep");
    let cast = |by, spell, on| Next::Cast { by, spell, on };
    let number = |skill: Skill| i64::from(skill.number());

    let failed = compare(&scene, &[on()], 177);
    assert_eq!(
        (failed[0].people[0].mana, failed[0].people[0].waits),
        (98, 0)
    );
    assert!(failed[0].absorbing.is_none());
    compare(
        &scene,
        &[
            line("charge"),
            line("charge help"),
            line("charge ON"),
            off(),
            rep(),
            on(),
            line("charge"),
            on(),
            rep(),
        ],
        0,
    );

    // Spell order first. For the same spell, the last caster in the room comes first.
    // The second acid blast does not replace the first target. Nobody gathers their own spells.
    let before = [
        on(),
        cast(1, AcidBlast, 3),
        cast(1, AcidBlast, 0),
        cast(2, AcidBlast, 0),
        cast(2, FrostCloud, 0),
        cast(2, EnergyDrain, 0),
        cast(0, AcidBlast, 3),
        cast(2, CallLightning, 3),
        Next::Pulses(1),
        off(),
        rep(),
    ];
    let mut steps = before.to_vec();
    steps.extend([
        line("mkick person3"),
        rep(),
        line("mkick all person3"),
        rep(),
    ]);
    let seen = compare(&scene, &steps, 0);
    let held = [
        (number(FrostCloud), true),
        (number(AcidBlast), true),
        (number(AcidBlast), false),
    ];
    assert_eq!(seen[8].held, held);
    assert_eq!(seen[8].charges.len(), 3);
    assert_eq!(seen[10].absorbing, Some((false, 1)));
    assert_eq!(seen[11].held, held[1..]);
    assert!(seen[13].held.is_empty());

    // The first blow kills the monk. None of the charge dice can follow it.
    let mut returned = scene.clone();
    returned.people[3].shield = Shield::Kills;
    let mut steps = vec![on(), cast(2, AcidBlast, 0), Next::Pulses(1)];
    steps.push(line("mkick all person3"));
    let seen = compare(&returned, &steps, 0);
    assert_eq!(seen[2].held.len(), 1);
    assert!(seen[3].people[0].room.is_none() && seen[3].held.is_empty());
    assert_eq!(seen[3].drawn, 125);

    // When the kick itself ends the fight the monk still has the charge.
    let mut frail = scene.clone();
    frail.people[3].hit_points = 1;
    let seen = compare(&frail, &steps, 0);
    assert!(seen[3].people[3].room.is_none());
    assert_eq!(seen[3].held, [(number(AcidBlast), true)]);
    assert_eq!(seen[3].drawn, 125);

    // One dies with a charge of their own. The spell aimed at them belongs to
    // the friend, and only comes within reach when that friend comes back.
    let seen = compare(
        &scene,
        &[
            on(),
            cast(3, AcidBlast, 0),
            cast(1, AcidBlast, 3),
            Next::GoesTo(1, Place::Far),
            Next::Dies(3),
            Next::Pulses(1),
            Next::GoesTo(1, Place::Here),
            Next::Pulses(1),
        ],
        0,
    );
    assert_eq!(seen[2].charges.len(), 2);
    assert_eq!(seen[4].charges.len(), 1);
    assert!(seen[4].held.is_empty());
    assert!(seen[5].charges.is_empty());
    assert_eq!(seen[5].held, [(number(AcidBlast), false)]);

    // Off stops the hour's clock. Resuming costs the same as starting.
    let mut poor = scene.clone();
    poor.people[0].mana = 15;
    let seen = compare(
        &poor,
        &[
            on(),
            cast(2, AcidBlast, 0),
            Next::Pulses(299),
            off(),
            Next::Pulses(100),
            on(),
            Next::Pulses(1),
        ],
        0,
    );
    assert_eq!(seen[4].absorbing, Some((false, 299)));
    assert_eq!(seen[5].absorbing, Some((true, 299)));
    assert!(seen[6].absorbing.is_none() && seen[6].held.is_empty());
    assert_eq!(seen[6].people[0].mana, 0);

    // Recasting does not restart the five seconds. At the fifth one the game pulse comes first.
    let steps = [
        cast(2, AcidBlast, 0),
        Next::Second,
        cast(2, AcidBlast, 0),
        Next::Second,
        Next::Second,
        Next::Second,
        Next::Second,
    ];
    let expired = compare(&scene, &steps, 0);
    assert_eq!(expired[5].charges.len(), 1);
    assert!(expired[6].charges.is_empty());
    let mut just_in_time = steps.to_vec();
    just_in_time.insert(6, on());
    assert_eq!(compare(&scene, &just_in_time, 0)[7].held.len(), 1);

    // Even an unusually high level cannot give an eleventh place.
    let mut steps = vec![on()];
    for _ in 0..11 {
        steps.extend([cast(1, AcidBlast, 3), Next::Pulses(1)]);
    }
    for (level, limit) in [(31, 2), (125, 10), (138, 10)] {
        scene.people[0].is_also(Class::Monk, level);
        let seen = compare(&scene, &steps, 0);
        let full = seen.last().unwrap();
        assert_eq!(full.held.len(), limit);
        assert_eq!(full.charges.len(), 1);
    }
}

/// A pulse stays in the room where it began. Regular game pulses do not advance its clock.
fn energy(server: &mut conformance::drive::Program) {
    use conformance::spells::Body;

    let mut caster = somebody();
    caster.is_also(Class::Psionicist, 75);
    caster.knows = vec![(Skill::Pulse, 101)];
    caster.mana = 300;
    caster.chosen = caster.chosen.with(PlayerFlags::SHOW_DAM);
    let enemy = Person {
        body: Body::Monster,
        is_away: true,
        ..somebody()
    };
    let near = Person {
        place: Place::Near,
        ..somebody()
    };
    let far = Person {
        place: Place::Far,
        ..somebody()
    };
    let scene = in_a_field(vec![
        caster.clone(),
        enemy.clone(),
        near.clone(),
        far,
        somebody(),
    ]);
    let mut compare = |scene: &Scene, steps: &[Next], seed| {
        let theirs = scene.server_goes_on(server, steps, seed);
        assert_eq!(
            scene.ours_goes_on(steps, seed),
            theirs,
            "{steps:?}, seed {seed}"
        );
        theirs
    };
    let reads = |seen: &Seen, id, word: &str| {
        seen.events
            .iter()
            .any(|e| matches!(e, Event::Reads { who, text } if *who == id && text.contains(word)))
    };
    let pulse = Next::Types("pulse".to_owned());
    let mut steps = vec![pulse.clone(), Next::Pulses(80)];
    steps.extend(std::iter::repeat_n(Next::Second, 3));
    steps.push(Next::GoesTo(0, Place::Near));
    steps.extend(std::iter::repeat_n(Next::Second, 2));
    steps.push(Next::GoesTo(0, Place::Here));
    steps.extend(std::iter::repeat_n(Next::Second, 5));
    let seen = compare(&scene, &steps, 0);
    assert_eq!((seen[0].people[0].mana, seen[0].people[0].waits), (180, 48));
    let draws: Vec<_> = seen.iter().map(|one| one.drawn).collect();
    assert_eq!(draws, [0, 0, 0, 0, 76, 0, 75, 0, 0, 0, 0, 76]);
    // Nothing is due again at impact. Each wave hurts only the monster, and
    // only the first makes it hate the caster.
    for (at, sides) in [(4, 10), (6, 5), (11, 20)] {
        let after = &seen[at];
        let loss = seen[at - 1].people[1].hit_points - after.people[1].hit_points;
        assert!((75..=75 * sides).contains(&loss));
        assert!(after.events.contains(&Event::Hurt {
            by: 0,
            who: 1,
            points: loss,
            with: Skill::Pulse.number().into(),
            mana: 180,
        }));
        let hates = Event::Hates { who: 1, whom: 0 };
        assert_eq!(after.events.contains(&hates), at == 4);
        for id in [0, 2, 3, 4] {
            assert_eq!(after.people[id].hit_points, seen[0].people[id].hit_points);
        }
    }
    assert!(reads(&seen[4], 0, "fills the room with radiance"));
    assert!(reads(&seen[4], 2, "deafening boom"));
    assert!(!reads(&seen[4], 3, "boom"));
    assert!(reads(&seen[6], 0, "whooshing sound"));
    assert!(reads(&seen[6], 4, "person1 is hit by the shockwave!"));
    assert!(seen[10].rites.len() == 1 && seen[11].rites.is_empty());

    // A roll of 100 fails even with the greatest chance.
    let failed = compare(&scene, std::slice::from_ref(&pulse), 177);
    assert_eq!(
        (failed[0].people[0].mana, failed[0].people[0].waits),
        (240, 48)
    );
    assert!(failed[0].rites.is_empty() && reads(&failed[0], 0, "fail to create"));

    // A miss still provokes its target with a zero-point damage call.
    let mut unpractised = scene.clone();
    unpractised.people[0].knows = vec![(Skill::Pulse, 1)];
    let misses = compare(&unpractised, &steps[..5], 0);
    assert_eq!(misses[4].drawn, 1);
    assert!(misses[4].events.iter().any(|e| matches!(
        e,
        Event::Hurt {
            by: 0,
            who: 1,
            points: 0,
            ..
        }
    )));

    // The second pulse has its own timer, even in the same room.
    let mut together = steps.clone();
    together.insert(2, pulse.clone());
    let both = compare(&scene, &together, 0);
    assert_eq!(both[2].rites.len(), 2);
    assert_eq!(both[5].drawn, 152);
    assert!(both.last().unwrap().rites.is_empty());

    // A shield ends this very wave. The older enemy is spared. The next
    // listener is outside combat and must not hear the interrupted wave.
    let shield = Person {
        shield: Shield::Kills,
        ..enemy.clone()
    };
    let ends = in_a_field(vec![caster.clone(), enemy.clone(), near, shield]);
    let seen = compare(&ends, &steps, 0);
    let last = seen.last().unwrap();
    assert!(last.people[0].room.is_none() && last.rites.is_empty());
    assert_eq!(last.people[1].hit_points, seen[0].people[1].hit_points);
    assert!(!reads(&seen[4], 2, "deafening boom"));

    // Reusing the number between waves cannot revive the timer.
    let empty = in_a_field(vec![caster, enemy]);
    let mut rebuilt = steps[..5].to_vec();
    rebuilt.extend([
        Next::GoesTo(0, Place::Near),
        Next::GoesTo(1, Place::Near),
        Next::Rebuild,
        Next::GoesTo(1, Place::Here),
        Next::Pulses(1),
        Next::Second,
        Next::Second,
    ]);
    let seen = compare(&empty, &rebuilt, 0);
    assert_eq!(seen[4].rites.len(), 1);
    assert!(
        seen[5..]
            .iter()
            .all(|one| one.rites.is_empty() && one.events.is_empty())
    );
}

fn notes(scene: &Scene, all: &[Next], seen: &[Seen]) {
    let reads = |one: usize, what: &str| {
        let mut events = seen.iter().flat_map(|seen| &seen.events);
        let is_it = |event: &Event| matches!(event, Event::Reads { who, text } if *who == one as i64 && text.contains(what));
        events.any(is_it)
    };
    for text in TEXTS {
        cover(reads(0, text), text);
    }
    let me = &scene.people[0];
    let last = seen.last().expect("something happens");
    cover(last.people[0].room.is_none(), DIES);
    let mut others = 1..scene.people.len();
    cover(others.any(|who| reads(who, "Some puny mortal")), SPARED);
    // With so much mana, and no peace, it ends only there.
    let is_far = all.contains(&Next::GoesTo(0, Place::Far)) && me.mana == 200;
    let is_calm = scene.flags.has(RoomFlags::PEACEFUL);
    let is_over = reads(0, "aura has been") || reads(0, "aura has melted");
    let lacks = reads(0, "no longer have enough mana");
    cover(
        is_far && !is_calm && !lacks && is_over && !me.is_god,
        ABROAD,
    );
    let burns_there = seen.iter().any(|seen| {
        let is_there = seen.people[0].room == Some(Place::Far.room().0);
        let mut events = seen.events.iter();
        is_there && events.any(|event| matches!(event, Event::Hurt { by: 0, .. }))
    });
    cover(burns_there && me.is_god, STAYS);
}
