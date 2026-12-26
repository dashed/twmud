//! Whom a spell calls: the dead, beings out of a stone or out of armor, and mounts.

use conformance::spells::{At, Away, Dead, Event, Person, Place, Scene, Seen, Thing, Took};
use ephyra::Source;
use game::class::Class;
use game::skills::Skill;
use game::slot::Slot;
use game::world::code::{Code, ItemKind, Sector};
use game::world::flags::RoomFlags;
use game::world::number::{ItemNumber, MonsterNumber};

use super::{number, rarely};
use crate::seldom::Brings;

/// What there is afterwards, and why there is nobody.
pub(super) const LEADS_TO: [Brings; 15] = [
    Brings::These(&[Skill::AnimateDead], &["a zombie"]),
    Brings::These(&[Skill::Possession], &["a possessed one"]),
    Brings::These(
        &[Skill::AnimateDead, Skill::Possession],
        &[
            "with all that was in it",
            "good, and weaker for it",
            "bad, and stronger for it",
            "no corpse",
        ],
    ),
    Brings::These(
        &[Skill::ConjureElemental],
        &[
            "an elemental",
            "with a stone of another kind",
            "without a stone",
        ],
    ),
    Brings::These(
        &[
            Skill::ConjureElemental,
            Skill::MonsterSummoning,
            Skill::AnimalSummoning,
        ],
        &["no such being"],
    ),
    Brings::These(&[Skill::MonsterSummoning], &["too small for it"]),
    Brings::These(&[Skill::MonsterSummoning], &["a monster"]),
    Brings::These(&[Skill::AnimalSummoning], &["an animal", "no animal here"]),
    Brings::These(
        &[Skill::Golem],
        &["a golem", "a golem that has much in it", "not all pieces"],
    ),
    Brings::These(
        &[Skill::AnimalSummoning, Skill::Golem],
        &["not in the wilderness"],
    ),
    Brings::These(
        &[Skill::Mount],
        &[
            "a mount",
            "a mount for somebody good",
            "a mount for somebody evil",
            "a mount for others",
            "it carries the caster",
        ],
    ),
    Brings::These(
        &[
            Skill::AnimateDead,
            Skill::Possession,
            Skill::Golem,
            Skill::Mount,
            Skill::Resurrection,
        ],
        &["nobody of that kind"],
    ),
    Brings::These(
        &[
            Skill::AnimateDead,
            Skill::Possession,
            Skill::ConjureElemental,
            Skill::MonsterSummoning,
            Skill::AnimalSummoning,
            Skill::Golem,
            Skill::Resurrection,
        ],
        &["it follows"],
    ),
    Brings::These(
        &[Skill::Resurrection],
        &["it says thanks", "for gold", "for a god, who pays nothing"],
    ),
    Brings::These(
        &[Skill::Resurrection],
        &[
            "a player who is here",
            "one who writes",
            "one who has lost their link",
            "one who is away",
            "their own body",
            "one who has lost no life",
            "one whom the gods do not give back here",
            "one for whom there is no altar",
            "one who is too weak",
            "a save that stays",
            "nobody knows them",
        ],
    ),
];

/// What the functions of the server say, as it stands there.
pub(super) fn texts(spell: Skill) -> Vec<&'static str> {
    const NO_MONSTER: &str = "This spell is experiencing technical difficulty.\n\r";
    match spell {
        Skill::AnimateDead => vec![
            "That is not a corpse!\n\r",
            NO_MONSTER,
            "With mystic power, $n animates a corpse.",
            "$N slowly rises from the ground.",
        ],
        Skill::Possession => vec![
            "That is not a corpse!\n\r",
            NO_MONSTER,
            "$n summons a spirit from another plane to possess the corpse.",
            "$N rises and lets out a furiously insane shriek.",
        ],
        Skill::Resurrection => vec![
            "That's doesn't appear to be a real pc.\n\r",
            NO_MONSTER,
            "The gods are not happy with your sacrifice.\n\r",
            "The gods like him dead...\n\r",
            "The gods have no pity on this corpse.  Your sacrifice was in vain.\n\r",
            "The gods of this temple are unable to retrieve this bodies soul.\n\r",
            "The body does not have the strength to be recreated.\n\r",
            "The gods cannot give this soul back now.\n\r",
            "A clear bell rings throughout the heavens",
            "A ghostly spirit smiles, and says 'Thank you'",
            "$p dissappears in the blink of an eye.",
            "$n collapses from the effort!",
            "You collapse from the effort\n\r",
            "You feel strangely disembodied as your world spins around you.\n\r",
            "With mystic power, $n resurrects a corpse.",
            "$N slowly rises from the ground.",
        ],
        Skill::ConjureElemental => vec![
            "$n gestures, and $p dissolves into a large cloud of smoke!",
            "You gesture, and $p dissolves into a large cloud of smoke!",
            "The cloud quickly dissipates revealing $n!",
        ],
        Skill::MonsterSummoning => vec![
            "$n waves $s hand, and $N appears!",
            "You wave your hand, and $N appears!",
        ],
        Skill::AnimalSummoning => vec![
            "$n waves $s hand, and summons $N from the wilds!",
            "You summon $N from the wilds!",
        ],
        Skill::Golem => vec![
            "You have to be in the wilderness to use mother nature's creation power!",
            "You don't have all the correct pieces of armor!\n\r",
            NO_MONSTER,
            "$n waves $s hands over a pile of armor on the ground...",
            "You wave your hands over a pile of armor...",
            "The armor flys together to form a humanoid figure!",
            "$N is quickly assembled from the pieces of armor!",
        ],
        Skill::Mount => vec![
            NO_MONSTER,
            "In a flash of light, $n appears.",
            "You hop on your mount's back.\n\r",
        ],
        _ => panic!("{spell:?} calls nobody"),
    }
}

/// Entries of the shipped file: something is a corpse if it is called so and closes for good.
pub(super) const CORPSES: [i32; 4] = [6049, 6824, 21101, 30205];

/// Whose corpse it can be: the monsters and the animals that a spell calls.
const DEAD: [i32; 8] = [300, 302, 304, 306, 29000, 29002, 29004, 29006];

/// The stones of fire, water, earth and air.
pub(super) const STONES: [i32; 4] = [5233, 5230, 5239, 5243];

/// Armor of the shipped file, for the head, the feet, the body, the legs, the arms and the hands. The
/// last five cover more than one of these places.
pub(super) const ARMOR: [i32; 14] = [
    1, 61, 9, 112, 113, 100, 99, 97, 119, 3895, 6724, 10940, 12819, 19,
];

/// What somebody types who calls a being out of a stone, or an animal or a monster.
pub(super) fn words(g: &mut Source, spell: Skill) -> String {
    if spell != Skill::ConjureElemental {
        return match rarely(g, 4) {
            true => "",
            false => *g.pick(&[
                "goblin",
                "orc",
                "kobold",
                "bugbear",
                "griffin",
                "behir",
                "fox",
                "the OWL",
                "stag",
                "cougar",
                "treant",
                "giant",
                "Giant now",
                "gob",
                "zzz",
            ]),
        }
        .to_owned();
    }
    let words = [
        (3, "fire"),
        (3, "water"),
        (3, "earth"),
        (3, "air"),
        (1, "the FIRE"),
        (1, "  Air now"),
        (1, "stone"),
        (1, ""),
    ];
    g.weighted(&words).to_string()
}

/// A corpse with things in it, a stone in the hand, all pieces of armor on the floor, or a caster of
/// any alignment, in the wilderness.
pub(super) fn likely(g: &mut Source, scene: &mut Scene) {
    let caster = &mut scene.people[0];
    caster.alignment = *g.pick(&[-1000, -350, -349, -3, 0, 1, 349, 350, 1000]);
    if !rarely(g, 4) {
        scene.sector = *g.pick(&[Sector::Forest, Sector::Hills, Sector::Mountain]);
        scene.flags = *g.weighted(&[
            (3, RoomFlags::default()),
            (1, RoomFlags::INDOORS),
            (1, RoomFlags::TEMPLE),
        ]);
    }
    if rarely(g, 4) {
        return;
    }
    // What the spell is cast on stays where it is, and is a corpse.
    let first = scene.things.first().map(|thing| thing.at);
    let at = first.unwrap_or(At::OnTheFloor(Place::Here));
    match at {
        At::Worn(..) => {
            let mut stone = Thing::new(at, ItemNumber(*g.pick(&STONES)));
            stone.effects = Default::default();
            scene.things[0] = stone;
        }
        _ if scene.things.is_empty() => scene.things.push(Thing::new(at, a_corpse(g))),
        _ => scene.things[0] = Thing::new(at, a_corpse(g)),
    }
    scene.things[0].died = somebody_dead(g, &mut scene.people);
    // More and less than a thousand for each level, and than for a player.
    let gold = [0, 4_999, 5_000, 14_999, 15_000, 24_999, 25_000, 1_000_000];
    scene.people[0].gold = if g.bool() { 1_000_000 } else { *g.pick(&gold) };
    for thing in scene.things.iter_mut().skip(1) {
        if !matches!(thing.at, At::Worn(..)) && !rarely(g, 3) {
            thing.at = At::Inside(0);
        }
    }
    if matches!(at, At::Worn(_, Slot::Held)) {
        // One of each, and more than one of some.
        let more: Vec<_> = (0..g.int(0..5)).map(|_| *g.pick(&ARMOR)).collect();
        let without = rarely(g, 5).then(|| g.int(0..6));
        let pieces = (ARMOR.iter().copied().take(6).enumerate())
            .filter(|(place, _)| Some(*place) != without)
            .map(|(_, piece)| piece);
        let mut pieces: Vec<_> = pieces.chain(more).collect();
        if rarely(g, 2) {
            pieces.reverse();
        }
        for piece in pieces {
            let mut piece = Thing::new(At::OnTheFloor(Place::Here), ItemNumber(piece));
            piece.values[0] = *g.pick(&[0, 1, 9, 10, 25, 60]);
            if rarely(g, 3) {
                let effect = &mut piece.effects[g.int(0..5)];
                (effect.on, effect.by) =
                    *g.pick(&[(18, 3), (17, -20), (13, 40), (29, 128), (1, 2)]);
            }
            scene.things.push(piece);
        }
    }
}

/// A monster, or a player whose last death can be undone or not. Of those in the game one in four is the
/// caster. Half of the others have lost their link, and most of the rest are writing something.
fn somebody_dead(g: &mut Source, people: &mut [Person]) -> Option<Dead> {
    let of = *g.weighted(&[(1, None), (4, Some(0)), (7, Some(1)), (3, Some(2))]);
    let took = |g: &mut Source| {
        (!rarely(g, 4)).then(|| Took {
            class: *g.pick(&Class::ALL),
            level: *g.pick(&[1, 21, 49, 50, 51, 120]),
            experience: *g.pick(&[0, 2_600, 123_456_789, 2_000_000_000]),
        })
    };
    let level = *g.pick(&[2, 48, 49, 50, 51, 60]);
    match of? {
        0 => Some(Dead::Monster(MonsterNumber(*g.pick(&DEAD)))),
        1 => {
            let who = match people.len() {
                1 => 0,
                _ if rarely(g, 4) => 0,
                all => g.int(1..all),
            };
            if who > 0 {
                (people[who].is_away, people[who].writes) = (g.bool(), !rarely(g, 3));
            }
            people[who].last_death = took(g);
            people[who].is_also(Class::Warrior, level);
            Some(Dead::Player(who))
        }
        _ => Some(Dead::Away((!rarely(g, 5)).then(|| Away {
            level,
            constitution: *g.weighted(&[(1, 3), (2, 4), (2, 18)]),
            experience: *g.pick(&[0, 2_600, 1_000_000_000]),
            last_death: took(g),
            is_refused: rarely(g, 4),
        }))),
    }
}

fn a_corpse(g: &mut Source) -> ItemNumber {
    match rarely(g, 8) {
        true => number(g, ItemKind::ALL),
        false => ItemNumber(*g.pick(&CORPSES)),
    }
}

pub(super) fn noted(seen: &Seen, before: &[Person]) -> Vec<&'static str> {
    let mut noted = Vec::new();
    let read = |part: &str| {
        seen.events.iter().any(|event| match event {
            Event::Reads { text, .. } => text.contains(part),
            _ => false,
        })
    };
    for (outcome, part) in [
        ("no corpse", "That is not a corpse!"),
        ("with a stone of another kind", "You must have the correct"),
        ("without a stone", "You must be holding the correct"),
        ("no such being", "There are no elementals"),
        ("no such being", "Could not find anything like that"),
        ("no animal here", "in the wilderness to summon"),
        ("too small for it", "area is too small for it"),
        ("not all pieces", "all the correct pieces of armor"),
        ("not in the wilderness", "in the wilderness"),
        ("nobody of that kind", "technical difficult"),
    ] {
        if read(part) {
            noted.push(outcome);
        }
    }
    let is_back = read("You collapse from the effort");
    let is_kept = |event: &Event| matches!(event, Event::Kept { .. });
    let is_kept = seen.events.iter().any(is_kept);
    let is_unknown =
        |event: &Event| matches!(event, Event::Logged(text) if text.contains("Ressing"));
    let comes = |event: &Event| match event {
        Event::Reads { who, text } => text.contains("strangely disembodied").then_some(*who),
        _ => None,
    };
    let comes = seen.events.iter().find_map(comes);
    for (outcome, is_so) in [
        ("a player who is here", comes.is_some_and(|who| who > 0)),
        (
            "one who writes",
            comes.is_some_and(|who| before[who as usize].writes),
        ),
        ("their own body", comes == Some(0)),
        (
            "one who has lost their link",
            is_back && !is_kept && comes.is_none(),
        ),
        ("one who is away", is_back && is_kept),
        ("a save that stays", read("cannot give this soul back now")),
        ("one who has lost no life", read("The gods like him dead")),
        (
            "one whom the gods do not give back here",
            read("no pity on this corpse"),
        ),
        ("one for whom there is no altar", read("unable to retrieve")),
        ("one who is too weak", read("does not have the strength")),
        ("nobody knows them", seen.events.iter().any(is_unknown)),
    ] {
        if is_so {
            noted.push(outcome);
        }
    }
    let Some(built) = seen.built.first() else {
        return noted;
    };
    let new = i64::try_from(before.len()).unwrap();
    let is = &seen.people[before.len()];
    let good = before[0].alignment;
    noted.push(match built.kind {
        109 => "a zombie",
        666 => "a possessed one",
        10..=13 => "an elemental",
        300..=306 => "a monster",
        29000..=29006 => "an animal",
        29604 => "a golem",
        29610..=29616 => "a mount",
        other => panic!("nothing calls {other}"),
    });
    let is_dead = matches!(built.kind, 109 | 666);
    let says = |event: &Event| matches!(event, Event::Says(_));
    let lives_again = read("resurrects a corpse");
    for (outcome, is_so) in [
        ("good, and weaker for it", is_dead && good > 3),
        ("bad, and stronger for it", is_dead && good < -3),
        (
            "with all that was in it",
            seen.things.iter().any(|thing| thing.at == [-1, new]),
        ),
        (
            "a golem that has much in it",
            built.kind == 29604 && built.to_damage != built.to_hit,
        ),
        ("a mount for somebody good", built.kind == 29614),
        ("a mount for somebody evil", built.kind == 29615),
        ("a mount for others", built.kind == 29616),
        ("it follows", is.leader == 0),
        ("it carries the caster", seen.people[0].mount == new),
        ("it says thanks", seen.events.iter().any(says)),
        (
            "for gold",
            lives_again && seen.people[0].gold < before[0].gold.into(),
        ),
        (
            "for a god, who pays nothing",
            lives_again && before[0].is_god,
        ),
    ] {
        if is_so {
            noted.push(outcome);
        }
    }
    noted
}
