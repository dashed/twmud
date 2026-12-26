//! Whom a spell takes elsewhere.

use conformance::spells::{
    Body, Elsewhere, Event, GATES, HOME_OF_THE_WRAITH, KINDS, Person, Place, Scene, Seen,
};
use ephyra::Source;
use game::class::{Class, Classes, Levels};
use game::skills::Skill;
use game::world::code::Sector;
use game::world::flags::{
    AffectFlags, Immunities, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags,
};
use game::world::number::RoomNumber;
use game::world::template::Immunity;

use super::{rarely, somebody};

/// What magic.c says in each of them. What it puts together from names is not here.
pub(super) fn texts(spell: Skill) -> Vec<&'static str> {
    let stars = [
        "An unseen force prevents you from entering the Astral Plane.\n\r",
        "I'm sorry, this spell is having technical difficulties.\n\r",
        "$n opens a rift in space and steps in!!",
        "You are blinded for a moment as $n appears in a flash of light!",
    ];
    match spell {
        Skill::AstralWalk | Skill::GroupAstral => stars.to_vec(),
        Skill::WordOfRecall => vec![
            "Monsters cannot recall!\n\r",
            "You are completely lost!\n\r",
            "An unknown force keeps you where you are.\n\r",
            "An unknown force keeps you here.\n\r",
            "$n disappears in a puff of smoke!",
            "$n suddenly appears in a puff of smoke!",
        ],
        Skill::GroupRecall => vec![
            "You are completely lost!\n\r",
            "An unknown force keeps you where you are.\n\r",
            "An unknown force keeps you here.\n\r",
            "$n disappears in a puff of smoke!",
            "$n suddenly appears in a puff of smoke!",
        ],
        Skill::NatureWalk => vec![
            "You must be outdoors to go on a nature walk.\n\r",
            "You cannot walk there since it is not outdoors.\n\r",
            "An unknown force prevents you from travelling to this creature.\n\r",
            "Nature comes to the assistance of $n and whisks them away!",
            "You feel a rush of wind as $n suddenly appears!",
        ],
        Skill::Teleport => vec![
            "Your spell has no effect.\n\r",
            "You feel momentarily disoriented.\n\r",
            "Nothing happens.\n",
            "$n slowly fades out of existence.",
            "$n slowly fades in to existence.",
        ],
        Skill::Summon => vec![
            "An unseen presence in the room stops you from calling others here.\n\r",
            "It is rude to attempt to summon someone so much greater than you.\r\n",
            "You failed.\n\r",
            "$N struggles violently, and all of $S items are destroyed!",
            "A wave of nausea overcomes you.  You collapse!\n\r",
            "$n disappears suddenly.",
            "$n arrives suddenly.",
            "$n has summoned you!",
            "$n growls at you furiously!",
            "$n growls furiously at $N!",
        ],
        _ => panic!("{spell:?} takes nobody elsewhere"),
    }
}

/// What has come of it, besides its texts.
pub(super) fn noted(seen: &Seen, said: &[String]) -> Vec<&'static str> {
    let mut outcomes = Vec::new();
    let mut struck = None;
    for event in &seen.events {
        match event {
            Event::Looks { .. } => outcomes.push("looks around"),
            Event::Trapped { .. } => outcomes.push("in a deadly room"),
            Event::Struck { who, .. } => {
                outcomes.push("struck");
                struck = Some(who);
            }
            _ => {}
        }
    }
    let there = |who: usize| seen.people.get(who).and_then(|one| one.room);
    if struck.is_some() && there(0) == Some(Place::Near.room().0) {
        outcomes.push("struck, and away");
    }
    if seen
        .events
        .iter()
        .filter(|event| matches!(event, Event::Looks { .. }))
        .count()
        > 1
    {
        outcomes.push("several go");
    }
    for (outcome, part) in [
        ("not to be called", "cannot be summoned."),
        ("aggressive", "summoned aggressive"),
        ("no gate", "Target room"),
        ("no target", "Who do you wish to nature walk to?"),
    ] {
        let logs = seen.events.iter().filter_map(|event| match event {
            Event::Logged(text) | Event::Reads { text, .. } => Some(text),
            _ => None,
        });
        if said.iter().chain(logs).any(|text| text.contains(part)) {
            outcomes.push(outcome);
        }
    }
    outcomes
}

/// What becomes of those who rode before, when they are in another room than before, or their mount is.
pub(super) fn of_riders(seen: &Seen, before: &[Person]) -> Vec<&'static str> {
    let mut outcomes = Vec::new();
    for (who, was) in before.iter().enumerate() {
        let Some(mount) = was.rides else {
            continue;
        };
        let there = |who: usize| seen.people.get(who).and_then(|one| one.room);
        let (Some(rider), Some(beast)) = (there(who), there(mount)) else {
            continue;
        };
        if rider != beast {
            assert_eq!(seen.people[who].mount, -1, "nobody rides from afar");
            outcomes.push("the mount stays");
        } else if rider != was.place.room().0 && seen.people[who].mount == mount as i64 {
            outcomes.push("the mount comes along");
        }
    }
    outcomes
}

/// Rooms that let somebody out or in or do not, and people who are in others.
pub(super) fn on_the_way(g: &mut Source, scene: &mut Scene) {
    let anywhere = |g: &mut Source, number: i64, sector, flags: RoomFlags| {
        let mut flags = flags;
        for flag in [
            RoomFlags::NO_TRAVEL_OUT,
            RoomFlags::NO_TRAVEL_IN,
            RoomFlags::NO_RECALL,
            RoomFlags::IMMORT_RM,
            RoomFlags::GOD_RM,
            RoomFlags::BRUJAH_RM,
            RoomFlags::INDOORS,
            RoomFlags::TUNNEL,
            RoomFlags::DEATH,
        ] {
            if rarely(g, 12) {
                flags = flags.with(flag);
            }
        }
        Elsewhere {
            number: RoomNumber(number),
            sector,
            flags,
            most: g.int(1..5),
        }
    };
    if rarely(g, 2) {
        // Magic leads to few rooms. One is always open.
        let far = GATES.into_iter().chain([HOME_OF_THE_WRAITH]);
        let closed = (3..8).chain(3001..3033).chain(far.map(|room| room.0));
        scene.rooms.extend(closed.map(|number| Elsewhere {
            number: RoomNumber(number),
            sector: Sector::Inside,
            flags: RoomFlags::NO_TRAVEL_IN,
            most: 0,
        }));
    }
    scene.rooms.push(anywhere(g, 1, scene.sector, scene.flags));
    for number in [2, 7, 1000] {
        let sector = *g.weighted(&[
            (3, Sector::Forest),
            (1, Sector::Inside),
            (1, Sector::Desert),
        ]);
        scene
            .rooms
            .push(anywhere(g, number, sector, RoomFlags::default()));
    }
    // Not the last room of the world: the server goes on to draw its number (`spells::moves`).
    scene.without = rarely(g, 5).then(|| *g.pick(&GATES[..3]));

    let is_tied = |who: usize, people: &[Person]| {
        let one = &people[who];
        one.rides.is_some()
            || one.fights.is_some()
            || (people.iter()).any(|other| [other.rides, other.fights].contains(&Some(who)))
    };
    for who in 1..scene.people.len() {
        if !is_tied(who, &scene.people) {
            scene.people[who].place = *g.pick(&[Place::Here, Place::Near, Place::Far]);
        }
    }
    let is_group = rarely(g, 2);
    for (who, one) in scene.people.iter_mut().enumerate() {
        if one.body == Body::Player && rarely(g, 6) {
            // The home goes along into another shape.
            let (kind, ..) = *g.pick(&KINDS);
            *one = one.clone().in_shape_of(kind);
        }
        one.is_lord = one.is_god && rarely(g, 3);
        if one.is_monster() {
            for flag in [
                MonsterFlags::AGGRESSIVE,
                MonsterFlags::META_AGG,
                MonsterFlags::HUGE,
            ] {
                if rarely(g, 5) {
                    one.nature = one.nature.with(flag);
                }
            }
        } else {
            one.home = *g.pick(&[0, 1, 2, 7, 1000, 9_999]);
            for flag in [PlayerFlags::SUMMON, PlayerFlags::BRUJAH] {
                if rarely(g, 8) {
                    one.chosen = one.chosen.with(flag);
                }
            }
        }
        if rarely(g, 10) {
            one.more = one.more.with(MoreAffectFlags::NOSUMMON);
        }
        if is_group && !rarely(g, 5) {
            one.affected = one.affected.with(AffectFlags::GROUP);
            one.follows = (who > 0).then_some(0);
        }
    }
    let caster = &mut scene.people[0];
    if !caster.is_monster() && rarely(g, 2) {
        // Somebody who can call a monster.
        caster.classes = Default::default();
        caster.is_also(Class::Mage, *g.pick(&[60, 90, 124]));
        caster.knows = vec![(Skill::Summon, g.int(80..101))];
    }
    if rarely(g, 2) {
        into_the_wild(g, scene);
    }
}

/// A mage who can call monsters, among those that growl then, of which one in seven strikes: the mage
/// runs from it. The server lets few of these outcomes come up in other scenes. Who comes, who is too
/// strong for that and who strikes is still up to it.
fn into_the_wild(g: &mut Source, scene: &mut Scene) {
    let caster = &mut scene.people[0];
    let level = *g.pick(&[60, 90, 120]);
    caster.classes = Classes::default();
    caster.is_also(Class::Mage, level);
    caster.nature = MonsterFlags::default();
    caster.knows = vec![(Skill::Summon, g.int(80..101))];
    // Nobody is too strong for a god.
    caster.is_god |= rarely(g, 2);
    (caster.rides, caster.fights) = (None, None);
    (caster.hit_points, caster.flees) = (100_000, true);

    let mut wild = |place| Person {
        place,
        body: Body::Monster,
        is_away: rarely(g, 2),
        classes: Classes {
            // The stronger ones hate whoever calls them.
            levels: Levels::one(Class::Warrior, *g.weighted(&[(2, level + 4), (1, 1)])),
            ..Classes::default()
        },
        // They cannot save themselves from it.
        immunity: Immunity {
            susceptible: Immunities::HOLD,
            ..Immunity::default()
        },
        nature: MonsterFlags::AGGRESSIVE,
        ..somebody()
    };
    for one in &mut scene.people[1..] {
        *one = wild(one.place);
    }
    scene.people.extend([Place::Here; 3].map(wild));
}
