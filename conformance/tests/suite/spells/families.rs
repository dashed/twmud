//! All spells in one comparison: any that there is, by anybody, on anybody or anything, as a spell or
//! out of a thing, and with what is around them. On both sides the same is read, drawn, given and hurt,
//! and in the same order.
//!
//! A new spell needs no test of its own: it is in one of the families as soon as `game` does something
//! for it. A line here is for one that needs something rare to show all that it does.

use std::collections::BTreeMap;

use conformance::spells::{At, Body, Cast, KINDS, Person, Scene, Shield, UNDEAD, against};
use ephyra::Source;
use game::class::{Class, Classes, Levels};
use game::skills::{Skill, Targets};
use game::slot::Slot;
use game::spells::working::{self, Doing};
use game::world::flags::{AffectFlags, Immunities, MonsterFlags, MoreAffectFlags, RoomFlags};
use game::world::number::ItemNumber;
use game::world::template::Immunity;
use rules::experience::for_next;

use super::{
    CHARMED, all_that_is_read, around, change, company, copies, first_hurt, forms,
    gives_each_flag_once, moves, noted, rarely, rig, scene, sings, takes_things,
};
use crate::seldom::{Brings, Seldom};

/// Spells whose scenes have in them what it takes to see all that they do. One spell can be in
/// several.
struct Family {
    has: fn(Skill, Doing) -> bool,
    /// What is different in most of their scenes.
    likely: fn(&mut Source, &mut Scene),
    /// What has to come up, besides each text of each spell.
    leads_to: &'static [Brings],
}

/// It leaves an effect on somebody.
fn gives_somebody(doing: Doing) -> bool {
    matches!(
        doing,
        Doing::Gives(_) | Doing::Wards(_) | Doing::ForTheGroup(_)
    )
}

fn is_for_a_group(doing: Doing) -> bool {
    matches!(doing, Doing::ForTheGroup(_))
}

fn is_violent(spell: Skill) -> bool {
    spell.terms().targets.has(Targets::VIOLENT)
}

/// Each is a test of its own, so that they run side by side.
static FAMILIES: [(&str, Family); 17] = [
    (
        "harm",
        Family {
            has: |_, doing| matches!(doing, Doing::Harms(_)),
            likely: |_, _| (),
            leads_to: &[Brings::Each(&["dies", "lies dying", "hurt"])],
        },
    ),
    (
        "gifts",
        Family {
            has: |spell, doing| {
                gives_somebody(doing) && !is_for_a_group(doing) && !is_violent(spell)
            },
            likely: some_songs,
            leads_to: &[Brings::Each(&["given", "nothing read"])],
        },
    ),
    (
        "gifts_to_a_group",
        Family {
            has: |spell, doing| is_for_a_group(doing) && !is_violent(spell),
            likely: some_songs,
            leads_to: &[Brings::Each(&["given", "nothing read"])],
        },
    ),
    (
        "curses",
        Family {
            has: |spell, doing| gives_somebody(doing) && is_violent(spell),
            likely: |_, _| (),
            leads_to: &[
                Brings::Each(&["given", "nothing read"]),
                Brings::These(
                    &[
                        Skill::Blindness,
                        Skill::Curse,
                        Skill::FaerieFire,
                        Skill::Weakness,
                        Skill::Poison,
                        Skill::Sunray,
                        Skill::Paralyze,
                        Skill::Sleep,
                        Skill::Fear,
                        Skill::Terror,
                    ],
                    &["a fight"],
                ),
            ],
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
                        person.immunity = against(Immunities::POISON, 0);
                        person.constitution = 3;
                    }
                }
                // The first blow ends the caster, and what they are still counts.
                if rarely(g, 4) {
                    let (caster, others) = scene.people.split_first_mut().unwrap();
                    caster.classes = Classes::default();
                    caster.is_also(Class::Cleric, *g.pick(&[20, 60, 124]));
                    for other in others {
                        other.shield = Shield::Kills;
                    }
                }
            },
            leads_to: &[
                Brings::These(&[Skill::IceStorm], &["cold"]),
                Brings::These(&[Skill::WindStorm], &["thrown down", "thrown down, dying"]),
                Brings::These(&[Skill::PoisonGas], &["poisoned", "stiff"]),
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
                Brings::These(&[Skill::Curse], &["is cursed"]),
                Brings::These(&[Skill::RemoveCurse], &["is not cursed", "glows blue"]),
                Brings::These(&[Skill::Invisibility], &["turns invisible"]),
                Brings::These(&[Skill::Poison], &["is poisoned", "cannot be poisoned"]),
                Brings::These(&[Skill::RemovePoison], &["steams"]),
                Brings::These(
                    &[Skill::DetectPoison],
                    &["poison is found", "none is found"],
                ),
                Brings::These(&[Skill::ContinualLight], &["shines"]),
                Brings::These(&[Skill::ContinualDark], &["goes black"]),
                Brings::These(
                    &[Skill::ContinualLight, Skill::ContinualDark],
                    &["takes no spell"],
                ),
                Brings::These(
                    &[Skill::EnchantWeapon],
                    &[
                        "enchanted by somebody good",
                        "enchanted by somebody evil",
                        "enchanted",
                        "no weapon",
                        "enchanted before",
                        "does too much",
                    ],
                ),
                Brings::These(
                    &[Skill::HardenWeapon],
                    &["hardened", "hard before", "nothing to harden"],
                ),
                Brings::These(&[Skill::Identify], &["informed"]),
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
                Brings::These(
                    &[
                        Skill::CreateLight,
                        Skill::CreateFood,
                        Skill::CreateWater,
                        Skill::Succor,
                        Skill::Knowledge,
                        Skill::MinorCreation,
                    ],
                    &["appears"],
                ),
                Brings::These(
                    &[Skill::CreateLight],
                    &["appears by a song", "no instrument", "not an instrument"],
                ),
                Brings::These(&[Skill::Goodberry], &["a berry", "no berry"]),
                Brings::These(&[Skill::Moonbeam], &["a lantern", "indoors", "by day"]),
                Brings::These(&[Skill::MinorCreation], &["beyond their powers"]),
                Brings::These(
                    &[
                        Skill::CreateLight,
                        Skill::CreateFood,
                        Skill::CreateWater,
                        Skill::Succor,
                        Skill::Knowledge,
                        Skill::MinorCreation,
                        Skill::Goodberry,
                        Skill::Moonbeam,
                    ],
                    &["no such kind"],
                ),
                Brings::These(
                    &[Skill::LocateObject],
                    &[
                        "carried",
                        "worn",
                        "inside",
                        "on a floor",
                        "confused",
                        "no such object",
                    ],
                ),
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
                Brings::These(
                    &[
                        Skill::Fly,
                        Skill::Blur,
                        Skill::Silence,
                        Skill::Unweave,
                        Skill::Lullabye,
                        Skill::Inspire,
                        Skill::Slow,
                        Skill::Haste,
                        Skill::Despair,
                    ],
                    &["no instrument", "not an instrument"],
                ),
                Brings::These(&[Skill::Paralyze], &["paralysed"]),
                Brings::These(&[Skill::Sleep, Skill::Lullabye], &["asleep"]),
                Brings::These(&[Skill::Inspire], &["inspired"]),
                Brings::These(
                    &[
                        Skill::Fly,
                        Skill::Blur,
                        Skill::Silence,
                        Skill::Paralyze,
                        Skill::Sleep,
                        Skill::Lullabye,
                        Skill::Inspire,
                        Skill::Slow,
                        Skill::Haste,
                        Skill::Despair,
                    ],
                    &["given"],
                ),
                Brings::These(&[Skill::Paralyze, Skill::Sleep], &["a fight"]),
                Brings::These(&[Skill::Sleep], &["peace"]),
                Brings::These(&[Skill::Lullabye], &["strikes back", "hates"]),
                Brings::These(
                    &[Skill::Lullabye, Skill::Slow, Skill::Haste, Skill::Despair],
                    &["not now"],
                ),
                Brings::These(
                    &[
                        Skill::Lullabye,
                        Skill::Inspire,
                        Skill::Slow,
                        Skill::Haste,
                        Skill::Despair,
                    ],
                    &["in vain"],
                ),
                Brings::These(
                    &[Skill::Silence, Skill::Slow, Skill::Haste, Skill::Despair],
                    &["under it"],
                ),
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
                Brings::These(
                    &[Skill::Turn],
                    &["a bolt", "not turned", "a fight", "waits"],
                ),
                Brings::These(&[Skill::Gust], &["thrown down", "wind nearby", "a god"]),
                Brings::Each(&["hurt", "dies", "lies dying"]),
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
                Brings::These(
                    &[
                        Skill::CureLight,
                        Skill::CureSerious,
                        Skill::CureCritic,
                        Skill::Heal,
                        Skill::GroupHeal,
                        Skill::GroupCureLight,
                    ],
                    &[
                        "pain",
                        "no pain in peace",
                        "learns",
                        "wasted",
                        "full",
                        "a level",
                        "or another",
                        "saved",
                    ],
                ),
                Brings::These(&[Skill::Heal, Skill::GroupHeal], &["healed"]),
                Brings::These(
                    &[Skill::GroupHeal, Skill::GroupCureLight],
                    &["healed behind one who left"],
                ),
                Brings::These(
                    &[
                        Skill::CureLight,
                        Skill::CureSerious,
                        Skill::CureCritic,
                        Skill::Heal,
                        Skill::GroupHeal,
                        Skill::GroupCureLight,
                        Skill::VampyricTouch,
                    ],
                    &["hurt", "dies"],
                ),
                Brings::These(&[Skill::Refresh], &["refreshed"]),
                Brings::These(&[Skill::Mana], &["mana"]),
                Brings::These(&[Skill::EmpathicHeal], &["too weak to help", "collapsed"]),
                Brings::These(&[Skill::EmpathicHeal, Skill::Blessing], &["waits"]),
                Brings::These(&[Skill::HeroesFeast], &["a feast"]),
                Brings::These(&[Skill::Web], &["webbed", "not webbed"]),
                Brings::These(&[Skill::Web, Skill::VampyricTouch], &["a fight"]),
                Brings::These(&[Skill::Blessing], &["blessed", "holy power", "logged"]),
            ],
        },
    ),
    (
        "endings",
        Family {
            has: |_, doing| matches!(doing, Doing::Dispels | Doing::Unweaves | Doing::Reveals),
            likely: under_much,
            leads_to: &[
                Brings::These(
                    &[Skill::DispelMagic],
                    &["a spell ends", "a shield ends", "a fight"],
                ),
                Brings::These(&[Skill::FaerieFog], &["revealed"]),
                Brings::These(&[Skill::Unweave], &["far away", "waits"]),
            ],
        },
    ),
    (
        "moves",
        Family {
            has: |_, doing| matches!(doing, Doing::Moves(_)),
            likely: moves::on_the_way,
            leads_to: &[
                Brings::Each(&["looks around", "the mount stays"]),
                Brings::These(
                    &[Skill::GroupRecall, Skill::GroupAstral],
                    &["several go", "the mount comes along"],
                ),
                Brings::These(&[Skill::Teleport], &["in a deadly room", "a fight"]),
                Brings::These(&[Skill::AstralWalk, Skill::GroupAstral], &["no gate"]),
                Brings::These(&[Skill::NatureWalk], &["no target"]),
                Brings::These(
                    &[Skill::Summon],
                    &[
                        "not to be called",
                        "aggressive",
                        "hates",
                        "struck",
                        "struck, and away",
                        "waits",
                    ],
                ),
            ],
        },
    ),
    (
        "moods",
        Family {
            has: |spell, _| {
                use Skill::*;
                matches!(spell, Fear | Terror | Calm | Friends | Charm)
            },
            likely: of_any_mood,
            leads_to: &[
                Brings::These(&[Skill::Fear, Skill::Terror], &["flees"]),
                Brings::These(&[Skill::Fear, Skill::Terror, Skill::Calm], &["a fight"]),
                Brings::These(&[Skill::Calm], &["peace of mind"]),
                Brings::These(&[Skill::Friends], &["hates", "strikes back", "charmed"]),
                Brings::These(&[Skill::Terror, Skill::Friends], &["no instrument"]),
            ],
        },
    ),
    (
        "surroundings",
        Family {
            has: |_, doing| matches!(doing, Doing::Unlocks | Doing::ChangesTheSky),
            likely: around::likely,
            leads_to: &[
                Brings::These(&[Skill::Knock], &around::OF_LOCKS),
                Brings::These(&[Skill::ControlWeather], &around::OF_THE_SKY),
            ],
        },
    ),
    (
        "company",
        Family {
            has: |_, doing| {
                use Doing::*;
                matches!(
                    doing,
                    Raises(_) | BringsBack | Conjures | Summons(_) | Assembles | Mounts
                )
            },
            likely: company::likely,
            leads_to: &company::LEADS_TO,
        },
    ),
    (
        "forms",
        Family {
            has: |_, doing| matches!(doing, Doing::Polymorphs | Doing::BecomesATree),
            likely: forms::likely,
            leads_to: forms::LEADS_TO,
        },
    ),
    (
        "copies",
        Family {
            has: |_, doing| matches!(doing, Doing::Copies),
            likely: copies::likely,
            leads_to: &copies::LEADS_TO,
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

/// Nothing but a text comes of these until others cast the same: `telling::together` compares what they do,
/// cast by cast and pulse by pulse, and `magic` how somebody casts them.
const FOR_SEVERAL: [Skill; 2] = [Skill::Enforest, Skill::Inferno];

/// As soon as `game` does something for a spell, it is compared, and no family is without its test.
#[test]
fn no_spell_is_left_out() {
    let done = Skill::ALL.iter().copied();
    let left_out: Vec<_> = { done }
        .filter(|spell| working::doing(*spell).is_some() && own_family(*spell).is_none())
        .collect();
    assert_eq!(left_out, FOR_SEVERAL);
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
        let (mut scene, mut cast) = scene(g, &of);
        if !rarely(g, 6) {
            (family.likely)(g, &mut scene);
        }
        gives_each_flag_once(&mut scene.people);
        if cast.spell == Skill::Clone && rarely(g, 2) {
            copies::try_luck(g, &scene, &mut cast);
        }
        (scene, cast, rarely(g, 4).then(|| g.int(0..11)))
    }
}

/// Every spell of a family does the same on both sides, and in the end all that the family leads to
/// has been seen, and somebody has read each text of each spell. What a spell does can change from one
/// level to the next, which chance seldom meets, so the case of each in which most came about is there
/// at every level as well.
fn compare(name: &str) {
    let (_, family) = { FAMILIES.iter() }
        .find(|(other, _)| *other == name)
        .unwrap();
    let all: Vec<Skill> = { Skill::ALL.iter().copied() }
        .filter(|spell| family.has(*spell))
        .collect();
    let own: Vec<Skill> = { all.iter().copied() }
        .filter(|spell| own_family(*spell) == Some(name))
        .collect();
    let texts = own.iter().copied().flat_map(|spell| {
        let texts = all_that_is_read(spell).into_iter();
        texts.map(move |text| (spell, text))
    });
    let mut server = rig();
    let mut fullest: BTreeMap<Skill, (usize, Scene, Cast)> = BTreeMap::new();
    let compare = |seldom: &mut Seldom, (mut scene, cast, wound): Case| {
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
        let mut came = noted(&theirs, &said, &cast);
        came.extend(match working::doing(cast.spell) {
            Some(Doing::Polymorphs | Doing::BecomesATree) => {
                forms::noted(&theirs, &scene.people, &cast)
            }
            _ => company::noted(&theirs, &scene.people),
        });
        came.extend(moves::of_riders(&theirs, &scene.people));
        came.extend(copies::noted(&theirs, &scene, &cast));
        seldom.notes(cast.spell, &said, came);
        assert_eq!(scene.ours(&cast), theirs);
        let before = fullest.get(&cast.spell).map_or(0, |(came, ..)| *came);
        if own.contains(&cast.spell) && theirs.events.len() > before {
            fullest.insert(cast.spell, (theirs.events.len(), scene, cast));
        }
    };
    let seldom = Seldom::new(texts, family.leads_to);
    seldom.compare(name, &all, |of| cases(family, of), compare);
    for (spell, (_, scene, mut cast)) in fullest {
        for level in 1..=125 {
            cast.level = level;
            let (theirs, _) = scene.server(&mut server, &cast);
            assert_eq!(scene.ours(&cast), theirs, "{spell:?} at level {level}");
        }
    }
}

/// Bolts, touches and storms.
#[test]
fn harm() {
    compare("harm");
}

/// What stays on somebody for a while.
#[test]
fn gifts() {
    compare("gifts");
}

#[test]
fn gifts_to_a_group() {
    compare("gifts_to_a_group");
}

#[test]
fn curses() {
    compare("curses");
}

/// Whom a storm hits gets cold, is thrown down or poisoned, and the poison may paralyse them.
#[test]
fn storms() {
    compare("storms");
    super::breaths();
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

/// Who goes, where they come to, what everybody reads, who is angry about it, and who stays.
#[test]
fn moves() {
    compare("moves");
}

/// Who is frightened, calmed or charmed, and who attacks for it.
#[test]
fn moods() {
    compare("moods");
}

/// The lock of a door, on both sides of it, or of something at hand, and the weather.
#[test]
fn surroundings() {
    compare("surroundings");
}

/// Whom a spell calls, what they are like and whom they follow, and what becomes of what they are
/// made of.
#[test]
fn company() {
    compare("company");
}

/// What somebody becomes, and that they are no longer who they were. All that is theirs is with the
/// shape, which has the better of what each of the two bodies had.
#[test]
fn forms() {
    compare("forms");
}

/// Another thing like one that there is, or none any more, and what it costs the caster.
#[test]
fn copies() {
    compare("copies");
    copies::a_copy_has_no_old_save();
}

/// Some of what somebody or a group is given is sung.
fn some_songs(g: &mut Source, scene: &mut Scene) {
    if rarely(g, 2) {
        a_song(g, scene);
    }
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
            *person = Person {
                is_away: !rarely(g, 3),
                race: UNDEAD,
                ..person.clone().into_monster()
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
        place,
        // Healing hurts nobody in whom a god is.
        is_away: true,
        race: UNDEAD,
        follows: Some(0),
        rides: None,
        affected: one.affected.with(AffectFlags::GROUP),
        flees: g.bool(),
        ..one.clone().into_monster()
    };
    one.hit_points = if one.flees { 100_000 } else { 5 };
}

/// Somebody sings, with something that they can play, to monsters that are wild or not, and weaker or
/// stronger.
fn of_any_mood(g: &mut Source, scene: &mut Scene) {
    a_song(g, scene);
    if let [singer, other, ..] = &mut scene.people[..]
        && rarely(g, 6)
        && other.follows.is_none()
    {
        // Nobody follows who follows them.
        singer.follows = Some(1);
        if g.bool() {
            singer.under.push(CHARMED);
        }
        (other.hit_points, other.flees) = (100_000, false);
    }
    for one in &mut scene.people {
        if one.body == Body::Player {
            continue;
        }
        if rarely(g, 6) {
            one.race = UNDEAD;
        }
        for (flag, not) in [(MonsterFlags::AGGRESSIVE, 1), (MonsterFlags::META_AGG, 5)] {
            if rarely(g, not + 1) {
                one.nature = one.nature.with(flag);
            }
        }
        if rarely(g, 2) {
            one.classes.levels = Levels::one(Class::Warrior, g.int(1..40));
        }
    }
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
