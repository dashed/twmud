//! What comes of each thing that a monster can choose, with the functions `pre_...` of the server beside
//! `game::monsters::abilities::goes_off`.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use conformance::monsters::abilities::ALL;
use conformance::spells::{At, Body, Event, KINDS, Person, Place, Scene, Seen};
use ephyra::Source;
use game::class::Class;
use game::skills::feats::feat;
use game::skills::{Skill, Targets};
use game::slot::Slot;
use game::spells::working::{Doing, doing};
use game::world::flags::{AffectFlags, MoreAffectFlags};

use crate::spells::{gives_each_flag_once, rarely, rig};
use crate::stories::two_at_once;
use crate::{cover, reaches};

/// A choice in both lists, even for different monsters, is compared just once.
fn choices() -> (Vec<Skill>, Vec<Skill>) {
    let tables = ALL.iter().map(|(_, with)| with);
    let sets = tables.flat_map(|with| with.in_fight.iter().chain(with.in_peace));
    let mut all: Vec<Skill> = sets.flat_map(|set| set.iter().copied()).collect();
    all.sort_by_key(|what| what.number());
    all.dedup();
    let peaceful = ALL.iter().flat_map(|(_, with)| with.in_peace);
    all.into_iter()
        .partition(|what| peaceful.clone().any(|set| set.contains(what)))
}

/// A monster that can do this, whoever else is around, and for whom it is.
fn occasion(g: &mut Source, what: Skill) -> (Scene, usize, u64) {
    let (mut scene, seed) = match feat(what) {
        Some(feat) => {
            let (scene, _, seed) = crate::feats::scene(g, what, feat, "");
            (scene, seed)
        }
        None => {
            let (scene, cast) = crate::spells::scene(g, &[what]);
            (scene, cast.seed)
        }
    };
    let own = scene.people[0].clone();
    let is_of = own.classes.set;
    // A monster of no kind would need the class and the level for a skill.
    let mut own = match what.terms().targets.has(Targets::SKILL) || rarely(g, 3) {
        true => own.of_kind(g.pick(&KINDS).0),
        false => Person {
            is_god: false,
            ..own.into_monster()
        },
    };
    for class in Class::ALL {
        if is_of.has(class) {
            own.takes_up(class);
        }
    }
    if what == Skill::LayHands {
        // The kind gave it a neutral alignment and all its hit points.
        own.alignment = scene.people[0].alignment;
        // An unattended monster names itself. With a god behind it, GET_REAL_NAME
        // supplies the god's name and the lookup fails. Exercise both cases.
        own.is_away = !rarely(g, 4);
        own.hit_points = own.most.hit_points / 2;
    }
    scene.people[0] = own;
    // Its procedure has taught it all that it can choose.
    scene.people[0].knows = vec![(what, *g.weighted(&[(3, 95), (3, 90), (2, 40), (1, 1)]))];
    let others = scene.people.len();
    let whom = match others > 1 && !rarely(g, 6) {
        true => g.int(1..others),
        false => 0,
    };
    // Some players are in a shape.
    let is_a_kind = matches!(scene.people[whom].body, Body::OfKind(_) | Body::ShapeOf(_));
    if whom != 0 && !is_a_kind && g.bool() {
        let kind = g.pick(&KINDS).0;
        scene.people[whom] = scene.people[whom].clone().in_shape_of(kind);
    }
    // Nobody finds a monster by the name of whoever is in it, and hardly ever is somebody.
    if is_blow(what) && whom != 0 && !rarely(g, 5) {
        let other = &mut scene.people[whom];
        other.is_away |= other.is_monster();
    }
    let held = scene.things.iter_mut();
    let mut held = held.filter(|thing| matches!(thing.at, At::Worn(0, Slot::Wielded)));
    // Hardly any weapon stabs.
    if what == Skill::Backstab
        && let Some(weapon) = held.next()
        && g.bool()
    {
        weapon.values[3] = g.int(5..=9);
    }
    gives_each_flag_once(&mut scene.people);
    (scene, whom, seed)
}

#[test]
fn what_a_monster_can_choose_in_peace() {
    let (peaceful, _) = choices();
    compare(
        peaceful,
        &[
            "a shield for good",
            "it vanishes",
            "it does not vanish",
            "a shield against spells",
            "no shield against spells",
            "it learns by healing",
        ],
    );
}

#[test]
fn what_a_monster_chooses_only_in_a_fight() {
    let (_, fighting) = choices();
    compare(
        fighting,
        &[
            "it names whom it attacks",
            "it finds a player in a shape by their name",
            "it goes on with whom it fights",
            "whom it called guards it",
            "nobody obeys it",
            "it dies of it",
            "whom it is for dies",
        ],
    );
}

/// Each thing that a monster can choose does the same to everybody as in the server, and they read the
/// same of it: what it says or shows, what comes of the spell or the skill, what it draws, and what it costs
/// apart from what the engine takes for a spell.
fn compare(here: Vec<Skill>, expected: &[&str]) {
    const CASES: u64 = 300;
    println!("{} choices, {CASES} cases each", here.len());
    let mut outcomes: BTreeMap<&str, u64> = BTreeMap::new();
    let mut differ = Vec::new();
    let compared = two_at_once(&here, |what| {
        let mut outcomes = BTreeMap::new();
        // What is wrong with one does not hide the next one.
        let same = catch_unwind(AssertUnwindSafe(|| {
            both_do_the_same(*what, CASES, &mut outcomes);
        }));
        (outcomes, same.is_ok())
    });
    for (what, (came, is_same)) in here.into_iter().zip(compared) {
        for (outcome, times) in came {
            *outcomes.entry(outcome).or_default() += times;
        }
        if !is_same {
            differ.push(what);
        }
    }
    println!("{outcomes:#?}");
    assert!(differ.is_empty(), "these are not the server's: {differ:?}");
    let common = [
        "somebody sees it do something",
        "nobody sees it do anything",
        "whom it is for is somewhere else",
    ];
    let rare: Vec<_> = common
        .into_iter()
        .chain(expected.iter().copied())
        .filter(|outcome| outcomes.get(outcome).is_none_or(|times| *times < 10))
        .collect();
    assert!(rare.is_empty(), "hardly ever: {rare:?}");
}

fn both_do_the_same(what: Skill, cases: u64, outcomes: &mut BTreeMap<&'static str, u64>) {
    let mut server = rig();
    // Three things that a druid can do say nothing.
    let is_silent = [Skill::Sunray, Skill::CreepingDoom, Skill::Geyser].contains(&what);
    let expected: &[_] = match what {
        // Whatever is read of a stab belongs to the blow.
        Skill::Backstab => &["it names whom it attacks"],
        Skill::LayHands => &[
            "somebody sees it do something",
            "it heals itself",
            "the god behind it is not in the room",
        ],
        // The damage of a cry is what makes it known, unless it also paralyses somebody.
        Skill::WarCry => &["it names whom it attacks"],
        _ if is_silent => &[],
        _ => &["somebody sees it do something"],
    };
    let occasions = move |g: &mut Source| occasion(g, what);
    reaches(expected, cases, occasions, |(scene, whom, seed)| {
        let (theirs, _) = scene.server_goes(&mut server, what, whom, seed);
        for outcome in what_came(&scene, what, whom, &theirs) {
            if expected.contains(&outcome) {
                cover(true, outcome);
            }
            *outcomes.entry(outcome).or_default() += 1;
        }
        assert_eq!(
            scene.ours_goes(what, whom, seed),
            Ok(theirs),
            "{what:?}, {whom}"
        );
    });
}

/// A monster names whom it does this to, if it does not fight yet.
fn is_blow(what: Skill) -> bool {
    matches!(
        what,
        Skill::Backstab
            | Skill::Bash
            | Skill::Blast
            | Skill::Disarm
            | Skill::Kick
            | Skill::Stun
            | Skill::Thrust
            | Skill::Trip
            | Skill::WarCry
    )
}

fn is_healing(what: Skill) -> bool {
    matches!(doing(what), Some(Doing::Heals(_)))
}

fn what_came(scene: &Scene, what: Skill, whom: usize, seen: &Seen) -> Vec<&'static str> {
    let (before, after) = (&scene.people[0], &seen.people[0]);
    let (other, other_after) = (&scene.people[whom], &seen.people[whom]);
    // A bash or a trip begins a fight before anyone reads of it.
    let is_seen =
        { seen.events.iter() }.any(|event| matches!(event, Event::Reads { who, .. } if *who != 0));
    let has_now = |flag: AffectFlags| after.affected.has(flag) && !before.affected.has(flag);
    let has_more = |flag: MoreAffectFlags| after.more.has(flag) && !before.more.has(flag);
    let of = i64::from(what.number());
    let is_under = |effects: &[[i64; 11]]| effects.iter().any(|effect| effect[0] == of);
    let was_under = before.under.iter().any(|(under, ..)| *under == what);
    let shields = [
        MoreAffectFlags::ACIDSHIELD,
        MoreAffectFlags::COLDSHIELD,
        MoreAffectFlags::ELECSHIELD,
        MoreAffectFlags::ENERGYSHIELD,
        MoreAffectFlags::MANASHIELD,
        MoreAffectFlags::MOVESHIELD,
        MoreAffectFlags::POISONSHIELD,
        MoreAffectFlags::VAMPSHIELD,
    ];
    let is_shielded = shields.into_iter().any(has_more)
        || has_now(AffectFlags::FIRESHIELD)
        || has_now(AffectFlags::SANCTUARY);
    let strikes_whom = |who: usize| {
        (seen.events.iter()).any(|event| match event {
            Event::Hurt {
                by: 0, who: hurt, ..
            }
            | Event::Struck {
                by: 0, who: hurt, ..
            } => usize::try_from(*hurt) == Ok(who),
            _ => false,
        })
    };
    let reads = |what| {
        let mut all = seen.events.iter();
        all.any(|event| matches!(event, Event::Reads { text, .. } if text.contains(what)))
    };
    let calls = matches!(what, Skill::AnimalSummoning | Skill::PhantasmalKiller);
    let is_blow = is_blow(what);
    let begins = is_blow && before.fights.is_none() && strikes_whom(whom) && whom != 0;
    let can_vanish = what == Skill::Vanish && !before.affected.has(AffectFlags::INVISIBLE);
    let is_gone = |who: usize| scene.people[who].hit_points > 0 && seen.people[who].room.is_none();
    [
        ("somebody sees it do something", is_seen),
        ("nobody sees it do anything", !is_seen),
        (
            "a shield for good",
            is_shielded && !is_under(&after.effects),
        ),
        ("it vanishes", can_vanish && has_now(AffectFlags::INVISIBLE)),
        (
            "it does not vanish",
            can_vanish && !has_now(AffectFlags::INVISIBLE),
        ),
        (
            "a shield against spells",
            what == Skill::SpellShield && !was_under && is_under(&after.effects),
        ),
        (
            "no shield against spells",
            what == Skill::SpellShield && !was_under && !is_under(&after.effects),
        ),
        ("it names whom it attacks", begins),
        (
            "it heals itself",
            what == Skill::LayHands
                && before.is_away
                && after.hit_points > before.hit_points.into(),
        ),
        (
            "the god behind it is not in the room",
            what == Skill::LayHands && !before.is_away && reads("Nobody here by that name."),
        ),
        (
            "it finds a player in a shape by their name",
            begins && other.is_shape(),
        ),
        (
            "it goes on with whom it fights",
            is_blow && (before.fights).is_some_and(|fights| fights != whom && strikes_whom(fights)),
        ),
        (
            "it learns by healing",
            is_healing(what) && after.experience > before.experience,
        ),
        (
            "whom it called guards it",
            calls && !seen.built.is_empty() && reads("alertly watches"),
        ),
        ("nobody obeys it", calls && seen.built.is_empty()),
        ("it dies of it", is_gone(0)),
        ("whom it is for dies", whom != 0 && is_gone(whom)),
        (
            "whom it is for is somewhere else",
            other.place != Place::Here && other_after.room.is_some(),
        ),
    ]
    .into_iter()
    .filter_map(|(outcome, is_so)| is_so.then_some(outcome))
    .collect()
}
