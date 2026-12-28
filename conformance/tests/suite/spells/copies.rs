//! `clone`: another thing like one that there is, or none any more.

use conformance::spells::{
    At, Body, Cast, Event, KINDS, Kinds, LIMITED, On, Place, Scene, Seen, Thing, ThingAfter,
};
use conformance::world::Seeded;
use ephyra::Source;
use game::decay::How;
use game::random::Random;
use game::world::number::ItemNumber;

use super::rarely;
use crate::seldom::Brings;

pub(super) const LEADS_TO: [Brings; 1] = [Brings::Each(&[
    "cloned",
    "not quite the same",
    "one of a few",
    "of no kind",
    "a copy that rots",
    "a copy that has hours and stays",
    "without what is in the other one",
    "destroyed",
    "destroyed with what is in it",
    "destroyed on the floor",
    "exactly healthy enough",
])];

/// What the function of the server says, as it stands there, but for what it says of people: the spell is
/// for things alone, and nobody comes that far.
pub(super) const TEXTS: [&str; 7] = [
    "This spell can't be cast while polied.\n\r",
    "You must be at full health for this spell.\n\r",
    "You aren't healthy enough for this spell.\n\r",
    "$n takes out some twine and bubble gum and destroys $p!",
    "You fail to clone $p and destroy it!",
    "Out of twine and bubble gum, $n duplicates $p!",
    "You clone $p!",
];

/// The caster lacks nothing or very little, and there are several things of a kind of which only so many
/// may come into the game, some in others and some that rot.
pub(super) fn likely(g: &mut Source, scene: &mut Scene) {
    let caster = &mut scene.people[0];
    if !rarely(g, 8) {
        caster.mana = 30_000;
        caster.hit_points = match caster.body {
            // As much as they can have, or one less.
            Body::Monster => {
                caster.most.hit_points = caster.most.hit_points.max(2);
                caster.most.hit_points - i32::from(rarely(g, 6))
            }
            _ => 100_000,
        };
    }
    caster.constitution = *g.weighted(&[(1, 3), (1, 4), (4, 10), (1, 18)]);
    if caster.body == Body::Player && rarely(g, 10) {
        let (kind, ..) = *g.pick(&KINDS);
        *caster = caster.clone().in_shape_of(kind);
    }
    let (kind, _) = *g.pick(&LIMITED);
    let first = scene.things.len();
    for _ in 0..g.int(0..5) {
        let at = *g.pick(&[
            At::Carried(0),
            At::OnTheFloor(Place::Here),
            At::OnTheFloor(Place::Near),
        ]);
        scene.things.push(Thing::new(at, kind));
    }
    for (place, thing) in scene.things.iter_mut().enumerate() {
        let is_worn = matches!(thing.at, At::Worn(..));
        if place < first && !is_worn && !rarely(g, 3) {
            *thing = Thing::new(thing.at, kind);
        }
        if place > 0 && !is_worn && rarely(g, 4) {
            thing.at = At::Inside(0);
        }
        if rarely(g, 3) {
            let how = [How::Rots, How::RotsAsPlayer, How::FallsApart, How::Fades].map(Some);
            thing.hours = g.int(1..60);
            // Something out of a save only has them.
            thing.rots = *g.pick(&[how.as_slice(), &[None]].concat());
        }
    }
}

/// What is thrown lies where it begins to go wrong, by the limit and the number of these things: with
/// any other rule one of the two ends another way.
pub(super) fn try_luck(g: &mut Source, scene: &Scene, cast: &mut Cast) {
    let Some(On::Thing(what)) = cast.on else {
        return;
    };
    let number = scene.things[what].number;
    let count = scene.things.iter().filter(|one| one.number == number);
    let count = i32::try_from(count.count()).unwrap();
    let limit = LIMITED.iter().find(|(kind, _)| *kind == number);
    let limit = limit.filter(|_| scene.kinds == Kinds::Some);
    let at_best = match limit {
        Some((_, 1)) => 25,
        Some((_, limit)) if *limit >= count => (limit - count) * 70 / limit,
        _ => 5,
    };
    let throw = (at_best + g.int(0..2)).max(1);
    let from = g.int(0..u64::MAX / 2);
    let mut seeds = (from..).filter(|seed| Seeded::new(*seed).number(1, 100) == throw);
    cast.seed = seeds.next().unwrap();
}

/// The original keeps its old number. The new copy has no such past.
pub(super) fn a_copy_has_no_old_save() {
    let mut caster = super::somebody();
    // Players also have the hit points of their age, above their base.
    caster.most.hit_points = 100;
    caster.mana = 30_000;
    let mut scene = super::in_a_field(vec![caster]);
    scene.things = vec![Thing::from_an_old_save(At::Carried(0))];
    let seed = (0..4096)
        .find(|seed| Seeded::new(*seed).number(1, 100) <= 5)
        .expect("one successful clone");
    let cast = Cast {
        spell: game::skills::Skill::Clone,
        source: game::spells::working::Source::Spell,
        level: 50,
        on: Some(On::Thing(0)),
        seed,
    };
    let (theirs, _) = scene.server(&mut super::rig(), &cast);
    let [original, copy] = &theirs.things[..] else {
        panic!("no copy");
    };
    assert_eq!((original.number, copy.number), (32767, -1));
    assert_eq!(scene.ours(&cast), theirs);
}

/// What has come of it.
pub(super) fn noted(seen: &Seen, scene: &Scene, cast: &Cast) -> Vec<&'static str> {
    let read = |part: &str| {
        seen.events.iter().any(|event| match event {
            Event::Reads { text, .. } => text.contains(part),
            _ => false,
        })
    };
    let (is_cloned, is_destroyed) = (read("You clone "), read("You fail to clone "));
    let caster = &scene.people[0];
    let is_exact = matches!(caster.body, Body::Monster)
        && caster.most.hit_points == caster.hit_points
        && (is_cloned || is_destroyed);
    let copy = seen.things.last().filter(|_| is_cloned);
    let is_limited = |number: i64| {
        let kinds = LIMITED.iter().map(|(ItemNumber(kind), _)| i64::from(*kind));
        kinds.into_iter().any(|kind| kind == number)
    };
    let is_alike = |copy: &ThingAfter| {
        let mut others = seen.things[..seen.things.len() - 1].iter();
        others.any(|one| {
            one.number == copy.number
                && (&one.values, &one.effects) == (&copy.values, &copy.effects)
        })
    };
    let holds = |what: usize| {
        let inside = At::Inside(what);
        scene.things.iter().any(|thing| thing.at == inside)
    };
    let copied = match cast.on {
        Some(On::Thing(what)) => Some(what),
        _ => None,
    };
    let is_one_less = seen.things.len() + 1 < scene.things.len();
    [
        ("cloned", is_cloned),
        (
            "not quite the same",
            copy.is_some_and(|copy| !is_alike(copy)),
        ),
        (
            "one of a few",
            copy.is_some_and(|copy| is_limited(copy.number)),
        ),
        ("of no kind", copy.is_some_and(|copy| copy.number < 0)),
        ("a copy that rots", copy.is_some_and(|copy| copy.rots >= 0)),
        (
            "a copy that has hours and stays",
            copy.is_some_and(|copy| copy.rots < 0 && copy.hours > 0),
        ),
        (
            "without what is in the other one",
            copy.is_some() && copied.is_some_and(holds),
        ),
        ("destroyed", is_destroyed),
        (
            "destroyed with what is in it",
            is_one_less && is_destroyed && (0..scene.things.len()).any(holds),
        ),
        (
            "destroyed on the floor",
            is_destroyed
                && seen
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Logged(_))),
        ),
        ("exactly healthy enough", is_exact),
    ]
    .into_iter()
    .filter_map(|(outcome, is_so)| is_so.then_some(outcome))
    .collect()
}
