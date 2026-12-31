//! Whatever happens to a character, in any order: `game::effects` and the C++ server
//! (`drive/effects.c`) agree after each step on every number and flag, on the list of effects with
//! the pulse in which each counts down, on the mana that they cost, and on what the player reads.

use std::collections::BTreeSet;

use conformance::effects::rust::{CHARMS, Cast, DECIDE, Rust, Step, Throws, Worn};
use conformance::effects::{Listed, Server, State, counted};
use ephyra::Source;
use game::effects::change::{Change, Flags, On};
use game::effects::lasting::Joining;
use game::effects::race;
use game::world::flags::{AffectFlags, Immunities, MoreAffectFlags};
use game::world::template::Immunity;

use super::steps::program;
use crate::{cover, reaches};

/// What has to happen in some of the histories.
const OUTCOMES: [&str; 23] = [
    "a flag has two givers and one goes",
    "a flag is held down",
    "a save brings a flag back",
    "the race's flag stays away after a save",
    "a flag by hand is lost there",
    "one is over",
    "one was paid for",
    "nobody pays",
    "extra arms let go of something",
    "a charm is over",
    "resisted",
    "dispelled",
    "joined",
    "stunned",
    "slapped",
    "woken by a fight",
    "kept by a login",
    "18 and more",
    "stronger than the race can be",
    DECIDE[0],
    DECIDE[1],
    DECIDE[2],
    DECIDE[3],
];

/// Races that give flags, and a human.
const RACES: [i16; 14] = [0, 1, 2, 6, 7, 8, 10, 33, 36, 54, 55, 56, 57, 58];

/// The spells and skills that something looks for by number, two that nothing does, and one
/// without a number.
const SPELLS: [i16; 22] = [
    29, 166, 80, 45, 38, 36, 81, 1, 3, 4, 59, 33, 7, 214, 222, 69, 163, 51, 140, 176, 97, 0,
];

/// The flags of the first word that something looks at.
const FIRST: [AffectFlags; 11] = [
    AffectFlags::INVISIBLE,
    AffectFlags::HIDE,
    AffectFlags::SNEAK,
    AffectFlags::BERSERK,
    AffectFlags::SLEEP,
    AffectFlags::PARALYSIS,
    AffectFlags::CHARM,
    AffectFlags::GROUP,
    AffectFlags::FLYING,
    AffectFlags::SANCTUARY,
    AffectFlags::FIRESHIELD,
];

fn second() -> MoreAffectFlags {
    MoreAffectFlags::HASTE
        .with(MoreAffectFlags::ELECSHIELD)
        .with(MoreAffectFlags::POISONSHIELD)
        .with(MoreAffectFlags::ENERGYSHIELD)
        .with(MoreAffectFlags::COLDSHIELD)
        .with(MoreAffectFlags::ACIDSHIELD)
}

/// A flag of the first word, mostly one that something looks at.
fn first_flag(g: &mut Source) -> u64 {
    match g.bool_with(0.8) {
        true => g.pick(&FIRST).0,
        false => 1 << g.int(0..64u32),
    }
}

fn second_flag(g: &mut Source) -> u64 {
    let known: Vec<u64> = (0..64)
        .map(|bit| 1 << bit)
        .filter(|bit| second().0 & bit != 0)
        .collect();
    match g.bool_with(0.8) {
        true => *g.pick(&known),
        false => 1 << g.int(0..64u32),
    }
}

/// What an effect or an item changes.
fn change(g: &mut Source) -> Change {
    if g.bool_with(0.05) {
        // Enough to be stronger than 18, where each step has a percent.
        return Change {
            on: 1,
            by: g.int(4..=20i64),
            flags: 0,
        };
    }
    let on = match g.bool_with(0.5) {
        // Flags, in all the ways there are.
        true => *g.pick(&[0, 26, 27, 28, 29, 48, 49]),
        false => g.int(0..=80i8),
    };
    let by = match On::of(on) {
        On::Affected => first_flag(g) as i64,
        On::More => second_flag(g) as i64,
        // The last is that to charm.
        On::Resistant | On::Immune | On::Susceptible => 1 << g.pick(&[0, 1, 2, 3, 11]),
        _ => g.int(-3..=3i64),
    };
    let flags = match On::of(on) {
        On::FlagsOfMore => second_flag(g) as i64,
        _ if g.bool() => first_flag(g) as i64,
        _ => 0,
    };
    Change { on, by, flags }
}

/// To charm, or to all but the first: a number below 0 is that as a set of flags.
fn susceptible(to_all: bool) -> Change {
    let by = match to_all {
        true => -2,
        false => i64::from(Immunities::CHARM.0),
    };
    let on = 27;
    assert!(matches!(On::of(on), On::Susceptible));
    Change { on, by, flags: 0 }
}

fn charms(change: Change) -> bool {
    AffectFlags(change.flags as u64).has(AffectFlags::CHARM)
}

fn cast(g: &mut Source) -> Cast {
    let mana = if g.bool_with(0.3) { g.int(1..=60) } else { 0 };
    let change = change(g);
    Cast {
        of: match charms(change) {
            true => *g.pick(&CHARMS),
            false => *g.pick(&SPELLS),
        },
        left: g.int(0..=3),
        change,
        mana,
        bonus: g.int(0..=3),
        by_the_other: g.bool_with(0.8),
        form: mana > 0 && g.bool_with(0.2),
    }
}

fn worn(g: &mut Source) -> Worn {
    Worn {
        // No weapon: a monster gets the strength that it needs, and `armed` is for that.
        kind: *g.pick(&[9, 9, 11, 1]),
        value: g.int(-2..=12),
        changes: (0..g.int(1..=3u8))
            .map(|_| change(g))
            .map(|change| (change.on, change.by))
            .collect(),
    }
}

/// The spell that sends to sleep.
const SLEEP: i16 = 38;
/// The skill that gives extra arms, and the places of what they hold: `do_limb`.
const ARMS: i16 = 176;
const IN_ARMS: [usize; 4] = [0, 11, 16, 17];

/// Good, bad or anything in between.
fn luck(g: &mut Source) -> u8 {
    match g.bool() {
        true => *g.pick(&[0, 99]),
        false => g.int(0..=99),
    }
}

/// A step. Places in the list and on the body are any numbers: see [`fitting`].
fn step(g: &mut Source, is_monster: bool) -> Step {
    match g.int(0..if is_monster { 34u8 } else { 40 }) {
        0..6 => Step::Begin(cast(g)),
        6..12 => Step::Wear(g.int(0..=18), worn(g)),
        12..18 => Step::Pulses(*g.pick(&[1, 12, 150, 299, 299, 598])),
        18 | 19 => Step::End(g.int(0..6)),
        20 => Step::EndAllOf(*g.pick(&SPELLS)),
        21 => {
            let joining = Joining {
                half_the_time: g.bool(),
                half_the_strength: g.bool(),
            };
            Step::Join(joining, cast(g))
        }
        22 => Step::Stun(51),
        23 if g.bool_with(0.2) => Step::Free,
        23 => Step::Charm(*g.pick(&CHARMS)),
        24 | 25 => Step::Attack,
        26 => Step::Peace,
        27 => Step::Fog,
        28 => Step::Dispel(*g.pick(&[5, 50])),
        29 | 30 => {
            let two = (first_flag(g), if g.bool() { second_flag(g) } else { 0 });
            match g.bool_with(0.7) {
                true => Step::On(two.0, two.1),
                false => Step::Off(two.0, two.1),
            }
        }
        31 => Step::Mana(g.int(0..=200)),
        32 => Step::Away(g.bool()),
        33 => match g.bool_with(0.9) {
            true => Step::Luck(luck(g)),
            false => Step::EndAll,
        },
        34 | 35 => Step::Save,
        36 | 37 => Step::Shape,
        _ => Step::Login,
    }
}

/// Mostly one step, and sometimes a few that belong together, for by themselves they hardly ever
/// meet.
fn scene(g: &mut Source, start: &Step) -> Vec<Step> {
    match (g.int(0..60u8), start) {
        // What somebody does by hand, a spell does too, and is over.
        (0, _) => {
            let flag = g.pick(&FIRST[..6]).0;
            let change = Change {
                flags: flag as i64,
                ..Change::default()
            };
            let same = Cast { change, ..cast(g) };
            vec![Step::On(flag, 0), Step::Begin(same), Step::End(0)]
        }
        (1, Step::Player(race)) => {
            let Flags { affected, more, .. } = race::flags(*race);
            vec![Step::Off(affected.0, more.0), Step::Save]
        }
        // One who charms and has mana for some hours, or for none.
        (2 | 3, _) => vec![
            Step::Mana(g.int(0..=12)),
            Step::Charm(*g.pick(&CHARMS)),
            Step::Pulses(598),
        ],
        // The same with somebody who cannot shake it off.
        (9, _) => {
            let open = Step::Begin(Cast {
                left: 3,
                change: susceptible(g.bool()),
                mana: 0,
                form: false,
                ..cast(g)
            });
            let charm = Step::Charm(*g.pick(&CHARMS));
            vec![open, Step::Mana(0), charm, Step::Pulses(598)]
        }
        (4, _) => vec![Step::Stun(51), Step::Stun(51)],
        (5, _) => vec![Step::Luck(luck(g)), Step::Dispel(5)],
        // A spell that helps against spells, and a newer one that harms there. That one is asked for
        // first: once it is gone, the other one may be safe.
        (6, _) => {
            let mut counts = |of: &[i16], by| {
                let change = Change {
                    on: 24,
                    by,
                    flags: 0,
                };
                let of = *g.pick(of);
                Step::Begin(Cast {
                    of,
                    change,
                    mana: 0,
                    form: false,
                    ..cast(g)
                })
            };
            let (helps, harms) = (counts(&[1, 3], -5), counts(&[4, 36], 10));
            let luck = Step::Luck(g.int(0..=99));
            vec![helps, harms, luck, Step::Dispel(5)]
        }
        // Somebody weak, who is stunned for some rounds. Whoever is as strong as the one who stuns
        // them is free after one, and no throw is asked for.
        (7 | 8, _) => {
            let mut weaker = |on: i8| {
                let change = Change {
                    on,
                    by: g.int(-12..=-3),
                    flags: 0,
                };
                Step::Begin(Cast {
                    change,
                    mana: 0,
                    form: false,
                    ..cast(g)
                })
            };
            let (strength, dexterity) = (weaker(1), weaker(2));
            let luck = Step::Luck(g.int(0..=99));
            vec![strength, dexterity, Step::Stun(51), luck, Step::Pulses(36)]
        }
        // Asleep by a spell, and in a fight that is a new one.
        (10 | 11, _) => {
            let asleep = Step::Begin(Cast {
                of: SLEEP,
                change: Change {
                    flags: AffectFlags::SLEEP.0 as i64,
                    ..change(g)
                },
                mana: 0,
                form: false,
                ..cast(g)
            });
            vec![Step::Peace, asleep, Step::Attack]
        }
        // Extra arms, for which nobody has mana when the hour is over: what they hold falls.
        (12, _) => {
            let arms = Step::Begin(Cast {
                of: ARMS,
                change: Change::default(),
                mana: g.int(1..=60),
                by_the_other: true,
                form: true,
                ..cast(g)
            });
            let holds = Step::Wear(*g.pick(&IN_ARMS), worn(g));
            vec![
                arms,
                holds,
                Step::Mana(0),
                Step::Pulses(299),
                Step::Pulses(299),
            ]
        }
        _ => vec![step(g, matches!(start, Step::Monster(_)))],
    }
}

/// The step if it can be done: an item is taken off where one is worn already, and the number of an
/// effect goes round.
///
/// When an effect ends, the C++ server forgets that somebody had set its flag by hand, too. What
/// ends effects and then looks for flags finds nothing then, and says nothing. So neither is done
/// to somebody with such a flag: `tables::what_a_skill_set_stays` shows what comes of it.
fn fitting(step: Step, now: &Rust) -> Option<Step> {
    let count = now.effects().list().len();
    match step {
        Step::Wear(place, _) if now.is_worn(place) => Some(Step::Take(place)),
        Step::End(_) if count == 0 => None,
        Step::End(place) => Some(Step::End(place % count)),
        Step::Join(joining, mut new) => {
            // With one that is there, mostly.
            if let Some((_, other)) = now.effects().list().first() {
                (new.of, new.change.on) = (other.of, other.change.on);
                let of_more = matches!(On::of(new.change.on), On::FlagsOfMore);
                if of_more || charms(new.change) {
                    new.change.flags = other.change.flags;
                }
            }
            Some(Step::Join(joining, new))
        }
        Step::Attack | Step::Fog | Step::Dispel(_) | Step::Pulses(_) => {
            let given = Flags::default().with_all(&now.effects().changes(&[]));
            let alone = given.without(now.by_hand()) == given;
            alone.then_some(step)
        }
        step => Some(step),
    }
}

/// What the player reads of others, or when light and darkness meet: that is not from here.
fn is_from_elsewhere(line: &str) -> bool {
    ["follow", "fog envelops the area", "Some magic fades away"]
        .iter()
        .any(|part| line.contains(part))
}

/// Does one step in both and compares them. The C++ server loses a flag that was set by hand when
/// something else goes that gave it too. This gives it back there, and says so.
fn both(server: &mut Server, rust: &mut Rust, step: &Step) -> bool {
    let before = rust.changes();
    let mut theirs = State::default();
    let (mut text, mut log) = (String::new(), Vec::new());
    for request in step.to_string().lines() {
        theirs = server.ask(request);
        text += &theirs.text;
        log.append(&mut theirs.log);
    }
    rust.take(step, &theirs);

    let of_effects = text
        .split_inclusive("\n\r")
        .filter(|line| !is_from_elsewhere(line));
    let (read, mana, effects) = rust.listing();
    assert_eq!(read, of_effects.collect::<String>(), "read");
    assert_eq!(rust.log(), log, "logged");
    assert_eq!((mana, effects), (theirs.mana, theirs.effects.clone()));
    let numbers = (theirs.as_numbers(), theirs.skills.clone());
    assert_eq!(rust.numbers(), numbers, "after {step:?}");
    assert_eq!(counted(&rust.abilities()), theirs.counted, "as they count");

    let (ours, theirs) = (rust.flags(), theirs.as_flags());
    if ours == theirs {
        return false;
    }
    let lost = ours.without(theirs);
    assert_eq!(theirs.with(lost), ours, "more flags there");
    assert_eq!(
        lost.without(rust.given()),
        lost,
        "something still gives them"
    );
    let left = rust.changes();
    let gone = before.into_iter().filter(|change| !left.contains(change));
    let gave = gone.map(Change::flags).fold(Flags::default(), Flags::with);
    assert_eq!(
        lost.without(gave),
        Flags::default(),
        "nothing took them away"
    );
    // Only the flags, also that of a charm: they follow the other one still.
    server.ask(&format!("set on {}", lost.affected.0 as i64));
    let again = server.ask(&format!("set on2 {}", lost.more.0 as i64));
    assert_eq!(again.as_flags(), ours);
    true
}

/// The character of the C++ server, and the same one in Rust, whom nothing has changed yet.
fn begin() -> (Server, Rust) {
    let (server, new) = begin_often();
    (server, new())
}

/// The same, with a new one in Rust each time.
fn begin_often() -> (Server, impl Fn() -> Rust) {
    let mut server = Server::new(program());
    let own = server.ask("player 0").as_numbers();
    for request in Step::Player(0).to_string().lines() {
        server.ask(request);
    }
    let throws = Throws::read(&server.lines("throws"));
    (server, move || Rust::new(own, throws.clone()))
}

/// The server draws once less for whoever is susceptible to charm, which is not at all, and more
/// often for whoever resists it, too. So luck does not help the first: only whoever charmed them
/// can let them go.
#[test]
fn nobody_susceptible_shakes_off_a_charm() {
    let (mut server, new) = begin_often();
    let to_charm = i64::from(Immunities::CHARM.0);
    let but = |on| Change {
        on,
        by: to_charm,
        flags: 0,
    };
    let (resistant, immune) = (but(26), but(28));
    let cases = [
        (vec![], false),
        (vec![susceptible(false)], true),
        (vec![susceptible(true)], true),
        (vec![susceptible(false), resistant], false),
        (vec![susceptible(false), immune], false),
    ];
    for (changes, stays) in cases {
        for drawn in [0, 99] {
            let mut rust = new();
            both(&mut server, &mut rust, &Step::Player(0));
            both(&mut server, &mut rust, &Step::Luck(drawn));
            for change in &changes {
                let cast = Cast {
                    of: 1,
                    left: 100,
                    change: *change,
                    mana: 0,
                    bonus: 0,
                    by_the_other: true,
                    form: false,
                };
                both(&mut server, &mut rust, &Step::Begin(cast));
            }
            both(&mut server, &mut rust, &Step::Mana(0));
            both(&mut server, &mut rust, &Step::Charm(130));
            both(&mut server, &mut rust, &Step::Pulses(1800));
            let charmed = rust.flags().affected.has(AffectFlags::CHARM);
            assert_eq!(charmed, stays || drawn == 99, "{changes:?}, {drawn}");
        }
    }
}

/// The spells and skills of which the server makes effects: what `MakeAffect`, `MakeCharmed`,
/// `stun_opponent` and `affect_to_char` are called with in its source.
const MADE: [i16; 79] = [
    1, 3, 4, 7, 17, 19, 29, 33, 36, 38, 39, 44, 51, 54, 56, 59, 62, 64, 68, 69, 73, 76, 79, 80, 81,
    84, 86, 92, 93, 94, 96, 102, 105, 106, 107, 108, 121, 125, 130, 131, 133, 136, 139, 140, 141,
    142, 143, 154, 158, 163, 164, 165, 166, 172, 176, 190, 201, 202, 204, 205, 212, 213, 214, 222,
    223, 224, 225, 226, 227, 231, 329, 330, 336, 346, 361, 362, 363, 364, 365,
];

/// Whoever is under an effect that the game makes reads a sentence at its end. No number makes
/// them read the name of the spell, or that they should report it: that is for the log.
#[test]
fn what_wears_off_is_said_in_words() {
    let (mut server, mut rust) = begin();
    both(&mut server, &mut rust, &Step::Player(0));
    let mut said = 0;
    for of in 1..490 {
        let cast = Step::Begin(Cast {
            of,
            left: 0,
            change: Change::default(),
            mana: 0,
            bonus: 0,
            by_the_other: false,
            form: false,
        });
        both(&mut server, &mut rust, &cast);
        both(&mut server, &mut rust, &Step::Pulses(300));
        let (text, _, left) = rust.listing();
        assert_eq!(left, [], "{of}");
        let is_name = text.starts_with(|c: char| c == '!' || c.is_ascii_digit());
        assert!(!is_name && !text.contains("report"), "{of}: {text:?}");
        assert_eq!(text.is_empty(), !rust.log().is_empty(), "{of}");
        assert!(
            !text.is_empty() || !MADE.contains(&of),
            "{of} has no sentence"
        );
        said += usize::from(!text.is_empty());
    }
    assert_eq!(said, 97);
}

/// What ends effects before their time looks for spells by number and for single flags: each one
/// that there is.
#[test]
fn each_spell_and_flag_ends_as_there() {
    let (mut server, mut rust) = begin();
    both(&mut server, &mut rust, &Step::Player(0));
    let ends = [Step::Dispel(50), Step::Attack, Step::Fog];
    let mut ended = 0;
    for of in 0..490 {
        let cast = Step::Begin(Cast {
            of,
            left: 5,
            change: Change::default(),
            mana: 0,
            bonus: 0,
            by_the_other: true,
            form: false,
        });
        for end in &ends {
            both(&mut server, &mut rust, &cast);
            both(&mut server, &mut rust, end);
            ended += usize::from(rust.effects().list().is_empty());
            both(&mut server, &mut rust, &Step::EndAll);
            both(&mut server, &mut rust, &Step::Peace);
        }
    }
    // Dispel magic knows 42, a fight 2 disguises, and a fog 3. A fight ends the spell of
    // invisibility only of somebody who is invisible.
    assert_eq!(ended, 42 + 2 + 3);
    let mut gone = 0;
    for bit in 0..128 {
        let flags = 1u128 << bit;
        let (first, second) = (flags as u64, (flags >> 64) as u64);
        for end in &ends {
            both(&mut server, &mut rust, &Step::On(first, second));
            both(&mut server, &mut rust, end);
            both(&mut server, &mut rust, &Step::Peace);
            gone += usize::from(rust.flags() == Flags::default());
            both(&mut server, &mut rust, &Step::Off(first, second));
        }
    }
    // Eight shields, then hiding, sneaking and invisibility for each of the others, and the end of
    // a fight ends every rage.
    assert_eq!(gone, 8 + 3 + 3 + 3);
}

/// Continual light and continual darkness take each other away when somebody comes into a room, and
/// whoever comes back from another shape does. Flags that a program or a skill has set stay with the
/// own body, and all that spells give is with the shape: so they meet, if one of them is of each, or
/// both are of the body. For a login both have to be there again: from spells, or from items, which
/// give them no more then.
#[test]
fn light_meets_darkness_where_somebody_comes_in() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Giver {
        Nobody,
        Hand,
        Spell,
        Item,
    }
    const ALL: [Giver; 4] = [Giver::Nobody, Giver::Hand, Giver::Spell, Giver::Item];
    let (mut server, new) = begin_often();
    let gives = |giver, slot, AffectFlags(flag)| {
        let change = Change {
            flags: flag.cast_signed(),
            ..Change::default()
        };
        match giver {
            Giver::Nobody => None,
            Giver::Hand => Some(Step::On(flag, 0)),
            Giver::Spell => Some(Step::Begin(Cast {
                of: 45,
                left: 5,
                change,
                mana: 0,
                bonus: 0,
                by_the_other: true,
                form: false,
            })),
            Giver::Item => Some(Step::Wear(
                slot,
                Worn {
                    kind: 9,
                    value: 0,
                    changes: vec![(29, flag.cast_signed())],
                },
            )),
        }
    };
    let both_flags = AffectFlags::CONTINUAL_LIGHT.with(AffectFlags::CONTINUAL_DARK);
    let mut fewer = Vec::new();
    for comes in [Step::Shape, Step::Login] {
        for light in ALL {
            for dark in ALL {
                let mut rust = new();
                both(&mut server, &mut rust, &Step::Player(0));
                let first = gives(light, 1, AffectFlags::CONTINUAL_LIGHT);
                let second = gives(dark, 2, AffectFlags::CONTINUAL_DARK);
                for step in first.iter().chain(&second) {
                    both(&mut server, &mut rust, step);
                }
                // A login reads the 32 bits of a saved effect as a number with a sign, so light, which
                // is the last of them, comes back with all 32 behind it. Those mean nothing.
                let seen = |rust: &Rust| AffectFlags(rust.flags().affected.0 & both_flags.0);
                let had = seen(&rust);
                both(&mut server, &mut rust, &comes);
                let has = seen(&rust);
                if had == both_flags && has != both_flags {
                    fewer.push((comes.clone(), light, dark, has));
                }
                // It is the same with what a save puts back.
                both(&mut server, &mut rust, &Step::Save);
            }
        }
    }
    use Giver::{Hand, Item, Spell};
    let none = AffectFlags::default();
    let (lit, unlit) = (AffectFlags::CONTINUAL_LIGHT, AffectFlags::CONTINUAL_DARK);
    let of_shape = [
        (Step::Shape, Hand, Hand, none),
        (Step::Shape, Hand, Spell, unlit),
        (Step::Shape, Spell, Hand, lit),
    ];
    assert_eq!(fewer[..3], of_shape);
    // What was set by hand is over with the login.
    let of_login = [
        (Step::Login, Hand, Hand, none),
        (Step::Login, Hand, Spell, unlit),
        (Step::Login, Hand, Item, unlit),
        (Step::Login, Spell, Hand, lit),
        (Step::Login, Spell, Spell, none),
        (Step::Login, Spell, Item, none),
        (Step::Login, Item, Hand, lit),
        (Step::Login, Item, Spell, none),
        (Step::Login, Item, Item, none),
    ];
    assert_eq!(fewer[3..], of_login);
}

/// Whoever led a group and follows somebody now is not in the group of that one, before they are
/// taken into it. Nor are they in one when they stop.
#[test]
fn who_follows_is_in_no_group_yet() {
    let (mut server, mut rust) = begin();
    let group = Flags::affected(AffectFlags::GROUP);
    both(&mut server, &mut rust, &Step::Player(0));
    both(&mut server, &mut rust, &Step::On(AffectFlags::GROUP.0, 0));
    assert_eq!(rust.flags(), group);
    both(&mut server, &mut rust, &Step::Charm(7));
    assert_eq!(rust.flags(), Flags::affected(AffectFlags::CHARM));
    both(&mut server, &mut rust, &Step::On(AffectFlags::GROUP.0, 0));
    both(&mut server, &mut rust, &Step::Free);
    assert_eq!(rust.flags(), Flags::default());
}

/// Somebody with an extra arm, who has no mana left for it when an hour is over. So it lets go of
/// the light, and what that gives ends with it. (Case 15163228315100951990:144 found this.)
fn an_arm_lets_go() -> [Step; 7] {
    let light = Worn {
        kind: 9,
        value: 0,
        changes: vec![(49, -1), (35, 1)],
    };
    let arm = Cast {
        of: 176,
        left: 2,
        change: Change {
            on: 49,
            by: -2,
            flags: 256,
        },
        mana: 5,
        bonus: 2,
        by_the_other: false,
        form: true,
    };
    [
        Step::Player(55),
        Step::Login,
        Step::Wear(0, light),
        Step::Begin(arm),
        Step::Mana(1),
        Step::Charm(7),
        Step::Pulses(598),
    ]
}

#[test]
fn every_step_does_the_same() {
    let (mut server, new) = begin_often();
    let mut rust = new();
    for step in &an_arm_lets_go() {
        both(&mut server, &mut rust, step);
    }
    assert!(!rust.is_worn(0), "it is there no more");
    let histories = |g: &mut Source| {
        let start = match g.bool_with(0.3) {
            true => Step::Monster(Flags {
                affected: AffectFlags(first_flag(g)),
                more: MoreAffectFlags(second_flag(g)),
                immunity: Immunity {
                    resistant: Immunities(g.int(0..16)),
                    immune: Immunities(g.int(0..16)),
                    susceptible: Immunities(g.int(0..16)),
                },
            }),
            false => Step::Player(*g.pick(&RACES)),
        };
        let steps = g.int(4..40usize);
        let steps: Vec<Step> = (0..steps).flat_map(|_| scene(g, &start)).collect();
        (start, steps)
    };
    reaches(
        &OUTCOMES,
        400,
        histories,
        |(start, steps): (Step, Vec<Step>)| {
            let mut rust = new();
            both(&mut server, &mut rust, &start);
            let mut seen = BTreeSet::new();
            for step in steps {
                let Some(step) = fitting(step, &rust) else {
                    continue;
                };
                let before = Look::at(&rust);
                let lost = both(&mut server, &mut rust, &step);
                if lost {
                    seen.insert("a flag by hand is lost there");
                }
                notes(&mut seen, &before, &step, &rust);
            }
            seen.extend(rust.decided());
            for outcome in OUTCOMES {
                cover(seen.contains(outcome), outcome);
            }
        },
    );
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "effects::histories::every_step_does_the_same";
    shows_behaviors(
        TEST,
        &[
            Observation::paired(
                "timer",
                "an effect counts down and ends",
                TEST,
                "timer:effect_duration",
                "hour_tick",
                "effects_matched",
                "effects_matched",
            ),
            Observation::paired(
                "timer",
                "stun",
                TEST,
                "timer:stun",
                "pulse_violence",
                "effects_matched",
                "effects_matched",
            ),
        ],
    );
}

/// What there is to see of the Rust one between two steps.
struct Look {
    flags: Flags,
    given: Flags,
    changes: Vec<Change>,
    effects: Vec<Listed>,
    /// Those of [`IN_ARMS`] where something is worn.
    in_arms: Vec<usize>,
    /// Of the other one.
    mana: i64,
}

impl Look {
    fn at(rust: &Rust) -> Look {
        let (_, mana, effects) = rust.listing();
        let in_arms = IN_ARMS.into_iter().filter(|place| rust.is_worn(*place));
        Look {
            flags: rust.flags(),
            given: rust.given(),
            changes: rust.changes(),
            effects,
            in_arms: in_arms.collect(),
            mana,
        }
    }
}

/// Which of the cases that matter this step was.
fn notes(seen: &mut BTreeSet<&'static str>, before: &Look, step: &Step, after: &Rust) {
    let now = Look::at(after);
    let mut cover = |met: bool, outcome| {
        assert!(OUTCOMES.contains(&outcome), "{outcome}");
        if met {
            seen.insert(outcome);
        }
    };
    let count = |of: &Look| of.effects.len();
    let (had, has) = (before.flags, now.flags);
    let fewer = now.changes.len() < before.changes.len();
    let went = before.given.without(now.given);
    let some = |flags: Flags| flags != Flags::default();
    let read = after.listing().0;
    let time = matches!(step, Step::Pulses(_));

    let gone = before.changes.iter();
    let gone = gone.filter(|change| !now.changes.contains(change));
    let gave = gone
        .map(|change| change.flags())
        .fold(Flags::default(), Flags::with);
    let still = gave.without(gave.without(has));
    cover(
        fewer && some(still.without(still.without(now.given))) && gave != went,
        "a flag has two givers and one goes",
    );
    let missing = now.given.without(has);
    cover(some(missing), "a flag is held down");
    if matches!(step, Step::Save | Step::Shape) {
        cover(some(has.without(had)), "a save brings a flag back");
        cover(some(missing), "the race's flag stays away after a save");
    }
    cover(time && count(&now) < count(before), "one is over");
    let paid = before.mana > now.mana;
    cover(time && paid, "one was paid for");
    let costs = |of: &Look| of.effects.iter().filter(|effect| effect.mana > 0).count();
    cover(time && costs(&now) < costs(before), "nobody pays");
    let falls = |worn: &usize| !now.in_arms.contains(worn);
    cover(
        time && before.in_arms.iter().any(falls),
        "extra arms let go of something",
    );
    let charms = |of: &Look| {
        let charms = |one: &&Listed| AffectFlags(one.flags as u64).has(AffectFlags::CHARM);
        of.effects.iter().filter(charms).count()
    };
    cover(time && charms(&now) < charms(before), "a charm is over");
    let sleep = |of: &Look| of.effects.iter().any(|one| one.of == SLEEP);
    cover(
        matches!(step, Step::Attack) && sleep(before) && !sleep(&now),
        "woken by a fight",
    );
    if let Step::Dispel(level) = step {
        cover(*level < 10 && read.is_empty() && some(had), "resisted");
        cover(!read.is_empty(), "dispelled");
    }
    let joined = matches!(step, Step::Join(..)) && count(&now) == count(before);
    cover(joined && count(&now) > 0, "joined");
    if let Step::Stun(_) = step {
        let slapped = count(&now) == count(before);
        cover(!slapped, "stunned");
        let paralysis = AffectFlags::PARALYSIS.0 as i64;
        let hit = before
            .changes
            .iter()
            .any(|change| change.flags & paralysis != 0);
        cover(slapped && hit, "slapped");
    }
    cover(
        matches!(step, Step::Login) && count(&now) > 0,
        "kept by a login",
    );
    let (strength, counts) = (after.numbers().0.strength.points, after.abilities());
    cover(strength >= 18, "18 and more");
    cover(
        strength > counts.strength() as i8,
        "stronger than the race can be",
    );
}
