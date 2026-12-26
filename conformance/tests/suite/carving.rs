//! `sample`, `ration` and `tan`: what somebody makes of a corpse. Whose it can be and how much is left of it,
//! what it costs, and all that the new thing is, with the server's own functions beside `game::skills`.

use conformance::spells::{At, Body, CORPSE, Dead, Event, Left, Place, Scene, Seen, Thing};
use ephyra::Source;
use game::class::Class;
use game::skills::Skill;
use game::skills::feats::feat;
use game::world::flags::AffectFlags;
use game::world::number::{ItemNumber, MonsterNumber};
use rules::position::Position;

use crate::spells::{in_a_field, rarely, rig, somebody};
use crate::{cover, feats, reaches};

const BAG: ItemNumber = ItemNumber(3032);
/// The corpse of a frost giant, from a file of the world. It was nobody's.
const OF_NOBODY: ItemNumber = ItemNumber(9490);

pub(super) fn corpse(g: &mut Source, at: At) -> Thing {
    let mut corpse = Thing::new(at, CORPSE);
    // How often somebody took a sample, and one.
    let taken = *g.weighted(&[(6, 1), (2, 2), (2, 3), (2, 4), (2, 5), (1, 0)]);
    corpse.values = [35, 0, taken, 0];
    corpse.died = (!rarely(g, 6)).then(|| Dead::Monster(MonsterNumber(g.int(50..=108))));
    corpse.left = Some(Left {
        what: g.weighted(&[(8, "corpse"), (1, "carcass"), (1, "remains")]),
        name: g.pick(&["goblin", "deer", "Evalynn"]),
        level: g.int(0..=127),
        weight: *g.weighted(&[(2, 69), (2, 70), (2, 120), (4, 200), (1, 1)]),
    });
    corpse
}

/// Somebody has learned this, and there are corpses and other things on the floor, or they carry one.
fn scene(g: &mut Source, skill: Skill, command: &str) -> (Scene, u64) {
    let melt = feat(Skill::Melt).expect("it is in the table");
    let (mut scene, _, seed) = feats::scene(g, skill, melt, command);
    let me = &mut scene.people[0];
    if !rarely(g, 6) {
        (me.position, me.mana, me.fights) = (Position::Standing, 200, None);
        for flag in [
            AffectFlags::BLIND,
            AffectFlags::CHARM,
            AffectFlags::PARALYSIS,
        ] {
            me.affected = me.affected.without(flag);
        }
        scene.is_dark = false;
    }
    if skill == Skill::Sample && g.bool() {
        // From 40 and from 50 on they get one more out of each.
        me.is_also(Class::Shifter, *g.pick(&[39, 40, 49, 50]));
    }
    // A monster has the level of its kind.
    if skill == Skill::Tan && me.body == Body::Player && rarely(g, 3) {
        for level in &mut me.classes.levels.0 {
            *level = (*level).min(17);
        }
    }
    for _ in 0..*g.weighted(&[(1, 0), (6, 1), (3, 2)]) {
        let at = match rarely(g, 4) {
            true => At::Carried(0),
            false => At::OnTheFloor(Place::Here),
        };
        let one = match g.weighted(&[(8, 0), (1, 1), (1, 2)]) {
            0 => corpse(g, at),
            1 => Thing::new(at, OF_NOBODY),
            _ => Thing::new(at, BAG),
        };
        scene.things.push(one);
        if rarely(g, 3) {
            let within = At::Inside(scene.things.len() - 1);
            scene.things.push(Thing::new(within, ItemNumber(3042)));
        }
    }
    (scene, seed)
}

/// What they type, which mostly means something that is there.
fn line(g: &mut Source, scene: &Scene, command: &str) -> String {
    let is_whole = |thing: &&Thing| !matches!(thing.at, At::Inside(_));
    let last = scene.things.iter().rfind(is_whole);
    let name = match last {
        Some(Thing {
            left: Some(left), ..
        }) => left.what,
        Some(Thing { number: BAG, .. }) => "bag",
        _ => "corpse",
    };
    match g.weighted(&[(10, 0), (1, 1), (1, 2), (1, 3), (1, 4), (1, 5)]) {
        0 => format!("{command} {name}"),
        1 => format!("{command} 2.{name}"),
        2 => format!("{command} the {name}"),
        3 => format!("{command} {name} more"),
        4 => format!("{command} goblin"),
        _ => command.to_owned(),
    }
}

/// All goes the same way in both servers, and what comes of it.
fn alike(
    outcomes: &[&str],
    (skill, command): (Skill, &'static str),
    line: fn(&mut Source, &Scene, &str) -> String,
    mut notes: impl FnMut(&Scene, &Seen, &dyn Fn(&str) -> bool),
) {
    let mut server = rig();
    let scenes = move |g: &mut Source| {
        let (scene, seed) = scene(g, skill, command);
        let line = line(g, &scene, command);
        (scene, line, seed)
    };
    reaches(outcomes, 1_500, scenes, |(scene, line, seed)| {
        let (theirs, _) = scene.server_reads(&mut server, &line, seed);
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");
        let reads = |what: &str| {
            let mut events = theirs.events.iter();
            events
                .any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains(what)))
        };
        notes(&scene, &theirs, &reads);
    });

    // A good roll costs the full price, but if make_object fails the command returns
    // before WAIT_STATE. A bad roll never asks for the missing kind and still waits.
    let (typed, price, on_failure) = match skill {
        Skill::Ration => ("ration corpse", 10, 1),
        Skill::Sample => ("sample corpse", 100, 2),
        Skill::Tan => ("tan helm", 15, 4),
        _ => unreachable!(),
    };
    let mut one = somebody();
    one.is_also(Class::Ranger, 50);
    one.is_also(Class::Shifter, 50);
    let mut scene = in_a_field(vec![one]);
    let mut left = Thing::new(At::OnTheFloor(Place::Here), CORPSE);
    left.values = [35, 0, 1, 0];
    left.died = Some(Dead::Monster(MonsterNumber(50)));
    left.left = Some(Left {
        what: "corpse",
        name: "deer",
        level: 10,
        weight: 120,
    });
    scene.things.push(left);
    scene.kinds = conformance::spells::Kinds::None;
    for (known, cost, rounds) in [(100, price, 0), (1, price / 2, on_failure)] {
        scene.people[0].knows = vec![(skill, known)];
        // Seed 4 gives 8 in 101.
        let (theirs, _) = scene.server_reads(&mut server, typed, 4);
        let who = &theirs.people[0];
        assert_eq!((who.mana, who.waits), (100 - cost, rounds * 12), "{typed}");
        assert_eq!(scene.ours_reads(typed, 4), theirs, "{typed}");
    }
}

#[test]
fn a_shifter_takes_the_same_samples_as_in_the_server() {
    const TEXTS: [(&str, &str); 6] = [
        ("nothing like that", "do not see a corpse by that name"),
        ("too tough", "much too tough"),
        ("no corpse", "only get samples from corpses"),
        ("used up", "no more good samples"),
        ("badly", "You fail at your attempt"),
        ("well", "cut out a clean wafer"),
    ];
    let outcomes = [
        &TEXTS.map(|(outcome, _)| outcome)[..],
        &["of a player", "the fourth one"],
    ]
    .concat();
    let sample = (Skill::Sample, "sample");
    alike(&outcomes, sample, line, |scene, theirs, reads| {
        for (outcome, text) in TEXTS {
            cover(reads(text), outcome);
        }
        if let Some(new) = theirs.things.get(scene.things.len()) {
            cover(new.values[2] == 0, "of a player");
            cover(
                theirs.things.iter().any(|thing| thing.values[2] == 5),
                "the fourth one",
            );
        }
    });
}

#[test]
fn a_ranger_carves_the_same_rations_as_in_the_server() {
    const TEXTS: [(&str, &str); 5] = [
        ("nothing like that", "That's not here."),
        ("no corpse", "You can't carve that!"),
        ("too light", "There is no good meat left on it.\n\r"),
        ("badly", "can't seem to locate"),
        ("well", "You carve up a fat ration."),
    ];
    let outcomes = [
        &TEXTS.map(|(outcome, _)| outcome)[..],
        &["a bad one", "one with a flag"],
    ]
    .concat();
    let ration = (Skill::Ration, "ration");
    alike(&outcomes, ration, line, |scene, theirs, reads| {
        for (outcome, text) in TEXTS {
            cover(reads(text), outcome);
        }
        if let Some(new) = theirs.things.get(scene.things.len()) {
            cover(new.values[3] == 1, "a bad one");
            cover(new.effects[0][0] != 0, "one with a flag");
        }
    });
}

#[test]
fn a_hide_is_tanned_as_in_the_server() {
    const TEXTS: [(&str, &str); 4] = [
        ("nothing like that", "The following are your choices:"),
        ("no corpse", "You need a corpse to tan hides"),
        ("badly", "You botch the effort"),
        ("well", "You ply your trade"),
    ];
    let line = |g: &mut Source, _: &Scene, command: &str| {
        let what = *g.pick(&[
            "leggings",
            "sleeves",
            "helm",
            "gauntlets",
            "boots",
            "hauberk",
            "shield",
            "whip",
            "whip",
            "whip",
        ]);
        match g.weighted(&[(12, 0), (1, 1), (1, 2)]) {
            0 => format!("{command}  {what}"),
            1 => format!("{command} {what} more"),
            _ => command.to_owned(),
        }
    };
    let outcomes = [
        &TEXTS.map(|(outcome, _)| outcome)[..],
        &[
            "a whip",
            "a whip of a beginner",
            "with a property",
            "one that they carry",
        ],
    ]
    .concat();
    let tan = (Skill::Tan, "tan");
    alike(&outcomes, tan, line, |scene, theirs, reads| {
        for (outcome, text) in TEXTS {
            cover(reads(text), outcome);
        }
        // The corpse is gone, so the new one is the last.
        let new = theirs.things.last().filter(|_| reads("You ply your trade"));
        if let Some(new) = new {
            let is_a_whip = new.number == 6648;
            // Its dice had no sides below level 18.
            assert!(!is_a_whip || new.values[2] > 0, "{new:?}");
            cover(is_a_whip, "a whip");
            cover(is_a_whip && new.level < 4, "a whip of a beginner");
            cover(new.effects[0][0] != 0, "with a property");
            let is_there = |thing: &Thing| thing.at == At::OnTheFloor(Place::Here);
            cover(!scene.things.iter().any(is_there), "one that they carry");
        }
    });
}
