//! What somebody asks about themselves: `game::oneself` must answer what the server's own act.info.c
//! answers.

use std::collections::BTreeSet;

use conformance::land::Own;
use conformance::movement::flag::ACT_POLYSELF;
use conformance::telling::PLR_CONTINUOUS;
use conformance::world::NOW;
use game::calendar::SECONDS_IN_A_YEAR;
use game::effects::numbers::{Numbers, Strength};
use game::world::flags::Immunities;
use game::world::template::Immunity;

use super::looking::{does as asks, shown};
use super::*;
use crate::shapes::takes_shape;

/// As in `structs.h`.
const CLASS_WARRIOR: i64 = 4;

/// `APPLY_*`: the abilities, age, weight, height, each saving throw and all of them, susceptible,
/// resistant and immune, spells, and charisma.
const CHANGES: [i64; 22] = [
    1, 2, 3, 4, 5, 9, 10, 11, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 48, 49, 50, 1,
];

const SEEN: [&str; 16] = [
    "a birthday",
    "a name of their choice",
    "a name that is too long",
    "a skill that lasts",
    "a spell that lasts",
    "all there is to read",
    "away",
    "flags",
    "from hell",
    "in another form",
    "monsters have one name",
    "nothing lasts",
    "rich",
    "strong as a warrior",
    "the kindest",
    "their name in the middle",
];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    asks: Vec<Say>,
}

pub(super) fn some_own(g: &mut Source) -> Own {
    let mut ability = || *g.pick(&[-3, 0, 3, 9, 12, 16, 17, 18, 18, 18, 19, 25, 30]);
    let mut numbers = Numbers {
        strength: Strength {
            points: ability(),
            percent: 0,
        },
        dexterity: ability(),
        intelligence: ability(),
        wisdom: ability(),
        constitution: ability(),
        charisma: ability(),
        ..Numbers::default()
    };
    // Half of them, for warriors have more of it.
    if g.bool() {
        numbers.strength.points = 18;
    }
    numbers.strength.percent = *g.pick(&[0, 0, 1, 50, 51, 75, 76, 90, 91, 99, 100, 120, -5]);
    let years = g.int(0..=120) * SECONDS_IN_A_YEAR;
    // One in three has their birthday.
    let more = match g.int(0..3) {
        0 => g.int(0..1_800),
        1 => 1_800,
        _ => g.int(0..SECONDS_IN_A_YEAR),
    };
    numbers.born = NOW.0 - years - more;
    numbers.weight = g.int(0..=400);
    numbers.height = g.int(0..=250);
    numbers.saving_throws = std::array::from_fn(|_| g.int(-20..=20));
    let mut kinds = || Immunities(if g.bool() { 0 } else { g.int(0..=0x000f_ffff) });
    let immunity = Immunity {
        immune: kinds(),
        resistant: kinds(),
        susceptible: kinds(),
    };
    let gold = [0, 1, 12_345, 199_999_999, 599_999_999, 2_000_000_000];
    let small = |g: &mut Source| *g.pick(&[0, 0, 1, -1, 25, -30, 120]);
    numbers.most_hit_points = *g.pick(&[0, 10, 250, 4_000, -20, 2_000_000_000]);
    (numbers.more_mana, numbers.more_movement) = (small(g), *g.pick(&[0, 50, -200, 32_767]));
    numbers.armor = *g.pick(&[100, 95, 0, -7, -100, -995, -2_000, 32_767]);
    (numbers.hit_bonus, numbers.damage_bonus) = (small(g), small(g));
    (numbers.dice, numbers.sides) = (g.int(-1..=12), g.int(0..=20));
    Own {
        dropped: 0,
        numbers,
        race: g.int(0..=60),
        immunity,
        gold: [*g.pick(&gold), *g.pick(&gold)],
        hero: *g.pick(&[0, 0, 5, -7]),
        played: g.int(0..=100_000_000),
        since: NOW.0 - *g.pick(&[0, 3_599, 90_000, 86_400 * 45, 86_400 * 1_000]),
        mana: g.int(-5..=2_000),
        movement: g.int(-5..=2_000),
        feels: std::array::from_fn(|_| *g.pick(&[-1, 0, 1, 2, 10, 11, 24])),
        experience: *g.pick(&[0, 1, 2_000, 9_999_999, 1_000_000_000, 5_000_000_000]),
        wimpy: *g.pick(&[0, 0, 1, 30, 32_767]),
        office: match g.int(0..4) {
            0 => 0,
            1 => g.int(0..=i32::MAX),
            _ => 1 << g.int(0..14),
        },
        ..Own::default()
    }
}

fn some_name(g: &mut Source) -> String {
    let part = |g: &mut Source| {
        let one = ["Bob", "$CRed", "$n", " the ", "", "~", "%s"];
        match g.bool_with(0.3) {
            true => "o".repeat(g.int(1..=15)),
            false => (*g.pick(&one)).to_owned(),
        }
    };
    let (before, after) = (part(g), part(g));
    let middle = *g.pick(&["", "~N", "~N", "~N~N", "~n"]);
    format!(" {before}{middle}{after}")
}

fn some_case(g: &mut Source) -> Case {
    let body = *g.pick(&[0, 0, 0, ACT_ISNPC, ACT_ISNPC]);
    let is_player = body == 0;
    let trusts: &[i64] = if is_player {
        &[0, 0, 0, 1, 2, 5, 6, 8, 9, 10]
    } else {
        &[0]
    };
    let both = CLASS_THIEF | CLASS_WARRIOR;
    let classes: &[i64] = if is_player {
        &[0, CLASS_WARRIOR, CLASS_WARRIOR, CLASS_PSI, both]
    } else {
        &[0]
    };
    let who = Character {
        words: "zorbane".into(),
        body,
        trust: *g.pick(trusts),
        classes: *g.pick(classes),
        flags: some_of(g, &[PLR_COLOR, PLR_CONTINUOUS], 0.5),
        affected: some_of(
            g,
            &[AFF_INVISIBLE, AFF_DETECT_INVISIBLE, AFF_INFRAVISION],
            0.2,
        ),
        more: some_of(g, &[1, 1 << 20, 1 << 40], 0.15),
        level: *g.pick(&[1, 2, 3, 8, 9, 14, 15, 17, 18, 19, 20, 24, 60, 125, 200]),
        alignment: *g.pick(&[-1000, -999, -501, -500, -1, 0, 1, 500, 501, 999, 1000]),
        // Armor, two skills, one of neither, and one that nobody knows.
        under: (0..g.int(0..=4))
            .map(|_| *g.pick(&[1, 1, 45, 51, 0, 9999]))
            .collect(),
        own: is_player.then(|| some_own(g)),
        ..somebody("Alia")
    };
    let mut characters = vec![who, somebody("Borin")];
    let behind = !is_player && g.bool();
    if behind {
        // A shape has the classes, the level and the alignment of theirs.
        characters.push(Character {
            classes: *g.pick(&[0, CLASS_WARRIOR, CLASS_PSI, both]),
            level: characters[0].level,
            alignment: characters[0].alignment,
            own: Some(some_own(g)),
            ..somebody("Cora")
        });
        characters.swap(0, 2);
        takes_shape(&mut characters, 0, 2, None);
    }
    let who = if behind { 2 } else { 0 };
    let mut scene = scene(characters);
    scene.land.ask_monsters();
    scene.connections = vec![Some(1), Some(who)];
    if g.bool_with(0.1) {
        scene.connections.pop();
    }
    let worn = |g: &mut Source, slot| Thing {
        place: Place::Worn(who, slot),
        effects: (0..g.int(0..=3))
            .map(|_| (*g.pick(&CHANGES), g.int(-4..=5)))
            .collect(),
        ..thing("ring", "a ring")
    };
    scene.land.items = vec![
        worn(g, 1),
        worn(g, 2),
        Thing {
            place: Place::Carried(who),
            ..thing("apple", "an apple")
        },
    ];
    let asks = (0..8).flat_map(|_| {
        let command = *g.pick(&[
            "gold",
            "affects",
            "attribute",
            "attribute",
            "name",
            "name",
            "points",
        ]);
        let argument = match command {
            "name" if g.bool_with(0.8) => some_name(g),
            _ => (*g.pick(&["", " ", " x"])).to_owned(),
        };
        // And what another one reads of it.
        [asks(who, command, &argument), asks(1, "look", "")]
    });
    Case {
        asks: asks.collect(),
        scene,
    }
}

#[test]
fn everybody_reads_the_same_about_themselves() {
    let mut server = Server::new(program());
    reaches(&SEEN, 2000, some_case, |case| {
        server.lay_out(&case.scene);
        let mut ours = Ours::new(&case.scene);
        let who = &case.scene.land.characters[case.scene.connections.last().unwrap().unwrap()];
        cover(case.scene.connections.len() == 1, "away");
        cover(who.body & ACT_POLYSELF != 0, "in another form");
        for ask in &case.asks {
            for event in shown(&mut server, &mut ours, ask) {
                let Event::Read(reader, text) = event else {
                    continue;
                };
                let text = String::from_utf8_lossy(text.as_bytes());
                assert!(reader == 1 || matches!(ask, Say::Do(does) if does.who == reader));
                for (part, outcome) in [
                    ("birthday", "a birthday"),
                    ("Name set to", "a name of their choice"),
                    ("less than 20", "a name that is too long"),
                    ("Skill : ", "a skill that lasts"),
                    ("Spell : ", "a spell that lasts"),
                    ("susceptible to", "all there is to read"),
                    ("Affects Summary", "flags"),
                    ("depths of hell", "from hell"),
                    ("bozo", "monsters have one name"),
                    ("nothing affecting", "nothing lasts"),
                    ("000000", "rich"),
                    (" 18/", "strong as a warrior"),
                    ("kindest", "the kindest"),
                ] {
                    cover(text.contains(part), outcome);
                }
                let middle = text.contains("set to")
                    && !text.contains("zorbane'")
                    && text.contains("zorbane");
                cover(middle, "their name in the middle");
            }
        }
    });
}

/// Every race has the server's name, and a number without one has none.
#[test]
fn every_race_is_called_the_same() {
    let mut server = Server::new(program());
    let races = (0..=61).map(|race| Character {
        own: Some(Own {
            race,
            ..Own::default()
        }),
        ..somebody("Alia")
    });
    let scene = scene(races.collect());
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    let names: BTreeSet<_> = (0..=61)
        .map(|who| {
            let events = shown(&mut server, &mut ours, &asks(who, "attribute", ""));
            let [Event::Read(_, text)] = &*events else {
                panic!("{events:?}")
            };
            let text = String::from_utf8_lossy(text.as_bytes()).into_owned();
            let (_, name) = text.split_once("of the ").unwrap();
            name.split_once(" race,").unwrap().0.to_owned()
        })
        .collect();
    // The two behind the last have the same.
    assert_eq!(names.len(), 61);
}
