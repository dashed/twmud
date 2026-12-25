//! All spells in one comparison: any that there is, by anybody, on anybody or anything, as a spell or
//! out of a thing, and with what is around them. On both sides the same is read, drawn, given and hurt,
//! and in the same order.
//!
//! A new spell needs no test of its own: it is in one of the families as soon as `game` does something
//! for it. A line here is for one that needs something rare to show all that it does.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;

use conformance::spells::{At, Body, Cast, KINDS, Person, Scene, UNDEAD, against_poison};
use ephyra::Source;
use game::class::{Class, Classes, Levels};
use game::effects::change::Change;
use game::skills::Skill;
use game::slot::Slot;
use game::spells::working::{self, Doing};
use game::world::flags::{AffectFlags, Immunities, MoreAffectFlags, RoomFlags};
use game::world::number::ItemNumber;
use game::world::template::Immunity;
use rules::experience::for_next;

use super::{all_that_is_read, change, first_hurt, noted, rarely, rig, scene, sings, takes_things};
use crate::reaches;

/// Spells whose scenes have in them what it takes to see all that they do. One spell can be in
/// several.
struct Family {
    has: fn(Skill, Doing) -> bool,
    /// What is different in most of their scenes.
    likely: fn(&mut Source, &mut Scene),
    /// What has to come up, besides each text of each spell.
    leads_to: &'static [&'static str],
}

/// Each is a test of its own, so that they run side by side.
static FAMILIES: [(&str, Family); 9] = [
    (
        "harm",
        Family {
            has: |_, doing| matches!(doing, Doing::Harms(_)),
            likely: |_, _| (),
            leads_to: &["dies", "lies dying", "hurt"],
        },
    ),
    (
        "gifts",
        Family {
            has: |_, doing| {
                matches!(
                    doing,
                    Doing::Gives(_) | Doing::Wards(_) | Doing::ForTheGroup(_)
                )
            },
            likely: |_, _| (),
            leads_to: &["given", "a fight", "nothing read"],
        },
    ),
    (
        "storms",
        Family {
            has: |spell, _| matches!(spell, Skill::IceStorm | Skill::WindStorm | Skill::PoisonGas),
            likely: |g, scene| {
                for person in &mut scene.people {
                    if rarely(g, 2) {
                        person.saving_throws = [20; 5];
                        person.immunity = against_poison(0);
                        person.constitution = 3;
                    }
                }
            },
            leads_to: &[
                "cold",
                "thrown down",
                "thrown down, dying",
                "poisoned",
                "stiff",
            ],
        },
    ),
    (
        "things",
        Family {
            has: |spell, _| takes_things(spell),
            likely: |g, scene| {
                if rarely(g, 2) {
                    scene.people[0].alignment = *g.pick(&[-1000, -350, -349, 349, 350, 1000]);
                }
            },
            leads_to: &[
                "is cursed",
                "is not cursed",
                "glows blue",
                "turns invisible",
                "is poisoned",
                "cannot be poisoned",
                "steams",
                "poison is found",
                "none is found",
                "shines",
                "goes black",
                "takes no spell",
                "enchanted by somebody good",
                "enchanted by somebody evil",
                "enchanted",
                "no weapon",
                "enchanted before",
                "does too much",
                "hardened",
                "hard before",
                "nothing to harden",
                "informed",
            ],
        },
    ),
    (
        "makes",
        Family {
            has: |_, doing| matches!(doing, Doing::Makes(_) | Doing::Creates | Doing::Locates),
            likely: |g, scene| {
                if rarely(g, 2) {
                    sings(&mut scene.people[0]);
                }
            },
            leads_to: &[
                "appears",
                "appears by a song",
                "a berry",
                "no berry",
                "a lantern",
                "indoors",
                "by day",
                "beyond their powers",
                "no such kind",
                "no instrument",
                "not an instrument",
                "carried",
                "worn",
                "inside",
                "on a floor",
                "confused",
                "no such object",
            ],
        },
    ),
    (
        "songs",
        Family {
            has: |spell, _| {
                use Skill::*;
                const SUNG: [Skill; 11] = [
                    Fly, Blur, Silence, Unweave, Paralyze, Sleep, Lullabye, Inspire, Slow, Haste,
                    Despair,
                ];
                SUNG.contains(&spell)
            },
            likely: a_song,
            leads_to: &[
                "no instrument",
                "not an instrument",
                "paralysed",
                "asleep",
                "inspired",
                "given",
                "a fight",
                "strikes back",
                "hates",
                "peace",
                "not now",
                "in vain",
                "under it",
            ],
        },
    ),
    (
        "undead_and_wind",
        Family {
            has: |spell, _| matches!(spell, Skill::Turn | Skill::Gust),
            likely: |g, scene| {
                for person in &mut scene.people {
                    person.race = if rarely(g, 3) { 0 } else { UNDEAD };
                }
            },
            leads_to: &[
                "a bolt",
                "not turned",
                "hurt",
                "a fight",
                "waits",
                "thrown down",
                "wind nearby",
                "a god",
                "dies",
                "lies dying",
            ],
        },
    ),
    (
        "healing",
        Family {
            has: |_, doing| {
                matches!(
                    doing,
                    Doing::Heals(_)
                        | Doing::ForTheGroup(Skill::Heal | Skill::CureLight)
                        | Doing::Refreshes
                        | Doing::GivesMana
                        | Doing::TakesWounds
                        | Doing::Drains
                        | Doing::Feasts
                        | Doing::Webs
                        | Doing::Blesses
                )
            },
            likely: who_heals,
            leads_to: &[
                "healed",
                "pain",
                "no pain in peace",
                "refreshed",
                "mana",
                "too weak to help",
                "collapsed",
                "a feast",
                "healed behind one who left",
                "webbed",
                "not webbed",
                "learns",
                "wasted",
                "full",
                "a level",
                "or another",
                "saved",
                "hurt",
                "dies",
                "a fight",
                "waits",
                "blessed",
                "holy power",
                "logged",
            ],
        },
    ),
    (
        "endings",
        Family {
            has: |_, doing| matches!(doing, Doing::Dispels | Doing::Unweaves | Doing::Reveals),
            likely: under_much,
            leads_to: &[
                "a spell ends",
                "a shield ends",
                "revealed",
                "a fight",
                "far away",
                "waits",
            ],
        },
    ),
];

impl Family {
    fn has(&self, spell: Skill) -> bool {
        working::doing(spell).is_some_and(|doing| (self.has)(spell, doing))
    }
}

/// Where somebody has to read each text of a spell: in the last family that has it, where most is done
/// to see all of it.
fn own_family(spell: Skill) -> Option<&'static str> {
    let all = FAMILIES.iter().rev();
    let mut own = all.filter(|(_, family)| family.has(spell));
    own.next().map(|(name, _)| *name)
}

/// As soon as `game` does something for a spell, it is compared, and no family is without its test.
#[test]
fn no_spell_is_left_out() {
    let done = Skill::ALL.iter().copied();
    let left_out: Vec<_> = { done }
        .filter(|spell| working::doing(*spell).is_some() && own_family(*spell).is_none())
        .collect();
    assert_eq!(left_out, []);
    let tests = include_str!("families.rs");
    let is_run = |name: &str| {
        tests.contains(&format!(
            "\n#[test]\nfn {name}() {{\n    compare(\"{name}\");\n"
        ))
    };
    let idle = { FAMILIES.iter() }.find(|(name, _)| !is_run(name));
    assert_eq!(idle.map(|(name, _)| *name), None);
}

/// What somebody casts, and by how much the first blow takes whom it hits below nothing, if at all.
type Case = (Scene, Cast, Option<i32>);

fn cases(family: &'static Family, of: Vec<Skill>) -> impl Fn(&mut Source) -> Case {
    move |g| {
        let (mut scene, cast) = scene(g, &of);
        if !rarely(g, 6) {
            (family.likely)(g, &mut scene);
        }
        for person in &mut scene.people {
            // The server forgets that a skill gave somebody a flag when an effect ends that gave it
            // as well. `game` does not (compat/README.md).
            for (_, _, Change { on, flags, .. }) in &person.under {
                let flags = flags.cast_unsigned();
                match on {
                    49 => person.more = person.more.without(MoreAffectFlags(flags)),
                    _ => person.affected = person.affected.without(AffectFlags(flags)),
                }
            }
        }
        (scene, cast, rarely(g, 4).then(|| g.int(0..11)))
    }
}

/// How often each text of each spell was read, and each outcome of the family came up.
struct Seldom {
    texts: BTreeMap<(Skill, &'static str), u32>,
    outcomes: BTreeMap<&'static str, u32>,
}

impl Seldom {
    fn of(name: &str, family: &Family, spells: &[Skill]) -> Seldom {
        let own = spells.iter().copied();
        let own = own.filter(|spell| own_family(*spell) == Some(name));
        let texts = |spell| {
            let texts = all_that_is_read(spell).into_iter();
            texts.map(move |text| ((spell, text), 0))
        };
        Seldom {
            texts: own.flat_map(texts).collect(),
            outcomes: family
                .leads_to
                .iter()
                .map(|outcome| (*outcome, 0))
                .collect(),
        }
    }

    /// Whether this spell still has something to show.
    fn is_wanted(&self, spell: Skill) -> bool {
        let mut texts = self.texts.iter();
        self.outcomes.values().any(|times| *times == 0)
            || texts.any(|((of, _), times)| *of == spell && *times == 0)
    }

    fn never(&self) -> Vec<String> {
        let texts = self.texts.iter().filter(|(_, times)| **times == 0);
        let texts = texts.map(|((spell, text), _)| format!("{spell:?}: {text}"));
        let outcomes = self.outcomes.iter().filter(|(_, times)| **times == 0);
        let outcomes = outcomes.map(|(outcome, _)| (*outcome).to_owned());
        texts.chain(outcomes).collect()
    }
}

impl fmt::Display for Seldom {
    /// How often each came up, the rarest first.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let texts = { self.texts.iter() }
            .map(|((spell, text), times)| (times, format!("{spell:?}: {text}")));
        let outcomes =
            { self.outcomes.iter() }.map(|(outcome, times)| (times, (*outcome).to_owned()));
        let mut all: Vec<_> = texts.chain(outcomes).collect();
        all.sort();
        all.iter()
            .try_for_each(|(times, what)| writeln!(f, "{times} times: {}", what.trim_end()))
    }
}

/// Every spell of a family does the same on both sides, and in the end all that the family leads to
/// has been seen, and somebody has read each text of each spell. Among many spells some of that comes
/// up seldom, so those that have something left are cast again.
fn compare(name: &str) {
    const OF_EACH: u64 = 100;
    const LEAST: u64 = 1_500;
    const MORE: u64 = 300;
    let (_, family) = { FAMILIES.iter() }
        .find(|(other, _)| *other == name)
        .unwrap();
    let all: Vec<Skill> = { Skill::ALL.iter().copied() }
        .filter(|spell| family.has(*spell))
        .collect();
    let mut server = rig();
    let mut seldom = Seldom::of(name, family, &all);
    let done = Cell::new(0);
    let mut compare = |seldom: &mut Seldom, (mut scene, cast, wound): Case| {
        let (mut theirs, mut said) = scene.server(&mut server, &cast);
        if let Some(wound) = wound
            && let Some((who, points)) = first_hurt(&theirs)
            && scene.people.iter().all(|other| other.rides != Some(who))
        {
            // The same once more, and now the first blow leaves them dying: what comes after it has
            // to do with somebody who is down.
            scene.people[who].hit_points = points - wound;
            (theirs, said) = scene.server(&mut server, &cast);
        }
        for outcome in noted(&theirs, &said, &cast, &mut seldom.texts) {
            if let Some(times) = seldom.outcomes.get_mut(outcome) {
                *times += 1;
            }
        }
        done.set(done.get() + 1);
        scene.enter(&mut server);
        assert_eq!(scene.ours(&cast), theirs);
    };
    let each = u64::try_from(all.len()).unwrap() * OF_EACH;
    let least = each.max(LEAST);
    // All of them, and then those that have something left to show.
    let mut next = (least, all.clone());
    for _ in 0..=20 {
        let (cases_now, of) = next;
        reaches(&[], cases_now, cases(family, of), |case| {
            compare(&mut seldom, case);
        });
        let again = all.iter().copied();
        let again: Vec<_> = again.filter(|spell| seldom.is_wanted(*spell)).collect();
        // Whoever asked for fewer cases, or for one again, gets no others.
        if again.is_empty() || done.get() < least {
            break;
        }
        next = (MORE, again);
    }
    // For who measures it, with `--nocapture`.
    eprintln!("{name}: {} cases\n{seldom}", done.get());
    let never = seldom.never();
    assert!(done.get() < least || never.is_empty(), "never: {never:#?}");
}

/// Bolts, touches and storms.
#[test]
fn harm() {
    compare("harm");
}

/// What stays on somebody for a while, on one or on a group.
#[test]
fn gifts() {
    compare("gifts");
}

/// Whom a storm hits gets cold, is thrown down or poisoned, and the poison may paralyse them.
#[test]
fn storms() {
    compare("storms");
}

/// What a thing is like then, also if it has a spell already, or no place left for one.
#[test]
fn things() {
    compare("things");
}

/// What there is then and whose it is, also where the game does not know the kind.
#[test]
fn makes() {
    compare("makes");
}

/// Songs, and those after which somebody can do nothing: how well the caster has to do it, who
/// begins a fight for it or stops fighting, and how long it lasts.
#[test]
fn songs() {
    compare("songs");
}

/// What the gods do to the undead for a caster, and how a gust of wind goes round.
#[test]
fn undead_and_wind() {
    compare("undead_and_wind");
}

/// Healing, for one and for a group, and what hurts the undead by it. What a cleric learns, with
/// the words for it and the next levels, and that their file is written.
#[test]
fn healing() {
    compare("healing");
}

/// What they take away, from players and from monsters, and which of these begin to fight.
#[test]
fn endings() {
    compare("endings");
}

/// With something that they can play, most of the time, and some whom no song charms.
fn a_song(g: &mut Source, scene: &mut Scene) {
    let (singer, others) = scene.people.split_first_mut().unwrap();
    if rarely(g, 2) {
        sings(singer);
    }
    for thing in &mut scene.things {
        if thing.at == At::Worn(0, Slot::Held) && !rarely(g, 4) {
            thing.number = ItemNumber(32312);
        }
    }
    for other in others {
        if rarely(g, 2) {
            let mut some = || Immunities(g.int(0..2) * Immunities::BARD.0);
            other.immunity = Immunity {
                immune: some(),
                resistant: some(),
                susceptible: some(),
            };
        }
    }
}

/// A caster who may be a cleric, for whom healing is worth something, and people who miss much or
/// little, or have more than they can have.
fn who_heals(g: &mut Source, scene: &mut Scene) {
    let caster = &mut scene.people[0];
    if !rarely(g, 3) {
        let level = *g.pick(&[1, 4, 5, 13, 14, 23, 50, 124]);
        caster.is_also(Class::Cleric, level);
        if rarely(g, 2) {
            // A little more, and they can be something better, or two things at once.
            caster.classes = Classes::default();
            for class in [Class::Cleric, Class::Mage] {
                caster.is_also(class, level);
            }
            caster.experience = for_next(level) - g.int(1..40);
        }
    }
    let has_company = scene
        .people
        .iter()
        .any(|other| [other.follows, other.rides].contains(&Some(0)));
    let caster = &mut scene.people[0];
    if rarely(g, 2) && !has_company {
        // Healing somebody else can be too much for them.
        caster.is_god = false;
        caster.hit_points = *g.pick(&[5, 10, 11, 150, 250]);
    }
    caster.alignment = *g.weighted(&[(3, 1000), (1, 990), (2, 500), (1, 350), (1, 0), (1, -1000)]);
    let hurts = rarely(g, 3);
    if hurts {
        // Whom healing hurts.
        for person in scene.people.iter_mut().skip(1) {
            person.body = Body::Monster;
            person.is_away = !rarely(g, 3);
            person.race = UNDEAD;
            person.classes = Classes {
                levels: Levels::one(Class::Warrior, person.level()),
                ..Classes::default()
            };
        }
    }
    let has_friend = rarely(g, 4) && scene.people.len() > 1;
    if has_friend {
        let friend = g.int(1..scene.people.len());
        a_friend_leaves(g, &mut scene.people, friend);
    }
    let of_no_kind = |person: &&mut Person| matches!(person.body, Body::Player | Body::Monster);
    for person in scene.people.iter_mut().filter(of_no_kind) {
        let missing = *g.weighted(&[(1, 0), (2, 7), (3, 60), (3, 5_000), (1, -40)]);
        person.most.hit_points = person.hit_points.max(1) + missing;
        if rarely(g, 8) {
            // More than they can have, as after taking off something that gives some.
            (person.mana, person.moves) = (900, 900);
        }
    }
    if rarely(g, if hurts { 2 } else { 3 }) && !has_friend {
        scene.flags = scene.flags.with(RoomFlags::PEACEFUL);
    }
}

/// Healing hurts one of the group of the caster, who runs from it or dies of it.
fn a_friend_leaves(g: &mut Source, people: &mut [Person], friend: usize) {
    for person in &mut *people {
        // Nobody follows them, rides them or is ridden by them.
        person.follows = person.follows.filter(|leader| *leader != friend);
        person.rides = person.rides.filter(|mount| *mount != friend);
    }
    let caster = &mut people[0];
    (caster.follows, caster.hit_points) = (None, 100_000);
    caster.affected = caster.affected.with(AffectFlags::GROUP);
    let place = caster.place;
    let one = &mut people[friend];
    *one = Person {
        body: Body::Monster,
        place,
        // Healing hurts nobody in whom a god is.
        is_away: true,
        race: UNDEAD,
        classes: Classes {
            levels: Levels::one(Class::Warrior, one.level()),
            ..Classes::default()
        },
        follows: Some(0),
        rides: None,
        affected: one.affected.with(AffectFlags::GROUP),
        flees: g.bool(),
        ..one.clone()
    };
    one.hit_points = if one.flees { 100_000 } else { 5 };
}

/// Under spells of others, of which no dispel ends some, or with a shield of their own kind.
fn under_much(g: &mut Source, scene: &mut Scene) {
    for person in &mut scene.people {
        person.body = Body::Player;
        if rarely(g, 2) {
            let (kind, ..) = *g.pick(&KINDS);
            *person = person.clone().of_kind(kind);
        }
        for _ in 0..g.int(0..6) {
            // Some of these no dispel ends.
            let spell = *g.pick(&[
                Skill::Armor,
                Skill::Bless,
                Skill::Blindness,
                Skill::Invisibility,
                Skill::Poison,
                Skill::Sanctuary,
                Skill::FireShield,
                Skill::Sleep,
                Skill::Haste,
                Skill::Paralyze,
                Skill::ChameleonSkin,
                Skill::Sneak,
                Skill::MinorTrack,
            ]);
            let what = *g.pick(&[
                change(0, 0, 0),
                change(0, 0, AffectFlags::INVISIBLE.0),
                change(0, 0, AffectFlags::SANCTUARY.0),
                change(0, 0, AffectFlags::SNEAK.0),
                // Without it they save themselves less often, or more.
                change(24, -5, 0),
                change(24, 5, 0),
                change(49, 0, MoreAffectFlags::HASTE.0),
            ]);
            person.under.push((spell, g.int(0..9), what));
        }
        for flag in [
            AffectFlags::SANCTUARY,
            AffectFlags::FIRESHIELD,
            AffectFlags::HIDE,
            AffectFlags::SNEAK,
        ] {
            if rarely(g, 5) {
                person.affected = person.affected.with(flag);
            }
        }
        for flag in [
            MoreAffectFlags::HASTE,
            MoreAffectFlags::ELECSHIELD,
            MoreAffectFlags::POISONSHIELD,
            MoreAffectFlags::ENERGYSHIELD,
            MoreAffectFlags::COLDSHIELD,
            MoreAffectFlags::ACIDSHIELD,
        ] {
            if rarely(g, 5) {
                person.more = person.more.with(flag);
            }
        }
    }
}
