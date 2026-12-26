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
    assert_eq!(scene.ours_goes_on(&all, 4), theirs);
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
