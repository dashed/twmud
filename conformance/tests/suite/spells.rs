//! What each spell does: `game::spells::working` and the C++ server, through `drive/spells.c`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::drive::{Program, numbers};
use conformance::spells::{
    At, Body, Cast, Event, Kinds, Most, On, Person, Place, Scene, Seen, Thing, UNDEAD, against,
    start,
};
use conformance::spells::{BARE, Shield};
pub(super) use conformance::spells::{SATED, in_a_field, somebody};
use conformance::world::Seeded;
use ephyra::Source;
use game::class::{Class, Classes, Levels};
use game::effects::change::Change;
use game::random::Random as _;
use game::skills::{Skill, Targets};
use game::slot::Slot;
use game::spells::gives::{self, By, Gift, Potion, Step};
use game::spells::harm::{Harm, InWater, Misses, Seen as Sight};
use game::spells::returns::ALTARS;
use game::spells::working::{self, Doing};
use game::world::code::{Code as _, Coded, ItemKind, Sector, Sex};
use game::world::flags::{
    AffectFlags, Immunities, ItemFlags, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags,
};
use game::world::number::ItemNumber;
use game::world::template::{Effect as Property, MOST_EFFECTS};
use rules::position::Position;

pub(super) mod around;
mod company;
mod copies;
mod families;
mod forms;
mod moves;

pub(super) fn rig() -> Program {
    static DRIVER: OnceLock<PathBuf> = OnceLock::new();
    start(DRIVER.get_or_init(|| driver("spells", Build::Normal)))
}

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
        file: None,
        place,
        body: match is_monster {
            true => Body::Monster,
            false => Body::Player,
        },
        is_away: rarely(g, 12),
        writes: false,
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
        immunity: against(Immunities::POISON, *g.weighted(&IMMUNITY)),
        saving_throws: [(); 5].map(|()| *g.weighted(&[(3, 0), (1, -20), (1, 20), (1, 5)])),
        hit_points,
        most: Most {
            hit_points: hit_points.max(1) + missing,
            mana: g.int(0..150),
            moves: g.int(0..150),
        },
        experience: *g.weighted(&[(2, 0), (2, 2_600), (2, 12_400), (1, 50_000_000)]),
        last_death: None,
        sex: *g.pick(&[Sex::Male, Sex::Female, Sex::Neutral]),
        sees_colors: rarely(g, 2),
        kills: false,
        flees: rarely(g, 5),
        shield: Shield::None,
        hands: BARE,
        avenged: false,
        frail: false,
        gold: 0,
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
        blows: 0,
        hunts: None,
        is_ready: false,
        falls: None,
        grown: Vec::new(),
        under: under
            .into_iter()
            .map(|(spell, change)| (spell, g.int(0..9), change))
            .collect(),
        home: 0,
        chosen: PlayerFlags::default(),
        nature: MonsterFlags::default(),
        is_lord: false,
    }
}

/// How often somebody is more or less immune against something, for [`against`].
pub(super) const IMMUNITY: [(u32, u8); 5] = [(4, 0), (1, 1), (1, 2), (1, 4), (1, 7)];

/// What charms somebody. It is an effect: of all players in the game, none is charmed by a flag of
/// their own.
pub(super) const CHARMED: (Skill, u8, Change) =
    (Skill::Charm, 5, change(0, 0, AffectFlags::CHARM.0));

pub(super) const fn change(on: i8, by: i64, flags: u64) -> Change {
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
    let reads = [
        Skill::MinorCreation,
        Skill::Knock,
        Skill::ControlWeather,
        Skill::ConjureElemental,
        Skill::MonsterSummoning,
        Skill::AnimalSummoning,
        Skill::PolymorphSelf,
    ];
    reads.contains(&spell) || spell.terms().targets.has(Targets::NAME)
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
                        on: gift.on.number(),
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
            | Doing::Moves(_)
            | Doing::Unlocks
            | Doing::ChangesTheSky
            | Doing::Raises(_)
            | Doing::Conjures
            | Doing::Summons(_)
            | Doing::Assembles
            | Doing::Mounts
            | Doing::Polymorphs
            | Doing::BecomesATree
            | Doing::Copies
            | Doing::BringsBack
            | Doing::Enforests
            | Doing::CallsFire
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
/// one time in eight. In this spell some kinds are more likely than others. For who opens locks the
/// first one lies in reach, and is what they mean most of the time (`words`).
fn things(g: &mut Source, people: usize, spell: Skill) -> Vec<Thing> {
    let likely: &[ItemKind] = match spell {
        Skill::EnchantWeapon => &[ItemKind::Weapon],
        Skill::HardenWeapon => &[ItemKind::FireWeapon],
        Skill::Poison | Skill::RemovePoison | Skill::DetectPoison => {
            &[ItemKind::Food, ItemKind::DrinkContainer]
        }
        Skill::Knock => &[ItemKind::Container],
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
            0 if spell == Skill::Knock => *g.pick(&[At::Carried(0), At::OnTheFloor(Place::Here)]),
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
    match spell {
        Skill::ControlWeather => return around::weather(g),
        Skill::ConjureElemental | Skill::MonsterSummoning | Skill::AnimalSummoning => {
            return company::words(g, spell);
        }
        Skill::PolymorphSelf => return forms::words(g).to_owned(),
        Skill::Knock if rarely(g, 2) => return around::door(g),
        _ => {}
    }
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
        false if spell == Skill::Knock => all.find(things[0].number),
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

/// Somebody casts one of these spells, or something that they use does.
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
        // Whoever casts this one has found somebody, or `do_cast` casts nothing: the server ends if it
        // summons nobody.
        _ if spell != Skill::Summon && rarely(g, 6) => None,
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
        rooms: Vec::new(),
        without: None,
        doors: Vec::new(),
        sky: g.int(0..4),
        sun: g.int(0..4),
        is_dark: rarely(g, 8),
        snows: rarely(g, 2),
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
            // See `around`.
            | Doing::Unlocks
            | Doing::ChangesTheSky
            | Doing::Enforests
            | Doing::CallsFire
            | Doing::OnlyForThings,
        )
        | None => Vec::new(),
        Some(Doing::Moves(_)) => moves::texts(spell),
        Some(Doing::Copies) => copies::TEXTS.to_vec(),
        Some(
            Doing::Raises(_)
            | Doing::BringsBack
            | Doing::Conjures
            | Doing::Summons(_)
            | Doing::Assembles
            | Doing::Mounts,
        ) => company::texts(spell),
        Some(Doing::Polymorphs | Doing::BecomesATree) => forms::TEXTS.to_vec(),
    }
}

pub(super) fn read_in(steps: &'static [Step], texts: &mut Vec<&'static str>) {
    for step in steps {
        match step {
            Step::Tell(_, text)
            | Step::Print(_, text)
            | Step::Show(_, text)
            | Step::Feels(_, text)
            | Step::Around { text, .. }
            | Step::Between { text, .. }
            | Step::TellsTheEnemy(text)
            | Step::Counts { text, .. } => {
                texts.push(text);
            }
            Step::Becomes(guise) => texts.extend(guise.reads),
            Step::Needs(needs) => texts.extend(needs.0.iter().map(|(_, text)| *text)),
            Step::Bursts(burst) => {
                texts.push(burst.near);
                texts.extend(burst.recoils);
            }
            Step::Disarms { seen, mine, theirs } => texts.extend([seen, mine, theirs]),
            Step::When(..)
            | Step::TakesMana { .. }
            | Step::Heals { .. }
            | Step::Blesses { .. }
            | Step::PaysByLevel(_)
            | Step::Also(_)
            | Step::CallsAPhantasm
            | Step::Stop(..)
            | Step::Either(..)
            | Step::All(_)
            | Step::Hurts(_)
            | Step::Strikes { .. }
            | Step::Releases
            | Step::Waits(..)
            | Step::Gift(_)
            | Step::Attacks(_)
            | Step::Shows { .. }
            | Step::Pays(_)
            // What is read has a name in it, so whoever compares it asks for how it begins.
            | Step::Names(..)
            | Step::Free(..)
            | Step::Paralyses(_)
            | Step::Drops
            | Step::Sits(_)
            | Step::FallsAsleep
            | Step::Peace
            | Step::Hates
            | Step::StrikesBack
            | Step::Poison
            | Step::Flees
            | Step::Calms
            | Step::Charms(_)
            | Step::Purify
            | Step::Sets(..)
            | Step::Clears(..)
            | Step::Rests
            | Step::TakesOff(_)
            | Step::Tires(_)
            | Step::Drains(_)
            | Step::Faces(_)
            | Step::Provokes(_)
            | Step::Paces(..)
            | Step::StopsFighting(_)
            | Step::Holds
            | Step::LetsGo
            | Step::Relieves
            | Step::RelievesAll(_)
            | Step::Diverts
            | Step::Stabs { .. } => (),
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

/// A strong gust throws down everybody around, by the function that a wind storm uses: whoever has
/// hit points sits, and whoever is dying stays as they lay.
#[test]
fn a_gust_lifts_nobody() {
    let with = |hit_points| Person {
        saving_throws: [20; 5],
        hit_points,
        ..somebody().into_monster()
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

/// Whether a weapon hardens depends on a throw and a little on the level of a ranger: around each
/// level that counts, with each throw that could decide it.
/// The families have a temple without an altar, and a story one with it. Here is what each altar is for.
#[test]
fn the_gods_have_the_same_altars() {
    let there = numbers(&rig().ask("altars"));
    let here = ALTARS.map(|(room, most)| [room.0, most.into()]);
    assert_eq!(here.concat(), there);
}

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
        assert_eq!(
            (seen.built.len(), seen.drawn),
            (0, 0),
            "{spell:?}: {said:?}"
        );
    }
}

/// The server asked where they go when they were nowhere, and that is room 0.
#[test]
fn whoever_walks_to_themselves_stays_where_they_are() {
    let mut server = rig();
    let cast = Cast {
        spell: Skill::NatureWalk,
        level: 28,
        source: working::Source::Spell,
        on: Some(On::Person(0)),
        seed: 7,
    };
    let (seen, _) = in_a_field(vec![somebody(); 2]).server(&mut server, &cast);
    assert_eq!(seen.people[0].room, Some(Place::Here.room().0));
    let arrives = |event: &Event| match event {
        Event::Reads { who: 1, text } => text.ends_with("suddenly appears!\n\r"),
        _ => false,
    };
    assert!(seen.events.iter().any(arrives), "{:?}", seen.events);
}

/// `identify` says the same of every kind of thing that the game has. `appraise` gives
/// the same estimates with the same draws, and leaves whoever asks waiting as long.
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

    // What they can discover without the spell. The thief alone reads all of it.
    // Others read estimates, some of the spells, or nothing about the item at all.
    let items = [
        (3050, "scroll"),
        (17, "potion"),
        (400, "wand"),
        (107, "symbol"),
        (3022, "sword"),
        (55, "bow"),
        (57, "arrow"),
        (1, "helmet"),
        (21, "spell"),
    ];
    let scenes = move |g: &mut Source| {
        let (number, name) = *g.pick(&items);
        let mut me = somebody();
        let classes: &[Class] = match g.int(0..5) {
            0 => &[Class::Thief],
            1 => &[Class::Cleric],
            2 => &[Class::Thief, Class::Ranger, Class::Mage, Class::Druid],
            3 => &[Class::Mage, Class::Warrior, Class::Ranger],
            _ => &[Class::Paladin, Class::Mage],
        };
        for class in classes {
            me.is_also(*class, 60);
        }
        me.abilities[2] = *g.pick(&[4, 17, 18, 24]);
        me.knows.push((Skill::Appraise, *g.pick(&[1, 50, 90, 100])));
        if rarely(g, 9) {
            me.mana = 9;
        }
        let mut scene = in_a_field(vec![me]);
        let at = if g.bool() {
            At::Carried(0)
        } else {
            At::OnTheFloor(Place::Here)
        };
        let mut item = Thing::new(at, ItemNumber(number));
        // Some have had their numbers changed, including a wand with no spell.
        if g.bool() {
            item.values = [41, 20, 33, *g.pick(&[0, 98])];
        }
        scene.things = vec![item];
        (scene, format!("appraise {name}"), g.int(0..u64::MAX))
    };
    let answered = |seen: &Seen, part: &str| {
        seen.events
            .iter()
            .any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains(part)))
    };
    let outcomes = [
        "informed",
        "mental strength",
        "Unknown",
        "Rent cost",
        "Damage Dice",
        "Item is:",
    ];
    crate::reaches(&outcomes, 600, scenes, |(scene, line, seed)| {
        let (seen, _) = scene.server_reads(&mut server, &line, seed);
        assert!(
            scene.ours_reads(&line, seed) == seen,
            "appraisal of {line}, seed {seed}"
        );
        let me = &scene.people[0];
        let thief = me.classes.set.has(Class::Thief) && me.classes.is_pure();
        for part in outcomes {
            let intended = match part {
                "informed" => thief,
                "mental strength" => true,
                _ => !thief,
            };
            crate::cover(intended && answered(&seen, part), part);
        }
    });

    // In a pair of estimates the server on Linux draws the second one first.
    // The second sword also checks the upper end of a printed estimate.
    let mut me = somebody();
    me.is_also(Class::Warrior, 60);
    me.abilities[2] = 17;
    me.knows.push((Skill::Appraise, 50));
    let mut scene = in_a_field(vec![me]);
    let mut sword = Thing::new(At::Carried(0), ItemNumber(3022));
    sword.flags = ItemFlags::default();
    scene.things = vec![sword];
    for (number, seed, dice) in [(20, 0, "'30D20'"), (1_500_000_000, 5, "'2147483647D60'")] {
        scene.things[0].values = [0, number, 40, 8];
        let line = "appraise sword";
        let (seen, _) = scene.server_reads(&mut server, line, seed);
        assert!(answered(&seen, dice), "appraisal {seed}");
        assert!(scene.ours_reads(line, seed) == seen, "appraisal {seed}");
    }

    // Two of the same name, one carried and one on the floor. Neither is the second
    // of its list. The one in the hand is tried first and refused by class.
    let mut me = somebody();
    me.is_also(Class::Mage, 1);
    me.knows.push((Skill::Appraise, 80));
    let mut scene = in_a_field(vec![me]);
    let mut carried = Thing::new(At::Carried(0), ItemNumber(3022));
    // The pure item names a mage. Appraisal reads that as a refusal.
    carried.flags = ItemFlags::PURE_CLASS.with(ItemFlags::ANTI_MAGE);
    let mut floor = Thing::new(At::OnTheFloor(Place::Here), ItemNumber(3022));
    floor.flags = ItemFlags::default();
    let mut wand = Thing::new(At::Carried(0), ItemNumber(400));
    wand.flags = ItemFlags::default();
    scene.things = vec![carried, floor, wand];
    for (word, answer) in [
        ("sword", "haven't a clue"),
        ("wand", "too puny"),
        ("2.sword", "what is it"),
        ("the sword", "what is it"),
        ("sword now", "what is it"),
        ("", "what is it"),
    ] {
        let line = format!("appraise {word}");
        let (seen, _) = scene.server_reads(&mut server, &line, 0);
        assert!(answered(&seen, answer), "{line}");
        let found = matches!(word, "sword" | "wand");
        assert_eq!(answered(&seen, "too puny"), word == "wand", "{line}");
        assert_eq!(answered(&seen, "haven't a clue"), found, "{line}");
        assert_eq!(seen.people[0].waits, if found { 120 } else { 0 }, "{line}");
        assert_eq!(
            seen.people[0].mana,
            i64::from(scene.people[0].mana),
            "{line}"
        );
        assert!(scene.ours_reads(&line, 0) == seen, "{line}");
    }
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

/// Nobody has a flag by hand that an effect gives them as well. The server forgets that a skill gave it
/// when such an effect ends, and `game` does not (compat/README.md).
pub(super) fn gives_each_flag_once(people: &mut [Person]) {
    for person in people {
        for (_, _, Change { on, flags, .. }) in &person.under {
            let flags = flags.cast_unsigned();
            match on {
                49 => person.more = person.more.without(MoreAffectFlags(flags)),
                _ => person.affected = person.affected.without(AffectFlags(flags)),
            }
        }
    }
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

/// Every breath both in air and under water. The second to arrive escapes, the first
/// stays, the sleeper is hit without a chance to flee, and nobody next door runs.
fn breaths() {
    use game::world::flags::MoreAffectFlags as Flag;
    use game::world::number::MonsterNumber;

    let mut server = rig();
    let mut one = somebody();
    one.is_also(Class::Warrior, 5);
    let mut stays = one.clone().into_monster();
    stays.saving_throws = [50; 5];
    let leaves = Person {
        flees: true,
        ..one.clone()
    };
    let asleep = Person {
        position: Position::Sleeping,
        ..stays.clone()
    };
    let god = Person {
        is_god: true,
        ..one.clone()
    };
    let near = Person {
        place: Place::Near,
        ..one.clone()
    };
    let mut scene = in_a_field(vec![one, stays, leaves, asleep, god, near]);
    let reached = |seen: &Seen, spell: i64| {
        let fled: Vec<_> = seen
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Flees { who } => Some(*who),
                _ => None,
            })
            .collect();
        if spell == 0 {
            assert!(fled.is_empty());
            assert!(!seen.events.iter().any(|e| matches!(e, Event::Hurt { .. })));
            return;
        }
        assert_eq!(fled, [2, 1]);
        assert_eq!(seen.people[2].room, seen.people[5].room);
        for who in [1, 3] {
            assert!(seen.events.contains(&Event::Noticed {
                who,
                caster: 0,
                spell
            }));
        }
        assert!(
            !seen
                .events
                .iter()
                .any(|e| matches!(e, Event::Hurt { who: 2 | 4 | 5, .. }))
        );
    };
    let fire = Flag::FIRE_BREATH;
    for sector in [Sector::Field, Sector::Underwater] {
        scene.sector = sector;
        for (flag, line, mana, cost, spell) in [
            (Flag::POISONGAS_BREATH, "breath poisongas", 10, 10, 34),
            (Flag::FROST_BREATH, "breath frost", 80, 20, 493),
            (Flag::LIGHTNING_BREATH, "breath lightning", 30, 30, 495),
            (Flag::ACID_BREATH, "breath acid", 40, 40, 494),
            (fire, "breath the FiRe now", 50, 50, 491),
            (fire, "breath fire", 49, 40, 494),
            (fire, "breath fire", 19, 10, 34),
            (fire, "breath fire", 9, 0, 0),
            (fire, "breath frost", 80, 0, 0),
            (fire, "breath fir", 80, 0, 0),
            (Flag::default(), "breath", 80, 0, 0),
        ] {
            let caster = &mut scene.people[0];
            caster.more = flag;
            caster.mana = mana;
            caster.is_also(Class::Warrior, 40);
            let (seen, _) = scene.server_reads(&mut server, line, 47);
            assert_eq!(scene.ours_reads(line, 47), seen, "{line} with {mana}");
            assert_eq!(seen.people[0].mana, i64::from(mana) - cost);
            assert_eq!(
                seen.people[0].waits,
                if cost > 0 || mana == 9 { 24 } else { 0 }
            );
            reached(&seen, spell);
        }
    }

    scene.sector = Sector::Field;
    for (level, spell) in [(9, 34), (10, 493), (20, 495), (30, 494), (40, 491)] {
        let mut dragon = somebody();
        dragon.race = 24;
        dragon.is_also(Class::Warrior, level);
        scene.people[0] = dragon.clone();
        let line = "breath invalid";
        let (seen, _) = scene.server_reads(&mut server, line, 53);
        assert_eq!(
            scene.ours_reads(line, 53),
            seen,
            "a dragon of level {level}"
        );
        reached(&seen, spell);

        dragon.fights = Some(1);
        scene.people[0] = dragon.into_monster();
        let kind = MonsterNumber(145);
        let turn = scene.server_turns(&mut server, kind, 53);
        assert!(turn.1);
        reached(&turn.0, spell);
        assert_eq!(
            scene.ours_turns(kind, 53),
            Some(turn),
            "a monster of level {level}"
        );
    }

    scene.people[0] = Person {
        more: fire,
        under: vec![CHARMED],
        ..somebody()
    };
    scene.people[0].is_also(Class::Warrior, 40);
    for flags in [RoomFlags::PEACEFUL, RoomFlags::default()] {
        scene.flags = flags;
        let line = "breath fire";
        let (seen, _) = scene.server_reads(&mut server, line, 2);
        assert_eq!(scene.ours_reads(line, 2), seen);
        assert_eq!((seen.people[0].mana, seen.people[0].waits), (100, 0));
        reached(&seen, 0);
    }
}

/// What somebody reads who is healed as one of a group.
const HEALED: [&str; 3] = [
    "You feel a little better.",
    "A warm feeling fills your body.",
    "a magnificent feast",
];

/// What has come of it.
fn noted(seen: &Seen, said: &[String], cast: &Cast) -> Vec<&'static str> {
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
    // A group is given what one of them would be.
    let gives = match working::doing(cast.spell) {
        Some(Doing::ForTheGroup(one)) => one,
        _ => cast.spell,
    };
    let of = [cast.spell, gives].map(|spell| i64::from(spell.number()));
    if seen
        .people
        .iter()
        .any(|person| person.effects.iter().any(|effect| of.contains(&effect[0])))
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
            Event::Flees { .. } => Some("flees"),
            // See `company` and `suggesting`.
            Event::Says(_) | Event::Kept { .. } | Event::Obeys { .. } => None,
            // See `moves`.
            Event::Looks { .. } | Event::Trapped { .. } | Event::Struck { .. } => None,
            // See doorbash.
            Event::Pushed { .. } => None,
            Event::Reads { .. } | Event::Noticed { .. } => None,
            Event::Aura { .. } => None,
            Event::Attacked { .. } | Event::Handled { .. } | Event::Shown { .. } => None,
            // See `afar`.
            Event::Reaches { .. } => None,
        });
    }
    outcomes.extend(moves::noted(seen, said));
    outcomes.extend(around::noted(seen));
    if seen.events.is_empty() {
        outcomes.push("nothing read");
    }
    if seen.people.iter().any(|person| person.waits > 0) {
        outcomes.push("waits");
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
            ("peace of mind", "You feel much more calm"),
            ("charmed", "charmed to pieces"),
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

fn gifts_in(steps: &'static [Step], all: &mut Vec<&'static Gift>) {
    for step in steps {
        if let Step::Gift(gift) = step {
            all.push(gift);
        }
        for steps in step.inside() {
            gifts_in(steps, all);
        }
    }
}

/// Every gift of every spell at every level that there is. The server keeps the hours in a
/// `short`, and what has none left and takes no mana would be over before it began.
#[test]
fn every_gift_can_be_kept() {
    for (spell, gives) in Skill::ALL
        .iter()
        .filter_map(|spell| Some((spell, gives::of(*spell)?)))
    {
        let mut all = Vec::new();
        gifts_in(gives.steps, &mut all);
        for level in 1..=u8::MAX.into() {
            for gift in &all {
                let hours = (gift.hours)(level);
                let least = i32::from(gift.mana == 0);
                let is_kept = (least..=i16::MAX.into()).contains(&hours);
                assert!(is_kept, "{spell:?} of level {level}: {hours} hours");
                // That none of these is too big for its number is what is asked here.
                let _: [i32; 2] = match gift.by {
                    By::Level(by) | By::ActorLevel(by) => [by(level); 2],
                    By::Class { pure, others } => [pure(level), others(level)],
                    By::Fighter { fighters, others } => [fighters(level), others(level)],
                };
            }
            if let Potion::Lasts(hours) = gives.potion {
                let hours = hours(level);
                let is_kept = (0..=i16::MAX.into()).contains(&hours);
                assert!(
                    is_kept,
                    "a potion of {spell:?} of level {level}: {hours} hours"
                );
            }
        }
    }
}
