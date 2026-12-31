//! `gattack`: several make ready, and one of them leads all who are ready against somebody. Who comes along,
//! what each of them does and pays, and who is ready afterwards, with the server's own `do_group_attack` beside
//! `game::skills`.

use conformance::spells::{Event, Next, Place, Scene, Shield};
use conformance::world::Seeded;
use ephyra::Source;
use game::class::Class;
use game::random::Random;
use game::skills::Skill;
use game::skills::feats::feat;
use game::world::flags::AffectFlags;
use rules::position::Position;

use crate::spells::{in_a_field, person, rarely, rig, somebody};
use crate::{cover, feats, reaches};

/// A practised monk fails on exactly one draw. Try both sides of that boundary with other
/// monks ready, including a shield that kills the leader before the next monk rushes out.
fn monks(g: &mut Source) -> (Scene, String, u64) {
    let mut leader = somebody();
    leader.is_also(Class::Monk, 40);
    leader.knows.push((Skill::GroupAttack, 100));
    leader.affected = leader.affected.with(AffectFlags::GROUP);
    let mut other = leader.clone();
    other.follows = Some(0);
    other.is_ready = true;
    let mut people = vec![leader, somebody().into_monster(), other];
    let situation = g.int(0..5);
    match situation {
        1 => people[1].shield = Shield::Kills,
        // Each of the two blows is 40 dice of six, about 140 points.
        2 => people[1].hit_points = 200,
        3 => people.push(people[2].clone()),
        4 => people[1].flees = true,
        _ => {}
    }
    let roll = if situation == 0 { 100 } else { 99 };
    let seed = (0..10_000)
        .find(|&seed| Seeded::new(seed).percent() == roll)
        .expect("a seed on each side of the last successful roll");
    (in_a_field(people), "gattack person1".to_owned(), seed)
}

/// Mostly the first one leads a group, and some of all who are there have made ready, of the group or not.
fn scene(g: &mut Source) -> (Scene, String, u64) {
    if rarely(g, 5) {
        return monks(g);
    }
    let named = feat(Skill::MonkKick).expect("it is in the table");
    let (mut scene, _, seed) = feats::scene(g, Skill::GroupAttack, named, "gattack");
    let people = &mut scene.people;
    if !rarely(g, 5) {
        let me = &mut people[0];
        (me.position, me.mana) = (Position::Standing, 200);
        for flag in [
            AffectFlags::BLIND,
            AffectFlags::CHARM,
            AffectFlags::PARALYSIS,
        ] {
            me.affected = me.affected.without(flag);
        }
    }
    while people.len() < 4 && !rarely(g, 4) {
        let another = person(g, people);
        people.push(another);
    }
    people[0].is_ready = rarely(g, 4);
    people[0].affected = people[0].affected.with(AffectFlags::GROUP);
    for (who, one) in people.iter_mut().enumerate().skip(1) {
        one.is_ready = !rarely(g, 4);
        if !rarely(g, 4) {
            one.place = Place::Here;
        }
        // Mostly the second one is attacked by all the others.
        if rarely(g, 4) == (who == 1) {
            one.follows = Some(0);
            one.affected = one.affected.with(AffectFlags::GROUP);
        } else {
            one.follows = None;
        }
    }
    if let Some(enemy) = people.get_mut(1) {
        enemy.hit_points = *g.weighted(&[(3, 100_000), (1, 1), (2, 300), (2, 1_000)]);
    }
    let others = people.iter().enumerate().skip(1);
    let strangers: Vec<usize> = others
        .filter(|(_, one)| one.follows.is_none() && one.place == Place::Here)
        .map(|(who, _)| who)
        .collect();
    let whom = match strangers[..] {
        [] => g.int(0..=people.len()),
        _ => *g.pick(&strangers),
    };
    let typed = match g.weighted(&[(12, 0), (4, 1), (1, 2), (1, 3), (1, 4), (1, 5)]) {
        0 => format!(" person{whom}"),
        1 => String::new(),
        2 => "   ".to_owned(),
        3 => format!("  person{whom} now"),
        4 => format!(" the person{whom}"),
        _ => (*g.pick(&[" self", " person1", " nobody"])).to_owned(),
    };
    (scene, format!("gattack{typed}"), seed)
}

/// All goes the same way in both servers, and each of these comes up.
#[test]
fn an_ambush_goes_as_in_the_server() {
    let outcomes = [
        "makes ready",
        "is ready already",
        "badly",
        "nobody is called so",
        "may not",
        "alone",
        "with one more",
        "with two more",
        "whoever leads counts twice",
        "whoever is attacked dies, and the others only wait no longer",
        "whoever is attacked dies of the second one",
        "whoever leads dies, and the others come nevertheless",
        "whoever is attacked runs away",
        "somebody else stays ready",
    ];
    let mut server = rig();
    // Whoever is back before the next second never stopped waiting. Next time they stay away.
    let mut waiting = somebody();
    waiting.is_ready = true;
    let together = in_a_field(vec![waiting.clone(), waiting]);
    let steps = [
        Next::GoesTo(1, Place::Near),
        Next::Pulses(1),
        Next::GoesTo(1, Place::Here),
        Next::Second,
        Next::GoesTo(1, Place::Near),
        Next::Pulses(1),
        Next::Second,
        // A field with the same number is a different field. The next second ends the last wait.
        Next::GoesTo(0, Place::Near),
        Next::Rebuild,
        Next::GoesTo(0, Place::Here),
        Next::Pulses(1),
        Next::Second,
    ];
    let seen = together.server_goes_on(&mut server, &steps, 0);
    assert_eq!(together.ours_goes_on(&steps, 0), seen);
    let ready: Vec<_> = seen.iter().map(|one| one.ready.as_slice()).collect();
    let expected: [&[usize]; 6] = [&[0, 1], &[0, 1], &[0, 1], &[0], &[0], &[]];
    assert_eq!(ready, expected);
    reaches(&outcomes, 3_000, scene, |(scene, line, seed)| {
        let (theirs, _) = scene.server_reads(&mut server, &line, seed);
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");

        let reads = |what: &str| {
            let mut events = theirs.events.iter();
            events
                .any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains(what)))
        };
        for (outcome, text) in [
            ("makes ready", "You are now ready"),
            ("is ready already", "You are already preparing"),
            ("badly", "but fail utterly"),
            ("nobody is called so", "Nobody here by that name"),
            ("may not", "You can't attack that person"),
        ] {
            cover(reads(text), outcome);
        }
        let blows = theirs.events.iter().filter_map(|event| match event {
            Event::Hurt { who, .. } => Some(*who as usize),
            _ => None,
        });
        let blows: Vec<usize> = blows.collect();
        let Some(whom) = blows.first() else { return };
        let room = |who: usize| theirs.people[who].room;
        let is_dead = room(*whom).is_none();
        let somebody_else_comes = theirs.events.iter().any(|event| {
            matches!(event, Event::Reads { who, text } if *who > 0 && text.contains("You rush out"))
        });
        let gave_up = { scene.people.iter().enumerate().skip(1) }.filter(|(who, one)| {
            one.is_ready && !theirs.ready.contains(who) && room(*who).is_some()
        });
        for (outcome, is_so) in [
            ("alone", blows.len() == 1),
            ("with one more", blows.len() == 2),
            ("with two more", blows.len() == 3),
            ("whoever leads counts twice", scene.people[0].is_ready),
            (
                "whoever is attacked dies, and the others only wait no longer",
                is_dead && blows.len() == 1 && gave_up.count() > 0,
            ),
            (
                "whoever is attacked dies of the second one",
                is_dead && blows.len() == 2,
            ),
            (
                "whoever leads dies, and the others come nevertheless",
                room(0).is_none() && somebody_else_comes,
            ),
            ("whoever is attacked runs away", room(*whom) == Some(2)),
            ("somebody else stays ready", !theirs.ready.is_empty()),
        ] {
            cover(is_so, outcome);
        }
    });
    conformance::inventory::behavior::shows_behaviors(
        "ambush::an_ambush_goes_as_in_the_server",
        &[conformance::inventory::behavior::Observation::paired(
            "timer",
            "group attack",
            "ambush::an_ambush_goes_as_in_the_server",
            "timer:group_attack",
            "cmd:ambush",
            "ambush_matched",
            "ambush_matched",
        )],
    );
}
