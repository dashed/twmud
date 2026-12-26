//! `brew`: every brew of the server's own list, at each level where it gets better, with the server's function
//! beside `game::skills`.

use conformance::compile::{self, Build};
use conformance::spells::{At, Event, Kinds, Thing};
use ephyra::Source;
use game::class::Class;
use game::skills::Skill;
use game::world::number::ItemNumber;
use rules::position::Position;

use crate::cover;
use crate::feats::{goes_alike, learned};
use crate::spells::{in_a_field, rarely, rig, somebody};

#[derive(Clone)]
struct Brew {
    name: String,
    reagent: ItemNumber,
    level: u8,
}

/// The rows of `brews` in skills.c.
fn all() -> Vec<Brew> {
    let lines = compile::lines(Build::Normal);
    let lines = lines.iter().filter(|(file, _)| file == "skills.c");
    let lines = lines.map(|(_, line)| line.trim());
    let table = lines.skip_while(|line| !line.starts_with("void do_brew"));
    let rows = table.take_while(|line| !line.starts_with("};"));
    let brews = rows.filter_map(|row| {
        let row: Vec<&str> = row.strip_prefix('{')?.splitn(5, ',').collect();
        // The last one, which ends the list, is shorter.
        let [_, name, reagent, level, _] = row.try_into().ok()?;
        Some(Brew {
            name: String::from(name.trim().trim_matches('"')),
            reagent: ItemNumber(reagent.trim().parse().ok()?),
            level: level.trim().parse().ok()?,
        })
    });
    let brews: Vec<Brew> = brews.collect();
    assert_eq!(brews.len(), 28, "they are read from skills.c");
    brews
}

#[test]
fn a_druid_brews_the_same_as_in_the_server() {
    const TEXTS: [(&str, &str); 6] = [
        ("the list", "The following brews are available"),
        ("nothing like that", "Try typing \"brew help\""),
        ("too good for them", "You can't make that potion yet."),
        ("no reagent", "You lack the proper reagent"),
        ("badly", "you really messed it up this time"),
        ("it blows up", "blows up right in your face"),
    ];
    let brews = all();
    let outcomes = TEXTS.map(|(outcome, _)| outcome);
    let mut server = rig();
    // Check every row on both sides of the thresholds. Level twelve is
    // the first at which a trained druid can use the skill.
    for brew in &brews {
        let line = format!("brew {}", brew.name);
        let at = brew.level.max(12);
        let levels = [at - 1, at, 20, 21, 40, 41, 127];
        for level in levels {
            let mut druid = somebody();
            druid.is_also(Class::Druid, level);
            druid.knows = vec![(Skill::Brew, 100)];
            let mut scene = in_a_field(vec![druid]);
            scene.things = vec![Thing::new(At::Carried(0), brew.reagent)];
            let (theirs, _) = scene.server_reads(&mut server, &line, 4);
            assert_eq!(scene.ours_reads(&line, 4), theirs, "{line} at {level}");
            let [item] = &theirs.things[..] else {
                panic!("{line} at {level}")
            };
            if level < at {
                assert_eq!(item.number, i64::from(brew.reagent.0));
                assert_eq!((theirs.people[0].mana, theirs.people[0].waits), (100, 0));
                continue;
            }
            assert_eq!((item.number, item.at, item.level), (6649, [-1, 0], 1));
            assert_eq!((theirs.people[0].mana, theirs.people[0].waits), (85, 24));
            let label = match brew.name.as_str() {
                "fireshield" => Some("an orange"),
                "poisonshield" => Some("a black"),
                "moveshield" => Some("a green"),
                "fly" => Some("a grey"),
                _ => None,
            };
            if let Some(label) = label {
                assert_eq!(item.texts[1], format!("{label} vial marked by druids"));
            }
            if brew.name == "fireshield" {
                assert!(item.texts[2].contains("beautiful orange vial"));
            }
            if brew.name == "gsight" {
                let bottle = Thing::new(At::Carried(0), ItemNumber(6649));
                let [_, _, second, third] = bottle.values.map(i64::from);
                assert_eq!(item.values[1..], [113, second, third]);
            }
        }
    }

    let scenes = {
        let brews = brews.clone();
        move |g: &mut Source| {
            let (mut scene, seed) = learned(g, Skill::Brew, "brew");
            if rarely(g, 5) {
                scene.people[0].mana = 15;
            }
            let brew = g.pick(&brews);
            // A mishap needs a bad roll and then a one in ten.
            // Make it common without changing what either game draws.
            if rarely(g, 6) {
                let mut druid = somebody();
                druid.is_also(Class::Druid, g.int(brew.level.max(12)..=127));
                druid.knows = vec![(Skill::Brew, g.int(1..=90))];
                druid.mana = g.int(15..=100);
                let mut field = in_a_field(vec![druid, somebody()]);
                field.things.push(Thing::new(At::Carried(0), brew.reagent));
                // With this seed the draws are 92 and 1.
                return (field, format!("brew {}", brew.name), 8);
            }
            if !rarely(g, 12) {
                // A brew has more in it from 21 on, or from 41.
                let levels = [brew.level - 1, brew.level, 20, 21, 40, 41, 127];
                let level = *g.weighted(&[(1, 0), (4, 1), (2, 2), (2, 3), (2, 4), (2, 5), (4, 6)]);
                scene.people[0].is_also(Class::Druid, levels[level]);
            }
            for _ in 0..*g.weighted(&[(3, 0), (5, 1), (2, 2)]) {
                scene.things.push(Thing::new(At::Carried(0), brew.reagent));
            }
            if rarely(g, 4) {
                let another = g.pick(&brews).reagent;
                scene.things.push(Thing::new(At::Carried(0), another));
            }
            let line = match g.weighted(&[(8, 0), (3, 1), (3, 2), (3, 3), (2, 4)]) {
                0 => format!("brew  {}", brew.name),
                // The first that begins so.
                1 => format!("brew {}", &brew.name[..g.int(1..=brew.name.len())]),
                2 => "brew HEL".to_owned(),
                3 => format!("brew {} more", brew.name),
                _ => "brew".to_owned(),
            };
            (scene, line, seed)
        }
    };
    goes_alike(&mut server, &outcomes, scenes, |scene, theirs, reads| {
        for (outcome, text) in TEXTS {
            cover(reads(text), outcome);
        }
        // An explosion stuns the brewer before the final message. They still have the bottle.
        let made = theirs
            .things
            .last()
            .is_some_and(|item| item.number == 6649 && item.at == [-1, 0]);
        if reads("blows up right in your face") {
            let at_impact = theirs.events.iter().find_map(|event| match event {
                Event::Hurt {
                    by: 0,
                    who: 0,
                    mana,
                    ..
                } => Some(*mana),
                _ => None,
            });
            assert_eq!(at_impact, Some(i64::from(scene.people[0].mana) - 7));
            assert_eq!(
                theirs.people[0].position,
                i64::from(Position::Stunned as i8)
            );
        }
        if reads("messed it up this") {
            assert!(made, "{theirs:?}");
            assert_eq!(theirs.people[0].waits, 24);
            assert_eq!(theirs.people[0].mana, i64::from(scene.people[0].mana) - 22);
        }
    });

    // What they have is no ingredient, even if its kind was also absent.
    let mut one = somebody();
    one.is_also(Class::Druid, 50);
    one.knows = vec![(Skill::Brew, 100)];
    let mut scene = in_a_field(vec![one]);
    scene.kinds = Kinds::None;
    for number in [ItemNumber::NONE, ItemNumber(8718)] {
        scene.things = vec![Thing::new(At::Carried(0), number)];
        let typed = "brew healing";
        let (theirs, _) = scene.server_reads(&mut server, typed, 4);
        assert_eq!(theirs.things.len(), 1);
        assert_eq!(theirs.things[0].number, i64::from(number.0));
        assert_eq!((theirs.people[0].mana, theirs.people[0].waits), (100, 0));
        assert_eq!(scene.ours_reads(typed, 4), theirs);
    }

    scene.kinds = Kinds::NoBottle;
    scene.things = vec![Thing::new(At::Carried(0), ItemNumber(8718))];
    for (known, mana, waits) in [(100, 85, 0), (1, 78, 24)] {
        scene.people[0].knows = vec![(Skill::Brew, known)];
        // Seed 4 gives 8 in 101.
        let typed = "brew healing";
        let (theirs, _) = scene.server_reads(&mut server, typed, 4);
        assert!(theirs.things.is_empty());
        assert_eq!(
            (theirs.people[0].mana, theirs.people[0].waits),
            (mana, waits)
        );
        let logs = theirs.events.iter().filter_map(|event| match event {
            Event::Logged(text) => Some(text.as_str()),
            _ => None,
        });
        assert!(logs.eq([
            "Object (V) 6649 does not exist in database.",
            "screwup in brew, potion #6649"
        ]));
        assert_eq!(scene.ours_reads(typed, 4), theirs);
    }
}
