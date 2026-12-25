//! Spells after which the caster has another shape.

use conformance::spells::{Body, Cast, Event, On, Person, Place, Scene, Seen};
use ephyra::Source;
use game::skills::Skill;
use game::spells::working;
use game::world::code::Sector;
use rules::position::Position;

use super::{change, rarely};
use crate::seldom::Brings;

/// What they are afterwards, and why they are as before.
pub(super) const LEADS_TO: &[Brings] = &[
    Brings::These(
        &[Skill::PolymorphSelf],
        &[
            "what they named",
            "the best that they can be",
            "nothing of that name",
        ],
    ),
    Brings::These(&[Skill::Tree], &["a tree", "no tree here"]),
    Brings::Each(&[
        "nobody of that kind",
        "no shape for whoever is not themselves",
        "not out of a thing",
        "nobody there to be in it",
        "they follow no longer",
        "somebody follows them no longer",
        "with their things",
        "still under a spell",
        "with the hit points of the caster",
        "as strong as its kind",
        "with little mana left",
        "on foot",
    ]),
];

/// What the function of the server says, as it stands there.
pub(super) const TEXTS: [&str; 2] = ["$n polymorphs into $N", "You polymorph into $N"];

/// What somebody types who wants another shape.
pub(super) fn words(g: &mut Source) -> &'static str {
    if rarely(g, 3) {
        return "";
    }
    g.pick(&[
        "giant-rat",
        "giant rat",
        "rat",
        "the WOLF",
        "Orc now",
        "orc-hero",
        "hero",
        "troll",
        "green",
        "vampire",
        "treant",
        "unicorn",
        "hydra",
        "leviathan",
        "avatar",
        "wol",
        "zzz",
    ])
}

/// Somebody in their own body, whom others follow, and under something that gives or takes some of what
/// a shape has.
pub(super) fn likely(g: &mut Source, scene: &mut Scene) {
    /// `APPLY_STR`, `APPLY_MOVE` and `APPLY_HITNDAM` in structs.h.
    const STRENGTH: i8 = 1;
    const MOVEMENT: i8 = 14;
    const HIT_AND_DAMAGE: i8 = 40;
    if !rarely(g, 6) {
        scene.sector = *g.pick(&[
            Sector::Field,
            Sector::Forest,
            Sector::Hills,
            Sector::Mountain,
        ]);
    }
    let caster = &mut scene.people[0];
    if caster.body != Body::Player && !rarely(g, 6) {
        let levels = caster.classes.levels;
        *caster = Person {
            body: Body::Player,
            position: Position::Standing,
            ..caster.clone()
        };
        caster.classes = super::classes(g);
        caster.classes.levels = levels;
    }
    for (spell, on, by) in [
        (Skill::Strength, STRENGTH, g.int(1..9)),
        (Skill::Weakness, STRENGTH, g.int(-5..0)),
        (Skill::Web, MOVEMENT, g.int(1..60)),
        (Skill::Adrenalize, HIT_AND_DAMAGE, g.int(1..6)),
        (Skill::Blindness, HIT_AND_DAMAGE, g.int(-9..0)),
    ] {
        if rarely(g, 4) {
            caster.under.push((spell, 7, change(on, by, 0)));
        }
    }
    let leads = |who: &Person| who.place == Place::Here && who.follows.is_none();
    let has_leader = scene.people.get(1).is_some_and(leads) && rarely(g, 4);
    if has_leader {
        scene.people[0].follows = Some(1);
    }
    let others = scene.people.iter_mut().skip(1 + usize::from(has_leader));
    for other in others {
        if other.follows.is_none() && rarely(g, 4) {
            other.follows = Some(0);
        }
    }
}

pub(super) fn noted(seen: &Seen, before: &[Person], cast: &Cast) -> Vec<&'static str> {
    let mut noted = Vec::new();
    let read = |part: &str| {
        seen.events.iter().any(|event| match event {
            Event::Reads { text, .. } => text.contains(part),
            _ => false,
        })
    };
    for (outcome, part) in [
        ("nothing of that name", "Could not find anything like that"),
        ("nobody of that kind", "technical difficult"),
        (
            "no shape for whoever is not themselves",
            "really want to do that",
        ),
        ("no tree here", "must be in the wilderness"),
    ] {
        if read(part) {
            noted.push(outcome);
        }
    }
    let is_illegal =
        |event: &Event| matches!(event, Event::Logged(text) if text.contains("illegal"));
    if seen.events.iter().any(is_illegal) {
        noted.push("not out of a thing");
    }
    let caster = &before[0];
    let Some(built) = seen.built.first() else {
        let is_a_try = cast.source == working::Source::Spell && caster.body == Body::Player;
        if is_a_try && caster.is_away && seen.events.is_empty() {
            noted.push("nobody there to be in it");
        }
        return noted;
    };
    let shape = &seen.people[before.len()];
    let new = i64::try_from(before.len()).unwrap();
    let named = matches!(&cast.on, Some(On::Words(words)) if !words.is_empty());
    let leaves = |who: &Person| who.follows == Some(0);
    for (outcome, is_so) in [
        ("a tree", cast.spell == Skill::Tree),
        ("what they named", cast.spell != Skill::Tree && named),
        (
            "the best that they can be",
            cast.spell != Skill::Tree && !named,
        ),
        ("they follow no longer", caster.follows.is_some()),
        ("somebody follows them no longer", before.iter().any(leaves)),
        (
            "with their things",
            seen.things.iter().any(|thing| thing.at == [-1, new]),
        ),
        ("still under a spell", !shape.effects.is_empty()),
        (
            "with the hit points of the caster",
            caster.most.hit_points >= 100_000,
        ),
        (
            "as strong as its kind",
            built.most_hit_points > i64::from(caster.most.hit_points) + 100,
        ),
        ("with little mana left", shape.mana == 70),
        ("on foot", caster.rides.is_some()),
    ] {
        if is_so {
            noted.push(outcome);
        }
    }
    noted
}
