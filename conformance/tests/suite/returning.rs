//! `return`: whoever is in another body goes back into their own one. What everybody reads, who stops
//! following whom, whose fights go on and where the things are is the same as with the server's own
//! `do_return`. What their life and their gold come to is in `suite/effects/bodies.rs`.

use conformance::spells::{
    At, Body, COCOON, Event, KINDS, Kinds, POOL, Person, Place, Scene, Thing,
};
use ephyra::Source;
use game::skills::Skill;
use game::world::code::Sector;
use game::world::flags::{AffectFlags, RoomFlags};
use game::world::live::Slot;
use game::world::number::ItemNumber;
use rules::position::Position;

use crate::feats::grown;
use crate::spells::{CHARMED, change, classes, person, rarely, rig};
use crate::{cover, reaches};

/// Some hide, are not seen or are in a rage, and that ends as a fight goes along.
fn in_disguise(g: &mut Source, who: &mut Person) {
    for (flag, one_in) in [
        (AffectFlags::HIDE, 6),
        (AffectFlags::SNEAK, 6),
        (AffectFlags::BERSERK, 4),
        (AffectFlags::INVISIBLE, 6),
    ] {
        if rarely(g, one_in) {
            who.affected = who.affected.with(flag);
        }
    }
    if rarely(g, 5) {
        who.grown = grown(g, Skill::ChameleonSkin);
        who.affected = who.affected.without(AffectFlags::HIDE);
    }
    if rarely(g, 5) {
        let gives = change(0, 0, AffectFlags::INVISIBLE.0);
        who.under.push((Skill::Invisibility, 5, gives));
        who.affected = who.affected.without(AffectFlags::INVISIBLE);
    }
}

/// Somebody who types `return`, mostly in the shape of a monster.
fn in_a_body(g: &mut Source, others: &[Person]) -> Person {
    let mut who = Person {
        body: Body::Player,
        follows: None,
        flees: false,
        hit_points: 100,
        classes: classes(g),
        ..person(g, others)
    };
    let kinds = KINDS.map(|(kind, ..)| kind);
    let kind = *g.pick(&kinds);
    let shape = *g.weighted(&[(2, kind), (1, POOL), (1, COCOON)]);
    who = match g.weighted(&[(12, 0), (2, 1), (1, 2), (1, 3)]) {
        0 => who.in_shape_of(shape),
        1 => who.of_kind(shape),
        2 => who,
        // Nobody is in it.
        _ => Person {
            is_away: true,
            ..who.of_kind(kind)
        },
    };
    // Whoever is in a group or charmed in the scene is so by an effect, which goes along, but in the
    // game a flag does it.
    who.affected = who.affected.without(AffectFlags::GROUP);
    in_disguise(g, &mut who);
    who.position = *g.weighted(&[
        (8, Position::Standing),
        (1, Position::Sitting),
        (1, Position::Sleeping),
    ]);
    if !others.is_empty() && g.bool() {
        who.follows = Some(g.int(0..others.len()));
        if g.bool() {
            who.under.push(CHARMED);
        }
    }
    who
}

/// Who is there, and which of them goes back.
fn scene(g: &mut Source) -> (Scene, usize) {
    let mut people = Vec::new();
    for _ in 0..g.int(0..3) {
        people.push(person(g, &people));
    }
    let who = people.len();
    people.push(in_a_body(g, &people));
    for _ in 0..g.int(1..3) {
        let mut other = person(g, &people);
        if g.bool() {
            other.follows = Some(who);
        }
        people.push(other);
    }
    let others: Vec<usize> = (0..people.len()).filter(|other| *other != who).collect();
    for other in &others {
        people[*other].hit_points = people[*other].hit_points.max(1);
        in_disguise(g, &mut people[*other]);
        if rarely(g, 3) {
            people[*other].fights = Some(who);
        }
    }
    if g.bool() {
        people[who].fights = Some(*g.pick(&others));
    }
    // Nobody rides who is in another room.
    let is_beside = |other: &usize| people[*other].place == people[who].place;
    let beside: Vec<usize> = others.iter().copied().filter(is_beside).collect();
    if !beside.is_empty() && rarely(g, 6) {
        people[*g.pick(&beside)].rides = Some(who);
    } else if !beside.is_empty() && rarely(g, 6) {
        people[who].rides = Some(*g.pick(&beside));
    }
    let numbers = [3022, 3032, 3042, 3050].map(ItemNumber);
    let slots = [Slot::Wielded, Slot::Held, Slot::Body, Slot::Light];
    let mut things = Vec::new();
    for (slot, number) in slots.into_iter().zip(numbers) {
        if rarely(g, 3) {
            things.push(Thing::new(At::Worn(who, slot), number));
        }
        if rarely(g, 3) {
            things.push(Thing::new(At::Carried(who), number));
        }
    }
    let scene = Scene {
        sector: Sector::Field,
        flags: RoomFlags::default(),
        rooms: Vec::new(),
        without: None,
        doors: Vec::new(),
        sky: 0,
        sun: 1,
        is_dark: rarely(g, 8),
        snows: false,
        people,
        things,
        kinds: Kinds::Some,
    };
    (scene, who)
}

#[test]
fn whoever_comes_back_is_seen_alike() {
    let outcomes = [
        "out of a pool",
        "out of a cocoon",
        "out of any other shape",
        "out of a borrowed monster",
        "at home already",
        "nobody is in it",
        "they follow no longer",
        "somebody follows them no longer",
        "a fight goes along",
        "somebody hides no longer",
        "somebody comes to their senses",
        "with their things",
        "in the dark",
        "somebody falls off",
        "they still fight somebody when nobody fought them",
    ];
    let mut server = rig();
    reaches(&outcomes, 2_500, scene, |(scene, who)| {
        let theirs = scene.server_returns(&mut server, who);
        assert_eq!(scene.ours_returns(who), theirs);

        let is = &scene.people[who];
        let reads = |what: &str| {
            let mut events = theirs.events.iter();
            events.any(|event| matches!(event, Event::Reads { text, .. } if text.contains(what)))
        };
        let is_back = is.is_shape() && theirs.events.contains(&Event::Saved { who: who as i64 });
        cover(is_back && is.body == Body::ShapeOf(POOL), outcomes[0]);
        cover(is_back && is.body == Body::ShapeOf(COCOON), outcomes[1]);
        cover(is_back && reads("turns liquid"), outcomes[2]);
        cover(is.is_monster() && !is.is_away, outcomes[3]);
        cover(reads("Arglebargle"), outcomes[4]);
        cover(is.is_monster() && is.is_away, outcomes[5]);
        cover(is_back && is.follows.is_some(), outcomes[6]);
        cover(is_back && reads("following you."), outcomes[7]);
        let me = who as i64;
        let of_mine = |(one, other): &(i64, i64)| *one == me || *other == me;
        cover(is_back && theirs.fights.iter().any(of_mine), outcomes[8]);
        cover(is_back && (reads("reveal") || reads("hiding")), outcomes[9]);
        cover(is_back && reads("senses"), outcomes[10]);
        cover(is_back && !scene.things.is_empty(), outcomes[11]);
        cover(
            is_back && scene.is_dark && is.place == Place::Here,
            outcomes[12],
        );
        let mut others = scene.people.iter();
        cover(
            is_back && others.any(|other| other.rides == Some(who)),
            outcomes[13],
        );
        let alone = scene.people.iter().all(|other| other.fights != Some(who));
        let fights_on = is
            .fights
            .is_some_and(|at| theirs.fights.contains(&(me, at as i64)));
        cover(is_back && alone && fights_on, outcomes[14]);
    });
}
