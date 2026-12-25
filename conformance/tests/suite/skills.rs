//! The table of spells and skills in `game::skills`, how likely each is to succeed and what its use
//! teaches: the same as in the C++ server, through `drive/casting.c`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::casting::cut;
use conformance::compile::{Build, driver};
use conformance::drive::{Program, numbers};
use conformance::reward::makes_friends;
use conformance::world::{Seeded, shipped};
use ephyra::{Gen, GenExt, gens};
use game::class::{ClassSet, Classes};
use game::commands::Command;
use game::skills::{Known, Learner, Learning, NOBODY, Skill};
use game::world::code::ItemKind;
use game::world::template;
use rules::abilities::Limit;
use rules::effects::numbers::Numbers;

use crate::{cover, reaches};

fn program() -> &'static Path {
    static DRIVER: OnceLock<PathBuf> = OnceLock::new();
    DRIVER.get_or_init(|| driver("casting", Build::Normal))
}

/// Entry by entry, and no number that has none.
#[test]
fn every_spell_and_skill_is_the_servers() {
    let theirs = Program::new(program()).lines("table");
    let ours: Vec<String> = Skill::ALL
        .iter()
        .map(|skill| {
            let terms = skill.terms();
            let levels = terms.levels.0.map(|level| level.to_string()).join(" ");
            let numbers = [
                i64::from(terms.wait),
                terms.position as i64,
                i64::from(terms.mana),
                i64::from(terms.targets.0),
                i64::from(terms.modifiers.0),
                i64::from(terms.learning),
                i64::from(skill.most()),
                i64::from(terms.is_cast),
            ];
            let numbers = numbers.map(|n| n.to_string()).join("\t");
            format!("{}\t{}\t{numbers}\t{levels}", skill.number(), terms.name)
        })
        .collect();
    for (ours, theirs) in ours.iter().zip(&theirs) {
        assert_eq!(ours, theirs);
    }
    assert_eq!(ours.len(), theirs.len());
    for number in -2..500 {
        let known = theirs
            .iter()
            .any(|line| line.starts_with(&format!("{number}\t")));
        let skill = Skill::from_number(number);
        assert_eq!(
            skill.map(|s| i32::from(s.number())),
            known.then_some(number)
        );
    }
}

/// Each gives somebody the breath of a dragon, and is only in what druids brew: `do_brew`.
const ONLY_BREWED: [Skill; 4] = [
    Skill::PoisonGasBreath,
    Skill::FrostBreath,
    Skill::AcidBreath,
    Skill::LightningBreath,
];

/// A spell is of use if some class can learn it, or an item of the world has it.
#[test]
fn one_spell_is_cast_by_nobody_and_nothing() {
    let mut in_items = Vec::new();
    for item in shipped().items.iter() {
        match item.kind.known() {
            Some(ItemKind::Scroll | ItemKind::Potion) => in_items.extend(&item.values[1..]),
            Some(ItemKind::Wand | ItemKind::Staff) => in_items.push(item.values[3]),
            _ => (),
        }
        let strikes = |effect: &&template::Effect| [30, 31, 51].contains(&effect.on);
        in_items.extend(item.effects.iter().filter(strikes).map(|e| e.by as i32));
    }
    let idle: Vec<Skill> = Skill::ALL
        .iter()
        .copied()
        .filter(|spell| spell.terms().is_cast)
        .filter(|spell| spell.terms().levels.0.iter().all(|level| *level >= NOBODY))
        .filter(|spell| !in_items.contains(&i32::from(spell.number())))
        .filter(|spell| !ONLY_BREWED.contains(spell))
        .collect();
    assert_eq!(idle, [Skill::Inferno]);
}

/// Every beginning of every name, and what is almost one.
#[test]
fn a_word_means_the_same_spell() {
    let mut server = Program::new(program());
    let mut same = |text: &str| {
        let theirs: i32 = server.ask(&format!("find {text}")).parse().unwrap();
        let ours = Skill::named(text.as_bytes());
        assert_eq!(ours, Skill::from_number(theirs), "{text:?}");
    };
    for skill in Skill::ALL {
        let name = skill.terms().name;
        for end in 0..=name.len() {
            same(&name[..end]);
            for more in [" ", "z", "-", "'", "0", "A"] {
                same(&format!("{}{more}{}", &name[..end], &name[end..]));
            }
        }
        for skipped in 0..name.len() {
            same(&format!("{}{}", &name[..skipped], &name[skipped + 1..]));
        }
    }
}

#[derive(Clone, Debug)]
struct Somebody {
    classes: Classes,
    is_god: bool,
    abilities: [i64; 6],
    alignment: i32,
    numbers: Numbers,
    race: i16,
}

/// Players with one to three classes, and some whose class and levels do not go together, as those
/// of monsters.
fn somebody() -> impl Gen<Value = Somebody> {
    let level = gens::one_of(vec![
        gens::int(1..=125u8).boxed(),
        gens::int(124..=130u8).boxed(),
    ]);
    let class = gens::int(0..=10usize);
    let classes = (
        gens::vec((class, level)).len(0..=3),
        gens::frequency(vec![
            (8, gens::constant(None).boxed()),
            (1, gens::int(0..=0x7ffu16).map(Some).boxed()),
        ]),
    );
    let nature = (
        gens::int(-1000..=1000i32),
        // A save can hold any.
        gens::pick_from(vec![0, 1, 2, 3, -1i8]),
        gens::int(0..=5i16),
    );
    let god = gens::int(0..=9u8).map(|n| n == 0);
    (
        classes,
        god,
        gens::vec(gens::int(1..=25i64)).len(6..=6),
        nature,
    )
        .map(
            |((levels, set), is_god, abilities, (alignment, sex, race))| {
                let mut classes = Classes::default();
                for (class, level) in levels {
                    classes.levels.0[class] = level;
                    classes.set.0 |= 1 << class;
                }
                classes.set = set.map_or(classes.set, ClassSet);
                Somebody {
                    classes,
                    is_god,
                    abilities: abilities.try_into().unwrap(),
                    alignment,
                    numbers: Numbers {
                        sex,
                        ..Numbers::default()
                    },
                    race,
                }
            },
        )
}

impl Somebody {
    /// Tells the server who this is, and gets what counts.
    fn enter(&self, server: &mut Program) -> Learner {
        let words = |numbers: &[i64]| numbers.iter().map(|n| format!(" {n}")).collect::<String>();
        let answer = server.ask(&format!(
            "who {} {}{}{} {} {} {}",
            u8::from(self.is_god),
            self.classes.set.0,
            words(&self.classes.levels.0.map(i64::from)),
            words(&self.abilities),
            self.alignment,
            self.numbers.sex,
            self.race,
        ));
        let limit = match self.is_god {
            true => Limit::GodOrMonster,
            false => Limit::Mortal { race: self.race },
        };
        let abilities = cut(self.abilities.map(|n| n as i8), limit);
        let counts = [
            abilities.strength(),
            abilities.intelligence(),
            abilities.wisdom(),
            abilities.dexterity(),
            abilities.constitution(),
            abilities.charisma(),
        ];
        assert_eq!(numbers(&answer), counts.map(i64::from));
        Learner {
            classes: self.classes,
            abilities,
            is_woman: self.numbers.is_woman(),
            alignment: self.alignment,
            race: self.race,
        }
    }
}

/// For each of 3,000 people every spell and skill: whether it is open to them, how likely it is to
/// go well, and what they learn from it.
#[test]
fn skills_go_well_and_get_better_as_in_the_server() {
    let mut server = Program::new(program());
    let outcomes = [
        "a single class",
        "some classes",
        "no class",
        "improved",
        "learned all there is",
        "never goes well",
        "below 0",
        "above every player",
    ];
    let inputs = (somebody(), gens::int(0..=100u8), gens::int(0..=u64::MAX));
    reaches(&outcomes, 3_000, inputs, |(somebody, known, seed)| {
        let who = somebody.enter(&mut server);
        let classes = &who.classes;
        cover(classes.count() == 1, "a single class");
        cover(classes.count() > 1, "some classes");
        cover(classes.count() == 0, "no class");
        cover(
            classes.levels.0.iter().any(|level| *level >= NOBODY),
            "above every player",
        );
        let best = classes.best_for_magic() as u32;
        let ours = format!("{} {} {best}", classes.count(), u8::from(classes.is_pure()));
        assert_eq!(server.ask("classes"), ours);

        server.tell(&format!("seed {seed}"));
        let mut random = Seeded::new(seed);
        let known = Known(known);
        let theirs = numbers(&server.ask(&format!("skills {}", known.0)));
        let theirs: Vec<&[i64]> = theirs.chunks(6).collect();
        assert_eq!(theirs.len(), Skill::ALL.len());
        let mut seen = [false; 4];
        for (skill, theirs) in Skill::ALL.iter().zip(theirs) {
            let is_open = somebody.is_god || skill.is_open_to(classes);
            let chance = skill.chance(known, &who);
            random.drawn = 0;
            let (then, improved) = match skill.learn(known, &who, &mut random) {
                Learning::Improved(then) => (then, true),
                Learning::Nothing => (known, false),
            };
            let ours: [i64; 6] = [
                skill.number().into(),
                is_open.into(),
                chance.into(),
                then.0.into(),
                improved.into(),
                random.drawn.into(),
            ];
            assert_eq!(theirs, ours, "{skill:?}");
            let this = [chance == 0, chance < 0, improved, known.0 >= skill.most()];
            seen = std::array::from_fn(|i| seen[i] || this[i]);
        }
        cover(seen[0], "never goes well");
        cover(seen[1], "below 0");
        cover(seen[2], "improved");
        cover(seen[3], "learned all there is");
    });
}

/// Whoever is neither a man nor without a sex is "she", also with a number that has no name.
#[test]
fn whoever_is_she_makes_friends_like_a_woman() {
    let [neither, man, woman, other, below] = [0, 1, 2, 3, -1].map(makes_friends);
    assert_eq!([neither, woman], [man, man + 10]);
    assert_eq!([other, below], [woman, woman]);
}

/// Every command for a skill asks for the same one as its function in skills.c. `form` does that
/// only for a shape that it knows.
#[test]
fn a_command_is_for_the_servers_skill() {
    let mut server = Program::new(program());
    let mut asked = 0;
    for command in Command::all() {
        let Some(skill) = Skill::of(command) else {
            continue;
        };
        let theirs = numbers(&server.ask(&format!("asks {} claws", command.number().0)));
        assert_eq!(theirs, [i64::from(skill.number())], "{}", command.name());
        asked += 1;
    }
    assert_eq!(asked, 81);
}
