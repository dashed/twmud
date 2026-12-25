//! What each spell does: `game::spells::working` and the C++ server, through `drive/spells.c`.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::drive::Program;
use conformance::spells::{
    At, Body, Cast, Event, KINDS, Kinds, Most, On, Person, Place, Scene, Seen, Thing, UNDEAD,
    against_poison, start,
};
use conformance::spells::{BARE, Shield};
use conformance::world::Seeded;
use ephyra::Source;
use game::class::{Class, Classes, Levels};
use game::effects::change::Change;
use game::random::Random as _;
use game::skills::{Skill, Targets};
use game::slot::Slot;
use game::spells::gives::Step;
use game::spells::harm::{self, Harm, InWater, Misses, Seen as Sight};
use game::spells::working::{self, Doing};
use game::world::code::{Code as _, Coded, ItemKind, Sector, Sex};
use game::world::flags::{AffectFlags, Immunities, ItemFlags, MoreAffectFlags, RoomFlags};
use game::world::live::Conditions;
use game::world::number::ItemNumber;
use game::world::template::{Effect as Property, Immunity, MOST_EFFECTS};
use rules::experience::for_next;
use rules::position::Position;

use crate::{cover, reaches};

pub(super) fn rig() -> Program {
    static DRIVER: OnceLock<PathBuf> = OnceLock::new();
    start(DRIVER.get_or_init(|| driver("spells", Build::Normal)))
}

/// Neither hungry nor thirsty nor drunk.
const SATED: Conditions = Conditions::new(0, 20, 20);

/// One time in `many`.
pub(super) fn rarely(g: &mut Source, many: u32) -> bool {
    *g.weighted(&[(many - 1, false), (1, true)])
}

pub(super) fn classes(g: &mut Source) -> Classes {
    let mut classes = Classes::default();
    for _ in 0..*g.weighted(&[(6, 1), (2, 2), (1, 3)]) {
        let class = *g.pick(&Class::ALL);
        let level = match g.weighted(&[(4, 0), (2, 1), (1, 2)]) {
            0 => g.int(1..126),
            1 => 5 * g.int(1..26),
            _ => 125,
        };
        classes.levels.0[class as usize] = level;
        classes.set.0 |= 1 << class as u16;
    }
    classes
}

/// Somebody comes to those who are there.
pub(super) fn person(g: &mut Source, others: &[Person]) -> Person {
    let is_first = others.is_empty();
    let place = match is_first {
        true => Place::Here,
        false => *g.weighted(&[(6, Place::Here), (1, Place::Near), (1, Place::Far)]),
    };
    let mut affected = AffectFlags::default();
    if rarely(g, 3) {
        affected = affected.with(AffectFlags::GROUP);
    }
    for flag in [AffectFlags::PARALYSIS, AffectFlags::INVISIBLE] {
        if rarely(g, 8) {
            affected = affected.with(flag);
        }
    }
    let someone = |g: &mut Source| (!is_first).then(|| g.int(0..others.len()));
    let under = [
        (Skill::Weakness, change(1, -3, 0)),
        (Skill::Poison, change(52, 7, AffectFlags::POISON.0)),
        (Skill::Poison, change(1, -2, AffectFlags::POISON.0)),
        (Skill::Paralyze, change(0, 0, AffectFlags::PARALYSIS.0)),
    ];
    let under = match rarely(g, 4) {
        true => vec![*g.pick(&under)],
        false => Vec::new(),
    };
    let is_monster = rarely(g, 2);
    let classes = classes(g);
    // No monster has a class, but the level of a warrior.
    let level = classes.levels.0.into_iter().max().unwrap_or_default();
    let of_a_monster = Classes {
        levels: Levels::one(Class::Warrior, level),
        ..Classes::default()
    };
    let hit_points = match g.weighted(&[(4, 100_000), (2, 1), (2, 300), (1, 0)]) {
        0 if !is_first => -g.int(0..11),
        0 => 1,
        some => *some,
    };
    // They miss few or many, or have more than they can have.
    let missing = *g.weighted(&[(2, 0), (2, 7), (2, 60), (2, 1_000), (1, -40)]);
    Person {
        place,
        body: match is_monster {
            true => Body::Monster,
            false => Body::Player,
        },
        is_away: rarely(g, 12),
        is_god: rarely(g, 10),
        classes: if is_monster { of_a_monster } else { classes },
        constitution: *g.pick(&[3, 10, 18]),
        abilities: [(); 5].map(|()| *g.weighted(&[(3, 10), (1, 3), (1, 15), (1, 18)])),
        race: if rarely(g, 4) { UNDEAD } else { 0 },
        alignment: match g.weighted(&[(3, 0), (1, 1), (1, 2)]) {
            0 => *g.pick(&[-1000, -351, -350, -51, 0, 60, 349, 350, 351, 1000]),
            1 => g.int(-1000..1001),
            _ => 0,
        },
        knows: Vec::new(),
        immunity: against_poison(*g.weighted(&[(4, 0), (1, 1), (1, 2), (1, 4), (1, 7)])),
        saving_throws: [(); 5].map(|()| *g.weighted(&[(3, 0), (1, -20), (1, 20), (1, 5)])),
        hit_points,
        most: Most {
            hit_points: hit_points.max(1) + missing,
            mana: g.int(0..150),
            moves: g.int(0..150),
        },
        experience: *g.weighted(&[(2, 0), (2, 2_600), (2, 12_400), (1, 50_000_000)]),
        sex: *g.pick(&[Sex::Male, Sex::Female, Sex::Neutral]),
        sees_colors: rarely(g, 2),
        flees: rarely(g, 5),
        shield: Shield::None,
        hands: BARE,
        avenged: false,
        affected,
        more: MoreAffectFlags::default(),
        mana: g.int(0..200),
        moves: g.int(0..100),
        conditions: SATED,
        position: Position::Standing,
        follows: someone(g).filter(|_| rarely(g, 4)),
        rides: None,
        fights: None,
        holds: false,
        grown: Vec::new(),
        under: under
            .into_iter()
            .map(|(spell, change)| (spell, g.int(0..9), change))
            .collect(),
    }
}

pub(super) fn change(on: i8, by: i64, flags: u64) -> Change {
    Change {
        on,
        by,
        flags: flags.cast_signed(),
    }
}

/// Whether it can be cast on a thing, by the list of the server.
fn takes_things(spell: Skill) -> bool {
    let targets = spell.terms().targets;
    [Targets::OBJ_INV, Targets::OBJ_ROOM, Targets::OBJ_EQUIP]
        .into_iter()
        .any(|things| targets.has(things))
}

fn is_only_for_things(spell: Skill) -> bool {
    takes_things(spell) && !spell.terms().targets.has(Targets::CHAR_ROOM)
}

/// Whether the first one can cast the spell at something that is there.
fn can_be_aimed_at(spell: Skill, at: At) -> bool {
    let targets = spell.terms().targets;
    match at {
        At::Carried(0) => targets.has(Targets::OBJ_INV),
        At::Worn(0, _) => targets.has(Targets::OBJ_EQUIP),
        At::OnTheFloor(Place::Here) => targets.has(Targets::OBJ_ROOM),
        _ => false,
    }
}

/// Whether it does something with the words behind its name.
fn takes_words(spell: Skill) -> bool {
    spell == Skill::MinorCreation || spell.terms().targets.has(Targets::NAME)
}

/// What a cure takes away, by magic.c, with the flag that it gives. The table of `game` is no help
/// here: if it left one out, nobody would be under that.
fn cured_by(spell: Skill) -> &'static [(Skill, AffectFlags)] {
    match spell {
        Skill::CureBlind => &[(Skill::Blindness, AffectFlags::BLIND)],
        Skill::RemoveCurse => &[(Skill::Curse, AffectFlags(0))],
        Skill::RemovePoison => &[(Skill::Poison, AffectFlags::POISON)],
        Skill::RemoveParalysis => &[
            (Skill::Paralyze, AffectFlags::PARALYSIS),
            (Skill::Stun, AffectFlags::PARALYSIS),
        ],
        _ => &[],
    }
}

/// What each gift of a spell changes, so that somebody can be under it already, and what a cure
/// takes away.
fn gifts(spell: Skill) -> Vec<(Skill, Change)> {
    fn all_in(spell: Skill, steps: &[Step], all: &mut Vec<(Skill, Change)>) {
        for step in steps {
            match step {
                Step::Gift(gift) => {
                    let change = Change {
                        on: gift.on,
                        by: 0,
                        flags: gift.flags,
                    };
                    all.push((gift.of.unwrap_or(spell), change));
                }
                step => {
                    for steps in step.inside() {
                        all_in(spell, steps, all);
                    }
                }
            }
        }
    }
    let cured = cured_by(spell).iter();
    let mut all: Vec<_> = cured
        .map(|(spell, flags)| (*spell, change(0, 0, flags.0)))
        .collect();
    match working::doing(spell) {
        Some(Doing::Gives(gives)) => all_in(spell, gives.steps, &mut all),
        // Of the first ward, and of the second.
        Some(Doing::Wards(ward)) => {
            all.extend([26, 28].map(|on| (spell, change(on, ward.against.0.into(), 0))));
        }
        Some(Doing::ForTheGroup(spell)) => return gifts(spell),
        Some(
            Doing::Harms(_)
            | Doing::Heals(_)
            | Doing::Dispels
            | Doing::Unweaves
            | Doing::Reveals
            | Doing::Turns
            | Doing::Gusts
            | Doing::Webs
            | Doing::Refreshes
            | Doing::GivesMana
            | Doing::TakesWounds
            | Doing::Drains
            | Doing::Feasts
            | Doing::Blesses
            | Doing::Makes(_)
            | Doing::Creates
            | Doing::Locates
            | Doing::OnlyForThings,
        )
        | None => (),
    }
    all
}

/// Everything that a song can be played on.
const INSTRUMENTS: [i32; 10] = [
    32311, 32312, 32313, 32314, 32315, 32316, 6705, 6720, 6722, 6778,
];

/// One of the shipped file of any of these kinds.
fn number(g: &mut Source, kinds: &[ItemKind]) -> ItemNumber {
    let kind = *g.pick(kinds);
    let all = Kinds::Some.known().items.iter();
    let all: Vec<_> = all.filter(|one| one.kind == kind.into()).collect();
    g.pick(&all).number
}

/// What there is. The first one holds something, or has the spell something to be cast on, but for
/// one time in eight. In this spell some kinds
/// are more likely than others.
fn things(g: &mut Source, people: usize, spell: Skill) -> Vec<Thing> {
    let likely: &[ItemKind] = match spell {
        Skill::EnchantWeapon => &[ItemKind::Weapon],
        Skill::HardenWeapon => &[ItemKind::FireWeapon],
        Skill::Poison | Skill::RemovePoison | Skill::DetectPoison => {
            &[ItemKind::Food, ItemKind::DrinkContainer]
        }
        _ => ItemKind::ALL,
    };
    let within_reach = [
        At::Carried(0),
        At::Worn(0, Slot::Held),
        At::OnTheFloor(Place::Here),
    ];
    let within_reach: Vec<At> = (within_reach.into_iter())
        .filter(|at| can_be_aimed_at(spell, *at))
        .collect();
    let mut all: Vec<Thing> = Vec::new();
    for _ in 0..*g.weighted(&[(1, 0), (3, 1), (3, 3), (1, 6)]) {
        let whose = g.int(0..people);
        let at = match all.len() {
            0 if takes_things(spell) => *g.pick(&within_reach),
            0 => At::Worn(0, Slot::Held),
            before => match g.weighted(match spell {
                Skill::LocateObject => &[(2, 0), (1, 1), (3, 2), (3, 3)],
                _ => &[(4, 0), (3, 1), (1, 2), (1, 3)],
            }) {
                0 => At::Carried(whose),
                1 => At::Worn(whose, *g.pick(&Slot::ALL)),
                2 => At::OnTheFloor(*g.pick(&[Place::Here, Place::Near, Place::Far])),
                _ => At::Inside(g.int(0..before)),
            },
        };
        let is_taken = matches!(at, At::Worn(..)) && all.iter().any(|other| other.at == at);
        if is_taken {
            continue;
        }
        let number = match (at, rarely(g, 6)) {
            (_, true) => ItemNumber::NONE,
            (At::Worn(_, Slot::Held), false) => ItemNumber(*g.pick(&INSTRUMENTS)),
            _ => match rarely(g, 4) {
                false => number(g, likely),
                true => number(g, ItemKind::ALL),
            },
        };
        let mut one = Thing::new(at, number);
        for flag in [
            ItemFlags::NODROP,
            ItemFlags::INVISIBLE,
            ItemFlags::MAGIC,
            ItemFlags::HARDEN,
        ] {
            one.flags = match g.weighted(&[(2, 0), (2, 1), (3, 2)]) {
                0 => one.flags.without(flag),
                1 => one.flags.with(flag),
                _ => one.flags,
            };
        }
        // Of a meal, whether it is poisoned.
        if likely.contains(&ItemKind::Food) {
            one.values[3] = g.int(0..2);
        }
        if spell == Skill::Identify {
            // What a god or a player has made of them.
            for value in &mut one.values {
                if rarely(g, 3) {
                    *value = *g.pick(&[
                        -1, 0, 1, 4, 5, 9, 10, 12, 13, 250, 251, 489, 490, 500, 501, 750, 751,
                        1000, 1001,
                    ]);
                }
            }
            // No pile in the game has less than no coins.
            let kind = Kinds::Some.known().items.find(number);
            if kind.is_some_and(|kind| kind.kind.known() == Some(ItemKind::Money)) {
                one.values[0] = one.values[0].max(0);
            }
            for effect in &mut one.effects {
                if rarely(g, 3) && !matches!(at, At::Worn(..)) {
                    effect.on = g.int(0..60);
                    effect.by = *g.pick(&[-300, -1, 0, 1, 2, 77, 1 << 20, i64::from(i32::MIN)]);
                }
            }
        }
        if rarely(g, 3) && !matches!(at, At::Worn(..)) {
            one.effects = [(); MOST_EFFECTS].map(|()| Property { on: 18, by: 1 });
        }
        all.push(one);
    }
    all
}

/// Something that somebody types behind a spell.
fn words(g: &mut Source, spell: Skill, things: &[Thing]) -> String {
    if spell == Skill::MinorCreation {
        return g
            .pick(&[
                "sword",
                " shield",
                "the BAG",
                "barrel of ale",
                "food",
                "",
                "gold",
                "swor",
                "to",
            ])
            .to_string();
    }
    let all = &Kinds::Some.known().items;
    let one = match rarely(g, 5) || things.is_empty() {
        true => all.find(number(g, ItemKind::ALL)),
        false => all.find(g.pick(things).number),
    };
    let names = one.map_or(&b"something"[..], |one| one.name.as_bytes());
    let names = str::from_utf8(names).unwrap();
    let names: Vec<&str> = names.split(' ').collect();
    let mut wanted = g.pick(&names).to_string();
    match g.weighted(&[(6, 0), (1, 1), (1, 2), (1, 3)]) {
        0 => (),
        1 => wanted += ".",
        2 => wanted += &format!("-{}", g.pick(&names)),
        _ => wanted.make_ascii_uppercase(),
    }
    wanted
}

/// Somebody rides or fights another one.
fn pairs(g: &mut Source, people: &mut [Person]) {
    for who in 0..people.len() {
        let others: Vec<usize> = (0..people.len())
            .filter(|other| *other != who && people[*other].place == people[who].place)
            .collect();
        if others.is_empty() {
            continue;
        }
        let mount = *g.pick(&others);
        let is_free = people
            .iter()
            .all(|person| person.rides != Some(mount) && person.rides != Some(who))
            && people[mount].rides.is_none();
        if is_free && rarely(g, 8) {
            people[who].rides = Some(mount);
        }
        if rarely(g, 5) {
            people[who].fights = Some(*g.pick(&others));
        }
    }
}

pub(super) fn scene(g: &mut Source, spells: &[Skill]) -> (Scene, Cast) {
    let spell = *g.pick(spells);
    let mut people = Vec::new();
    for _ in 0..*g.weighted(&[(1, 1), (3, 2), (3, 3), (2, 5)]) {
        let one = person(g, &people);
        people.push(one);
    }
    pairs(g, &mut people);
    if !people[0].is_monster() && rarely(g, 2) {
        people[0].knows = vec![(spell, g.int(1..101))];
    }
    let gifts = gifts(spell);
    for person in &mut people {
        if !gifts.is_empty() && rarely(g, 4) {
            let (of, change) = *g.pick(&gifts);
            person.under.push((of, g.int(0..9), change));
        }
    }
    // Who is followed or ridden, or rides, does not die here: what comes of that is not asked.
    for who in 0..people.len() {
        let is_whom = |other: &Person| other.follows == Some(who) || other.rides == Some(who);
        if people.iter().any(is_whom) || people[who].rides.is_some() {
            people[who].hit_points = 100_000;
            people[who].flees = false;
        }
    }
    let source = *g.weighted(&[
        // Only a potion has this one.
        (
            if spell == Skill::Blessing { 30 } else { 0 },
            working::Source::Potion,
        ),
        (5, working::Source::Spell),
        (1, working::Source::Potion),
        (2, working::Source::Wand),
        (2, working::Source::Staff),
        (1, working::Source::Scroll),
    ]);
    let things = things(g, people.len(), spell);
    let within_reach: Vec<usize> = (0..things.len())
        .filter(|place| can_be_aimed_at(spell, things[*place].at))
        .collect();
    // A staff is for nobody in particular.
    let on = match source {
        working::Source::Staff => None,
        _ if rarely(g, 6) => None,
        _ if takes_words(spell) => Some(On::Words(words(g, spell, &things))),
        _ if !within_reach.is_empty() && (is_only_for_things(spell) || rarely(g, 2)) => {
            Some(On::Thing(*g.pick(&within_reach)))
        }
        _ => Some(On::Person(g.int(0..people.len()))),
    };
    let own = people[0].level();
    let scene = Scene {
        sector: *g.weighted(&[
            (4, Sector::Field),
            (3, Sector::Underwater),
            (1, Sector::City),
            (1, Sector::Forest),
            (1, Sector::Hills),
            (1, Sector::Mountain),
            (1, Sector::Desert),
            (1, Sector::WaterSwim),
        ]),
        flags: match rarely(g, 5) {
            true => RoomFlags::INDOORS,
            false => RoomFlags::default(),
        },
        sky: g.int(0..4),
        sun: g.int(0..4),
        is_dark: rarely(g, 8),
        people,
        things,
        kinds: match rarely(g, 12) {
            true => Kinds::None,
            false => Kinds::Some,
        },
    };
    let cast = Cast {
        spell,
        level: match rarely(g, 4) {
            // Half as many things are too many.
            true if spell == Skill::LocateObject => g.int(1..6),
            true => g.int(1..126),
            false => own,
        },
        source,
        on,
        seed: g.int(0..u64::MAX),
    };
    (scene, cast)
}

/// All texts of a spell.
fn all_that_is_read(spell: Skill) -> Vec<&'static str> {
    match working::doing(spell) {
        Some(Doing::Harms(harm)) => read_of_harm(harm),
        Some(Doing::Gives(gives)) => {
            let mut texts = Vec::new();
            read_in(gives.steps, &mut texts);
            texts
        }
        Some(Doing::Wards(ward)) => vec![ward.own, ward.others],
        Some(Doing::Heals(heals)) => vec![heals.own, heals.around],
        Some(Doing::ForTheGroup(spell)) => all_that_is_read(spell),
        Some(
            Doing::Dispels
            | Doing::Unweaves
            | Doing::Reveals
            | Doing::Turns
            | Doing::Gusts
            | Doing::Webs
            | Doing::Refreshes
            | Doing::GivesMana
            | Doing::TakesWounds
            | Doing::Drains
            | Doing::Feasts
            | Doing::Blesses
            | Doing::Makes(_)
            | Doing::Creates
            | Doing::Locates
            | Doing::OnlyForThings,
        )
        | None => Vec::new(),
    }
}

pub(super) fn read_in(steps: &'static [Step], texts: &mut Vec<&'static str>) {
    for step in steps {
        match step {
            Step::Tell(_, text)
            | Step::Show(_, text)
            | Step::Feels(_, text)
            | Step::Around { text, .. }
            | Step::Between { text, .. }
            | Step::Counts { text, .. } => {
                texts.push(text);
            }
            Step::Needs(needs) => texts.extend(needs.0.iter().map(|(_, text)| *text)),
            Step::When(..)
            | Step::Stop(..)
            | Step::Either(..)
            | Step::All(_)
            | Step::Hurts(_)
            | Step::Strikes { .. }
            | Step::Waits(..)
            | Step::Gift(_)
            | Step::Attacks(_)
            | Step::Faces(_)
            | Step::StopsFighting(_)
            | Step::Holds
            | Step::Releases(_)
            | Step::Paces(..)
            | Step::Sits(_)
            | Step::Drains(_)
            | Step::Free(..)
            | Step::Paralyses(_)
            | Step::Drops
            | Step::FallsAsleep
            | Step::Peace
            | Step::Hates
            | Step::StrikesBack
            | Step::Poison
            | Step::Purify
            | Step::Sets(..)
            | Step::Clears(..)
            | Step::Rests
            | Step::TakesOff(_)
            | Step::Tires(_) => (),
        }
        for steps in step.inside() {
            read_in(steps, texts);
        }
    }
}

fn read_of_harm(harm: &'static Harm) -> Vec<&'static str> {
    let mut texts: Vec<&str> = Vec::new();
    let both = |sight: Sight| [sight.here, sight.near];
    let needs = match harm {
        Harm::Bolts(bolts) => {
            if let Some(misses) = &bolts.misses {
                let Misses {
                    caster,
                    others,
                    victim,
                    ..
                } = misses;
                texts.extend([caster, others, victim]);
            }
            match bolts.in_water {
                InWater::Same => (),
                InWater::Weaker { caster, others } => texts.extend([caster, others]),
                InWater::Spreads { seen, .. } | InWater::SpreadsAtOnce { seen, .. } => {
                    texts.extend(both(seen));
                }
            }
            bolts.needs
        }
        Harm::Touch(touch) => {
            texts.extend(touch.begins.iter().flat_map(|(others, own)| [others, own]));
            touch.needs
        }
        Harm::Storm(storm) => {
            texts.extend(both(storm.seen));
            texts.extend(storm.in_water.into_iter().flat_map(both));
            storm.needs
        }
    };
    texts.extend(needs.0.iter().map(|(_, text)| *text));
    texts
}

/// Those that hurt: who is hurt, how much and in which order, who reads what, and what is drawn for
/// it. Each text of each spell comes up: the rarest once in about 800 cases.
#[test]
fn spells_hurt_as_in_the_server() {
    const CASES: usize = 8_000;
    let spells: Vec<Skill> = (Skill::ALL.iter().copied())
        .filter(|spell| harm::of(*spell).is_some())
        .collect();
    agree(CASES, &spells, &["dies", "lies dying"], |_, _| ());
}

/// Whom a storm hits gets cold, is thrown down or poisoned, and the poison may paralyse them. It
/// lifts nobody who lies there dying of the same storm: before compat/0175 the wind did.
#[test]
fn a_storm_leaves_what_it_leaves_in_the_server() {
    let spells = [Skill::IceStorm, Skill::WindStorm, Skill::PoisonGas];
    let outcomes = [
        "cold",
        "thrown down",
        "thrown down, dying",
        "poisoned",
        "stiff",
    ];
    agree(4_000, &spells, &outcomes, |g, scene| {
        for person in &mut scene.people {
            if rarely(g, 2) {
                person.saving_throws = [20; 5];
                person.immunity = against_poison(0);
                person.constitution = 3;
            }
        }
    });
}

/// A strong gust throws down everybody around, by the function that a wind storm uses: whoever has
/// hit points sits, and whoever is dying stays as they lay.
#[test]
fn a_gust_lifts_nobody() {
    let with = |hit_points| Person {
        body: Body::Monster,
        saving_throws: [20; 5],
        hit_points,
        ..somebody()
    };
    let hit_points = [100_000, 6, -1, -4, -8].map(with);
    let scene = in_a_field([vec![somebody()], hit_points.to_vec()].concat());
    let gust = Cast {
        spell: Skill::Gust,
        level: 50,
        source: working::Source::Spell,
        on: Some(On::Person(1)),
        seed: 7,
    };
    let (seen, said) = scene.server(&mut rig(), &gust);
    let lie: Vec<_> = seen.people.iter().map(|person| person.position).collect();
    let numbers = [
        Position::Standing,
        Position::Sitting,
        Position::Sitting,
        Position::Stunned,
        Position::Incapacitated,
        Position::MortallyWounded,
    ];
    assert_eq!(
        lie,
        numbers.map(|lies| i64::from(Coded::from(lies).number())),
        "{said:?}"
    );
}

/// Those that put somebody under something, for one or for a whole group: what it changes, how
/// long it lasts and who pays, whether it comes to what is there already, who saves themselves,
/// who begins a fight, and what is read.
#[test]
fn spells_give_what_they_give_in_the_server() {
    let spells = those(|doing| match doing {
        Doing::ForTheGroup(spell) => !matches!(spell, Skill::Heal | Skill::CureLight),
        _ => matches!(doing, Doing::Gives(_) | Doing::Wards(_)),
    });
    let outcomes = ["given", "a fight", "nothing read"];
    agree(12_000, &spells, &outcomes, |_, _| ());
}

/// The spells that do something to things: who reads what of it, and what the thing is like then.
#[test]
fn spells_do_to_things_what_they_do_in_the_server() {
    let spells = for_things(false);
    let outcomes = [
        "is cursed",
        "is not cursed",
        "glows blue",
        "turns invisible",
        "is poisoned",
        "cannot be poisoned",
        "steams",
        "poison is found",
        "none is found",
    ];
    agree(8_000, &spells, &outcomes, |_, _| ());
}

/// The spells that can be cast on things, and only on them or not.
fn for_things(only: bool) -> Vec<Skill> {
    (Skill::ALL.iter().copied())
        .filter(|spell| takes_things(*spell) && is_only_for_things(*spell) == only)
        .filter(|spell| working::doing(*spell).is_some())
        .collect()
}

/// Those that are for nothing but things: what a thing is like then, and what is said of it, also
/// if it has a spell already, or no place left for one.
#[test]
fn spells_change_things_as_in_the_server() {
    let outcomes = [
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
    ];
    let mut spells = for_things(true);
    spells.push(Skill::EnchantWeapon);
    agree(12_000, &spells, &outcomes, |g, scene| {
        if rarely(g, 2) {
            scene.people[0].alignment = *g.pick(&[-1000, -350, -349, 349, 350, 1000]);
        }
    });
}

/// Whether a weapon hardens depends on a throw and a little on the level of a ranger: around each
/// level that counts, with each throw that could decide it.
#[test]
fn a_weapon_hardens_as_in_the_server() {
    let mut server = rig();
    let around = [50, 70, 90, 110, 124].map(|level| [level, level + 1]);
    for level in around.as_flattened() {
        for throw in 14..=21 {
            let mut scene = in_a_field(vec![somebody()]);
            scene.people[0].classes.levels.0[Class::Ranger as usize] = *level;
            let weapons = Kinds::Some.known().items.iter();
            let weapon = { weapons }.find(|one| one.kind == ItemKind::FireWeapon.into());
            scene.things = vec![Thing::new(At::Carried(0), weapon.unwrap().number)];
            scene.things[0].flags = ItemFlags::default();
            let thrown = |seed: &u64| Seeded::new(*seed).number(1, 101);
            let cast = Cast {
                spell: Skill::HardenWeapon,
                level: 100,
                source: working::Source::Spell,
                on: Some(On::Thing(0)),
                seed: (0..).find(|seed| thrown(seed) == throw).unwrap(),
            };
            scene.enter(&mut server);
            let (seen, _) = scene.server(&mut server, &cast);
            let ours = scene.ours(&cast);
            assert_eq!(ours, seen, "level {level}, thrown {throw}");
        }
    }
}

/// Those that make something, and the one that says where things are: what there is then, whose it
/// is and what it is like, also where the game does not know the kind.
#[test]
fn spells_make_and_find_things_as_in_the_server() {
    let mut spells: Vec<Skill> = (Skill::ALL.iter().copied())
        .filter(|spell| {
            matches!(
                working::doing(*spell),
                Some(Doing::Makes(_) | Doing::Creates | Doing::Locates)
            )
        })
        .collect();
    // There are many places where a thing can be, and many reasons why there is no light.
    spells.extend([Skill::LocateObject; 6]);
    spells.extend([Skill::CreateLight, Skill::CreateLight, Skill::Moonbeam]);
    let outcomes = [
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
    ];
    agree(10_000, &spells, &outcomes, |g, scene| {
        if rarely(g, 2) {
            sings(&mut scene.people[0]);
        }
    });
}

/// What they do is a song now, whatever their level is.
fn sings(who: &mut Person) {
    who.is_also(Class::Bard, who.classes.levels.of(Class::Bard));
}

/// Whoever has lost their link can still be made to cast a spell, by an order or by a god. They
/// do not turn into somebody else then, and nobody is made for it whom no room has. No light is
/// made for a bard without an instrument either. Before compat/0216 there was a new one each time.
#[test]
fn nothing_is_made_for_who_may_not() {
    let mut server = rig();
    let mut scene = in_a_field(vec![somebody()]);
    sings(&mut scene.people[0]);
    let cast = Cast {
        spell: Skill::CreateLight,
        level: 100,
        source: working::Source::Spell,
        on: None,
        seed: 7,
    };
    let (seen, _) = scene.server(&mut server, &cast);
    assert_eq!((seen.things.as_slice(), seen.drawn), (&[][..], 0));

    for spell in [Skill::PolymorphSelf, Skill::Tree] {
        let mut scene = in_a_field(vec![somebody()]);
        scene.people[0].is_away = true;
        scene.people[0].classes.levels.0 = [100; 11];
        let cast = Cast {
            spell,
            level: 100,
            source: working::Source::Spell,
            on: None,
            seed: 7,
        };
        let (seen, said) = scene.server(&mut server, &cast);
        assert_eq!((seen.newcomers, seen.drawn), (0, 0), "{spell:?}: {said:?}");
    }
}

/// `identify` says the same of every kind of thing that the game has.
#[test]
fn everything_is_identified_as_in_the_server() {
    let mut server = rig();
    let all = &Kinds::All.known().items;
    assert!(all.iter().count() > 2_900);
    for kind in all.iter() {
        let mut scene = in_a_field(vec![somebody()]);
        scene.kinds = Kinds::All;
        let mut thing = Thing::new(At::Carried(0), kind.number);
        thing.flags = kind.flags;
        thing.values = kind.values;
        for (place, effect) in thing.effects.iter_mut().zip(&kind.effects) {
            *place = *effect;
        }
        scene.things = vec![thing];
        let cast = Cast {
            spell: Skill::Identify,
            level: 100,
            source: working::Source::Spell,
            on: Some(On::Thing(0)),
            seed: 7,
        };
        scene.enter(&mut server);
        let (seen, _) = scene.server(&mut server, &cast);
        assert_eq!(scene.ours(&cast), seen, "{}", kind.number);
    }
}

/// A song, on everything that somebody could think of as an instrument.
#[test]
fn songs_need_an_instrument_as_in_the_server() {
    let spells = [Skill::Fly, Skill::Blur, Skill::Silence, Skill::Unweave];
    let outcomes = ["no instrument", "not an instrument", "given"];
    agree(3_000, &spells, &outcomes, |g, scene| {
        if rarely(g, 2) {
            sings(&mut scene.people[0]);
        }
    });
}

/// Any song can be played on any instrument in both servers, also the best one, `unweave`, on the
/// first of the list and on the last. Before compat/0207 nobody could play these two.
#[test]
fn every_instrument_can_be_played() {
    let mut server = rig();
    for number in INSTRUMENTS {
        for spell in [Skill::Blur, Skill::Unweave] {
            let mut scene = in_a_field(vec![somebody(); 2]);
            scene.things = vec![Thing::new(At::Worn(0, Slot::Held), ItemNumber(number))];
            let cast = Cast {
                spell,
                level: 100,
                source: working::Source::Spell,
                on: Some(On::Person(1)),
                seed: 7,
            };
            scene.enter(&mut server);
            let (seen, said) = scene.server(&mut server, &cast);
            let refused = said.iter().any(|text| text.contains("cannot play"));
            assert!(!refused, "{number}: {said:?}");
            assert_eq!(scene.ours(&cast), seen, "{number}");
        }
    }
}

/// Those after which somebody can do nothing, or is faster, slower, sad or inspired: how well the
/// caster has to do it, who begins a fight for it or stops fighting, and how long it lasts.
#[test]
fn songs_sleep_and_paralysis_take_hold_as_in_the_server() {
    // Twice those that end a fight.
    let spells = [
        Skill::Paralyze,
        Skill::Paralyze,
        Skill::Sleep,
        Skill::Sleep,
        Skill::Lullabye,
        Skill::Inspire,
        Skill::Slow,
        Skill::Haste,
        Skill::Despair,
    ];
    let outcomes = [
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
    ];
    agree(12_000, &spells, &outcomes, |g, scene| {
        let (singer, others) = scene.people.split_first_mut().unwrap();
        // With something that they can play, most of the time.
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
                other.immunity = Immunity {
                    immune: Immunities(g.int(0..2) * Immunities::BARD.0),
                    resistant: Immunities(g.int(0..2) * Immunities::BARD.0),
                    susceptible: Immunities(g.int(0..2) * Immunities::BARD.0),
                };
            }
        }
    });
}

/// What the gods do to the undead for a caster, and how a gust of wind goes round.
#[test]
fn the_undead_are_turned_and_the_wind_blows_as_in_the_server() {
    let spells = [Skill::Turn, Skill::Gust];
    let outcomes = [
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
    ];
    agree(8_000, &spells, &outcomes, |g, scene| {
        for person in &mut scene.people {
            person.race = if rarely(g, 3) { 0 } else { UNDEAD };
        }
    });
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

/// Healing, for one and for a group, and what hurts the undead by it. What a cleric learns, with the
/// words for it and the next levels, and that their file is written. Refreshing, a feast, mana for
/// another, taking the wounds or half of the life of somebody, and a web.
#[test]
fn spells_heal_as_in_the_server() {
    let spells = those(|doing| {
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
        )
    });
    assert_eq!(spells.len(), 12, "{spells:?}");
    let outcomes = [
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
    ];
    agree(6_000, &spells, &outcomes, who_heals);
}

/// The blessing of a paladin, which only a potion has: all that it gives at once, by the level of the
/// potion and by how good whoever drinks it is.
#[test]
fn a_potion_blesses_as_in_the_server() {
    let outcomes = [
        "blessed",
        "holy power",
        "healed",
        "learns",
        "logged",
        "waits",
    ];
    agree(6_000, &[Skill::Blessing], &outcomes, who_heals);
}

/// What dispel magic, the song that does the same and the fog take away, from players and from
/// monsters, and which of these begin to fight.
#[test]
fn what_others_have_put_up_ends_as_in_the_server() {
    let spells = [Skill::DispelMagic, Skill::Unweave, Skill::FaerieFog];
    let outcomes = [
        "a spell ends",
        "a shield ends",
        "revealed",
        "a fight",
        "far away",
        "waits",
    ];
    agree(8_000, &spells, &outcomes, |g, scene| {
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
    });
}

/// Every spell comes out of a potion, a weapon, a staff and a scroll that is read for nobody,
/// also one that is for things, which none of them has. Before compat/0138 that ended the server
/// for 13 spells.
#[test]
fn no_spell_misses_what_it_is_for() {
    let mut server = rig();
    let mut gone = Vec::new();
    let scene = in_a_field(vec![somebody(); 3]);
    let spells = Skill::ALL.iter().filter(|spell| spell.terms().is_cast);
    for spell in spells.copied() {
        for (source, on) in [
            (working::Source::Potion, Some(On::Person(0))),
            (working::Source::Wand, Some(On::Person(1))),
            (working::Source::Staff, None),
            (working::Source::Scroll, None),
        ] {
            let cast = Cast {
                spell,
                level: 100,
                source,
                on,
                seed: 7,
            };
            let done = catch_unwind(AssertUnwindSafe(|| scene.server(&mut server, &cast)));
            if done.is_err() {
                gone.push((spell, source));
                server = rig();
            }
        }
    }
    assert!(gone.is_empty(), "{gone:#?}");
}

/// A player without anything special.
pub(super) fn somebody() -> Person {
    Person {
        place: Place::Here,
        body: Body::Player,
        is_away: false,
        is_god: false,
        classes: Classes::default(),
        constitution: 10,
        abilities: [10; 5],
        race: 0,
        alignment: 0,
        knows: Vec::new(),
        immunity: against_poison(0),
        saving_throws: [0; 5],
        hit_points: 100_000,
        most: Most {
            hit_points: 100_000,
            mana: 100,
            moves: 100,
        },
        experience: 0,
        sex: Sex::Neutral,
        sees_colors: false,
        flees: false,
        shield: Shield::None,
        hands: BARE,
        avenged: false,
        affected: AffectFlags::default(),
        more: MoreAffectFlags::default(),
        mana: 100,
        moves: 100,
        conditions: SATED,
        position: Position::Standing,
        follows: None,
        rides: None,
        fights: None,
        holds: false,
        under: Vec::new(),
        grown: Vec::new(),
    }
}

pub(super) fn in_a_field(people: Vec<Person>) -> Scene {
    Scene {
        sector: Sector::Field,
        flags: RoomFlags::default(),
        sky: 0,
        sun: 2,
        is_dark: false,
        people,
        things: Vec::new(),
        kinds: Kinds::Some,
    }
}

/// All spells that do something like this.
fn those(is_one: impl Fn(Doing) -> bool) -> Vec<Skill> {
    let all = Skill::ALL.iter().copied();
    all.filter(|spell| working::doing(*spell).is_some_and(&is_one))
        .collect()
}

/// Each of the spells does the same on both sides in scenes that are changed like this, and somebody
/// reads each of its texts. Among many spells a text of one comes up seldom, so those with a text
/// that nobody has read by then are cast again.
fn agree(cases: usize, spells: &[Skill], outcomes: &[&str], change: fn(&mut Source, &mut Scene)) {
    let mut server = rig();
    let mut texts = BTreeMap::new();
    for spell in spells {
        texts.extend(
            all_that_is_read(*spell)
                .into_iter()
                .map(|text| ((*spell, text), 0)),
        );
    }
    let done = Cell::new(0);
    let scenes = |spells: Vec<Skill>| {
        move |g: &mut Source| {
            let (mut scene, cast) = scene(g, &spells);
            change(g, &mut scene);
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
    };
    let mut compare = |outcomes: &[&str], texts: &mut BTreeMap<_, _>, case| {
        let (mut scene, cast, wound): (Scene, Cast, Option<i32>) = case;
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
        for outcome in noted(&theirs, &said, &cast, texts) {
            if outcomes.contains(&outcome) {
                cover(true, outcome);
            }
        }
        done.set(done.get() + 1);
        scene.enter(&mut server);
        assert_eq!(scene.ours(&cast), theirs);
    };
    reaches(outcomes, cases as u64, scenes(spells.to_vec()), |case| {
        compare(outcomes, &mut texts, case);
    });
    for _ in 0..10 {
        let unread = texts.iter().filter(|(_, times)| **times == 0);
        let mut again: Vec<Skill> = unread.map(|((spell, _), _)| *spell).collect();
        again.dedup();
        // Whoever asked for fewer cases, or for one again, gets no others.
        if again.is_empty() || done.get() < cases {
            break;
        }
        reaches(&[], 1_000, scenes(again), |case| {
            compare(&[], &mut texts, case)
        });
    }
    let rare: Vec<_> = texts.iter().filter(|(_, times)| **times == 0).collect();
    assert!(
        done.get() < cases || rare.is_empty(),
        "nobody read {rare:?}"
    );
}

/// Who is hurt first, and how badly.
fn first_hurt(seen: &Seen) -> Option<(usize, i32)> {
    seen.events.iter().find_map(|event| match event {
        Event::Hurt { who, points, .. } => Some((
            usize::try_from(*who).unwrap(),
            i32::try_from(*points).unwrap(),
        )),
        _ => None,
    })
}

/// What somebody reads who is healed as one of a group.
const HEALED: [&str; 3] = [
    "You feel a little better.",
    "A warm feeling fills your body.",
    "a magnificent feast",
];

/// What has come of it.
fn noted(
    seen: &Seen,
    said: &[String],
    cast: &Cast,
    texts: &mut BTreeMap<(Skill, &'static str), u32>,
) -> Vec<&'static str> {
    let mut outcomes = Vec::new();
    if seen.people.iter().any(|person| person.room.is_none()) {
        outcomes.push("dies");
    }
    if (seen.people.iter()).any(|person| person.room.is_some() && person.position < 3) {
        outcomes.push("lies dying");
    }
    if said.iter().any(|text| text.contains("knocked to")) && outcomes.contains(&"lies dying") {
        outcomes.push("thrown down, dying");
    }
    let of = i64::from(cast.spell.number());
    if seen
        .people
        .iter()
        .any(|person| person.effects.iter().any(|effect| effect[0] == of))
    {
        outcomes.push("given");
    }
    if seen
        .events
        .iter()
        .any(|event| matches!(event, Event::Attacked { .. }))
    {
        outcomes.push("a fight");
    }
    for event in &seen.events {
        outcomes.extend(match event {
            Event::StruckBack { .. } => Some("strikes back"),
            Event::Hates { .. } => Some("hates"),
            Event::Peace { .. } => Some("peace"),
            Event::Hurt { .. } => Some("hurt"),
            Event::Saved { .. } => Some("saved"),
            Event::Logged(_) => Some("logged"),
            Event::Struck { .. }
            | Event::Reads { .. }
            | Event::Noticed { .. }
            | Event::Attacked { .. } => None,
        });
    }
    if seen.events.is_empty() {
        outcomes.push("nothing read");
    }
    if seen.people.iter().any(|person| person.waits > 0) {
        outcomes.push("waits");
    }
    for text in said {
        for ((spell, known), times) in &mut *texts {
            *times += u32::from(*spell == cast.spell && text == known);
        }
    }
    let mut left = false;
    for event in &seen.events {
        match event {
            Event::Hurt { who, .. } => {
                let one = usize::try_from(*who)
                    .ok()
                    .and_then(|who| seen.people.get(who));
                left |= one.is_some_and(|one| one.room != seen.people[0].room);
            }
            Event::Reads { text, .. } if left && HEALED.iter().any(|own| text.contains(own)) => {
                outcomes.push("healed behind one who left");
            }
            _ => {}
        }
    }
    // What `said` has is not filled in yet, and only from magic.c.
    let read = seen.events.iter().filter_map(|event| match event {
        Event::Reads { text, .. } => Some(text),
        _ => None,
    });
    for text in said.iter().chain(read) {
        for (outcome, part) in [
            ("cold", "You are frozen"),
            ("thrown down", "knocked to the ground"),
            ("poisoned", "Deadly poison"),
            ("stiff", "The poison overcomes you"),
            ("is cursed", "glows with a red aura"),
            ("is not cursed", "$p is not cursed"),
            ("glows blue", "glows blue"),
            ("turns invisible", "turns invisible"),
            ("is poisoned", "You poison it"),
            ("cannot be poisoned", "You cannot poison"),
            ("steams", "steams briefly"),
            ("poison is found", "Poisonous properties"),
            ("none is found", "You sense nothing harmful"),
            ("no instrument", "You must hold an instrument"),
            ("not an instrument", "You cannot play on"),
            ("a spell ends", "Some of the magic"),
            ("a shield ends", "The red glow"),
            ("revealed", "You are revealed"),
            ("far away", "off in the distance"),
            ("asleep", "You suddenly feel very sleepy"),
            ("paralysed", "Your limbs freeze"),
            ("not now", "cannot enjoy your music right now"),
            ("in vain", "$N fails to"),
            ("under it", "is already"),
            ("inspired", "You feel inspired"),
            ("not turned", "The gods smile down"),
            ("a bolt", "hit with a bolt"),
            ("wind nearby", "gust of wind nearby"),
            ("a god", "Some puny mortal"),
            ("shines", "flares and shines"),
            ("goes black", "everything goes black"),
            ("takes no spell", "This item will not accept"),
            ("enchanted by somebody good", "with a light aura"),
            ("enchanted by somebody evil", "with a dark aura"),
            ("enchanted", "for a brief moment"),
            ("no weapon", "You can't enchant that"),
            ("enchanted before", "already enchanted"),
            ("does too much", "already has too many effects"),
            ("hardened", "becomes stronger"),
            ("hard before", "already hard enough"),
            ("nothing to harden", "make that any harder"),
            ("informed", "You feel informed"),
            ("appears", "suddenly appears"),
            ("appears by a song", "Your song becomes solid"),
            ("a berry", "receive a special berry"),
            ("no berry", "not near any fruit"),
            ("a lantern", "creates a lantern"),
            ("indoors", "You must be outdoors"),
            ("by day", "The moon is not out"),
            ("beyond their powers", "beyond your powers"),
            ("no such kind", "technical difficulty"),
            ("carried", " carried by "),
            ("worn", " equipped by "),
            ("on a floor", " in A room"),
            ("confused", "You are very confused"),
            ("no such object", "No such object"),
            ("healed", "A warm feeling"),
            ("pain", "Pain rushes"),
            ("no pain in peace", "Your heal spell has no effect"),
            ("refreshed", "You feel refreshed"),
            ("mana", "some of your arcane powers"),
            ("too weak to help", "You cannot possibly assist"),
            ("collapsed", "You collapse from"),
            ("a feast", "a magnificent feast"),
            ("webbed", "You are encased"),
            ("not webbed", "You avoid some"),
            ("learns", " experience."),
            ("wasted", "You lost"),
            ("full", "You must go gain"),
            ("a level", "You have received enough"),
            ("or another", "  Or a(an)"),
            ("blessed", "You have been truly blessed"),
            ("holy power", "An awesome feeling"),
        ] {
            if text.contains(part) && !outcomes.contains(&outcome) {
                outcomes.push(outcome);
            }
        }
        if text.contains(" in ") && !text.contains(" in A room") {
            outcomes.push("inside");
        }
    }
    outcomes
}
