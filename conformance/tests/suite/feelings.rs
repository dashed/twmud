//! Whom monsters hate and fear, in `game` and in the server's Opinion.c, through
//! `drive/monsters.c`.

use std::path::Path;
use std::sync::OnceLock;

use conformance::compile::{self, Build};
use conformance::land::{Character, Land, Room, Vitals};
use conformance::monsters::{Happens, Ours, Server};
use conformance::movement::flag::ACT_ISNPC;
use conformance::spock::{agrees, differs};
use conformance::telling::Scene;
use conformance::world::NOW;
use ephyra::Source;
use game::world::flags::MonsterFlags;
use game::world::live::Feeling::{self, Fear, Hate};

use crate::{cover, reaches, spock_test};

pub fn program() -> &'static Path {
    static DRIVER: OnceLock<&Path> = OnceLock::new();
    let build = || Box::leak(compile::driver("monsters", Build::Normal).into_boxed_path());
    DRIVER.get_or_init(|| build())
}

/// The numbers of what a dislike is about: `OP_*` in opinion.h.
const SEX: i32 = 1;
const RACE: i32 = 2;
const CLASS: i32 = 4;
const EVIL: i32 = 5;
const GOOD: i32 = 6;
const KIND: i32 = 7;

/// In good health, and of this race.
pub fn of_race(race: i16) -> Option<Vitals> {
    Some(Vitals {
        hit_points: 10,
        most_hit_points: 10,
        mana: 0,
        more_mana: 0,
        movement: 0,
        more_movement: 0,
        drunk: -1,
        full: -1,
        quenched: -1,
        birth: NOW.0,
        constitution: 11,
        race,
        meditation: 0,
    })
}

fn monster(name: &str) -> Character {
    Character {
        room: Some(0),
        words: name.into(),
        name: name.into(),
        body: ACT_ISNPC,
        level: 1,
        position: 8,
        vitals: of_race(1),
        ..Character::default()
    }
}

fn player(name: &str) -> Character {
    Character {
        body: 0,
        classes: 1,
        ..monster(name)
    }
}

fn scene(characters: Vec<Character>) -> Scene {
    Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters,
            ..Land::default()
        },
        ..Scene::default()
    }
}

/// What both servers say of it after each step, which is the same.
fn both(server: &mut Server, scene: &Scene, story: &[Happens]) -> Vec<Vec<String>> {
    server.lay_out(scene);
    let mut ours = Ours::new(scene);
    let step = |what: &Happens| {
        server.happens(scene, *what);
        ours.happens(*what);
        let (theirs, ours) = (server.feelings(), ours.feelings());
        assert_eq!(theirs, ours, "{what:?}");
        ours
    };
    story.iter().map(step).collect()
}

/// Whether number 0 hates or fears each of them after the last step.
fn at_the_end(scene: &Scene, story: &[Happens], feeling: Feeling, whom: &[usize]) -> Vec<bool> {
    let mut server = Server::new(program());
    both(&mut server, scene, story);
    let mut ours = Ours::new(scene);
    story.iter().for_each(|what| ours.happens(*what));
    whom.iter()
        .map(|whom| ours.feels(0, feeling, *whom))
        .collect()
}

/// Before patch 0173 the first death ended the hatred of all who came before.
#[test]
fn who_dies_is_the_only_one_forgiven() {
    let scene = scene(vec![monster("orc"), player("ann"), player("ben")]);
    for feeling in Feeling::ALL {
        let story = [
            Happens::Feels(0, feeling, 1),
            Happens::Feels(0, feeling, 2),
            Happens::Forgiven(2),
        ];
        let feels = at_the_end(&scene, &story, feeling, &[1, 2]);
        assert_eq!(feels, [true, false], "{feeling:?}");
    }
}

/// Before patch 0173 a paralysed monster kept the address of whoever left. It did not know them when
/// they came back, and `Summoner` in spec_mobs.c read what was at that address.
#[test]
fn the_paralysed_know_who_comes_back() {
    let scene = scene(vec![monster("orc"), player("ann")]);
    for feeling in Feeling::ALL {
        let story = [
            Happens::Feels(0, feeling, 1),
            Happens::Paralysed(0, true),
            Happens::Leaves(1),
            Happens::Paralysed(0, false),
            Happens::Returns(1),
        ];
        assert_eq!(at_the_end(&scene, &story, feeling, &[1]), [true]);
    }
}

/// Before patch 0173 this read the memory of a player who was not there any more.
#[test]
fn a_mage_looks_for_nobody_who_is_gone() {
    static DRIVER: OnceLock<&Path> = OnceLock::new();
    let build = || Box::leak(compile::driver("monsters", Build::Sanitize).into_boxed_path());
    let mut server = Server::new(DRIVER.get_or_init(|| build()));
    let mage = Character {
        level: 20,
        ..monster("mage")
    };
    let scene = scene(vec![mage, player("ann")]);
    server.lay_out(&scene);
    for what in [
        Happens::Feels(0, Hate, 1),
        Happens::Paralysed(0, true),
        Happens::Leaves(1),
        Happens::Paralysed(0, false),
    ] {
        server.happens(&scene, what);
    }
    server.over();
    assert!(!server.casts(0), "there is nobody to look for");
}

/// Before patch 0173 the paralysed did not forgive the dead.
#[test]
fn the_paralysed_forgive_the_dead() {
    let scene = scene(vec![monster("orc"), player("ann")]);
    for feeling in Feeling::ALL {
        let story = [
            Happens::Feels(0, feeling, 1),
            Happens::Paralysed(0, true),
            Happens::Forgiven(1),
            Happens::Paralysed(0, false),
        ];
        assert_eq!(at_the_end(&scene, &story, feeling, &[1]), [false]);
    }
}

/// Whoever left is known by name only. If two had the same one, nobody can tell them apart, and a
/// monster that forgives one of them forgives both.
#[test]
fn two_of_one_name_are_forgiven_together() {
    let scene = scene(vec![monster("orc"), player("ann"), player("ann")]);
    for feeling in Feeling::ALL {
        let story = [
            Happens::Feels(0, feeling, 1),
            Happens::Feels(0, feeling, 2),
            Happens::Leaves(1),
            Happens::Leaves(2),
            Happens::Returns(1),
            Happens::Forgiven(1),
            Happens::Returns(2),
        ];
        assert_eq!(at_the_end(&scene, &story, feeling, &[1, 2]), [false, false]);
    }
}

/// Before patch 0173 whoever feared a class feared the class that it hates.
#[test]
fn fear_of_a_class_is_of_that_class() {
    let mut thief = player("ann");
    thief.classes = 8;
    let scene = scene(vec![monster("orc"), thief, player("ben")]);
    let story = [
        Happens::Dislikes(0, Hate, CLASS, 1),
        Happens::Dislikes(0, Fear, CLASS, 8),
    ];
    assert_eq!(at_the_end(&scene, &story, Fear, &[1, 2]), [true, false]);
    assert_eq!(at_the_end(&scene, &story, Hate, &[1, 2]), [false, true]);
}

/// Before patch 0173 whoever hated monsters of the first kind hated every player.
#[test]
fn a_player_is_of_no_kind_of_monster() {
    let scene = scene(vec![monster("orc"), player("ann"), monster("elf")]);
    for feeling in Feeling::ALL {
        for (kind, feels) in [(1, [false, false]), (3, [false, true])] {
            let story = [Happens::Dislikes(0, feeling, KIND, kind)];
            assert_eq!(at_the_end(&scene, &story, feeling, &[1, 2]), feels);
        }
    }
}

/// Before patch 0173 whoever was fled from twice was feared until they had died twice.
#[test]
fn fear_is_forgotten_at_once() {
    let scene = scene(vec![monster("orc"), player("ann")]);
    let story = [
        Happens::Feels(0, Fear, 1),
        Happens::Feels(0, Fear, 1),
        Happens::Forgiven(1),
    ];
    assert_eq!(at_the_end(&scene, &story, Fear, &[1]), [false]);
}

/// Before patch 0173 a name of 50 bytes was written with its end behind the entry of the list.
#[test]
fn a_name_that_is_too_long_is_not_remembered() {
    for (length, is_remembered) in [(49, true), (50, false), (51, false)] {
        let scene = scene(vec![monster("orc"), monster(&"x".repeat(length))]);
        for feeling in Feeling::ALL {
            let story = [Happens::Feels(0, feeling, 1)];
            let feels = at_the_end(&scene, &story, feeling, &[1]);
            assert_eq!(feels, [is_remembered], "{length}");
        }
    }
}

#[derive(Clone, Debug)]
struct Story {
    scene: Scene,
    happens: Vec<Happens>,
}

fn some_character(g: &mut Source, n: usize) -> Character {
    // Two may have the same name: monsters often do.
    let name = *g.pick(&["orc", "elf", "ann", "ben"]);
    let mut is = if n == 0 || g.bool_with(0.5) {
        monster(name)
    } else {
        // There is only one player of a name.
        Character {
            classes: g.int(1..=15),
            trust: if g.bool_with(0.4) { 51 } else { 0 },
            ..player(&format!("player{n}"))
        }
    };
    if is.is_monster() && g.bool_with(0.2) {
        is.body |= MonsterFlags::IMMORTAL.0.cast_signed();
    }
    is.sex = g.int(0..=2);
    is.alignment = g.int(-3..=3);
    is.vitals = of_race(g.int(0..=2));
    is
}

fn some_story(g: &mut Source) -> Story {
    let all: usize = g.int(2..=5);
    let characters: Vec<_> = (0..all).map(|n| some_character(g, n)).collect();
    let mut connections: Vec<_> = (0..all).map(Some).collect();
    connections.retain(|_| g.bool_with(0.7));
    let mut happens = Vec::new();
    // Somebody is hated or feared, and leaves and comes back.
    if g.bool_with(0.08)
        && let Some(player) = (1..all).find(|who| !characters[*who].is_monster())
    {
        happens.push(Happens::Feels(0, *g.pick(&Feeling::ALL), player));
        happens.extend([Happens::Leaves(player), Happens::Returns(player)]);
    }
    for _ in 0..g.int(1..=25) {
        let (who, whom) = (g.int(0..=all - 1), g.int(0..=all - 1));
        // Mostly the first one, so that there is more to forget.
        let who = if g.bool_with(0.6) { 0 } else { who };
        let feeling = *g.pick(&Feeling::ALL);
        happens.push(match g.int(0..=19) {
            0..=7 => Happens::Feels(who, feeling, whom),
            8 => Happens::Forgets(who, feeling, whom),
            9 | 10 => {
                let (what, most) = *g.pick(&[
                    (SEX, 2),
                    (RACE, 2),
                    (CLASS, 15),
                    (EVIL, 4),
                    (GOOD, 4),
                    (KIND, 5),
                    (3, 1),
                    (8, 1),
                ]);
                let least = if matches!(what, RACE | EVIL | GOOD) {
                    -4
                } else {
                    0
                };
                Happens::Dislikes(who, feeling, what, g.int(least..=most))
            }
            11 | 12 => Happens::Forgiven(whom),
            13..=15 => Happens::Paralysed(who, g.bool_with(0.6)),
            16 | 17 => Happens::Leaves(whom),
            _ => Happens::Returns(whom),
        });
    }
    let mut scene = scene(characters);
    scene.connections = connections;
    Story { scene, happens }
}

impl Story {
    /// Without what cannot happen: somebody who is away does nothing, only a player returns, and
    /// a player has no feelings.
    fn possible(&self) -> Vec<Happens> {
        let characters = &self.scene.land.characters;
        let mut there = vec![true; characters.len()];
        let mut happens = self.happens.clone();
        happens.retain(|what| match *what {
            Happens::Feels(who, _, whom) | Happens::Forgets(who, _, whom) => {
                there[who] && there[whom] && characters[who].is_monster()
            }
            Happens::Dislikes(who, ..) => there[who] && characters[who].is_monster(),
            Happens::Forgiven(who) | Happens::Paralysed(who, _) => there[who],
            Happens::Leaves(who) => std::mem::replace(&mut there[who], false),
            Happens::Returns(who) => {
                !characters[who].is_monster() && !std::mem::replace(&mut there[who], true)
            }
            _ => unreachable!("nobody hunts in these stories"),
        });
        happens
    }
}

/// After every step of the generated stories everybody hates and fears the same in both servers, in
/// person, by name and by what they are like, and the gods have read the same.
#[test]
fn hatred_and_fear_are_as_in_the_server() {
    let mut server = Server::new(program());
    let outcomes = [
        "one is forgotten and another is not",
        "somebody feels nothing while paralysed",
        "a player comes back and is known",
        "somebody is hated for what they are",
        "a god reads it",
        "the last one is forgotten",
    ];
    reaches(&outcomes, 1_000, some_story, move |story: Story| {
        let happens = story.possible();
        let told = both(&mut server, &story.scene, &happens);
        let mut ours = Ours::new(&story.scene);
        let mut paralysed = [false; 5];
        for (what, told) in happens.iter().zip(&told) {
            let people = |lines: &[String]| lines.iter().flat_map(|line| line.matches(':')).count();
            let before = people(&ours.feelings());
            ours.happens(*what);
            let after = people(&ours.feelings());
            let forgets = matches!(what, Happens::Forgiven(_) | Happens::Leaves(_));
            cover(forgets && 0 < after && after < before, outcomes[0]);
            cover(forgets && after == 0 && before > 0, outcomes[5]);
            if let Happens::Paralysed(who, is) = *what {
                paralysed[who] = is;
                let line = told.iter().find(|line| line.starts_with(&who.to_string()));
                cover(
                    is && line.is_some_and(|line| line.contains(':')),
                    outcomes[1],
                );
            }
            if let Happens::Returns(whom) = *what {
                let all = 0..story.scene.land.characters.len();
                let mut there = all.filter(|who| ours.is_there(*who));
                cover(there.any(|who| ours.feels(who, Hate, whom)), outcomes[2]);
            }
            if let Happens::Dislikes(who, feeling, ..) = *what {
                let all = 0..story.scene.land.characters.len();
                let mut there = all.filter(|who| ours.is_there(*who));
                cover(
                    there.any(|whom| ours.feels(who, feeling, whom)),
                    outcomes[3],
                );
            }
            cover(
                told.iter().any(|line| line.starts_with("read")),
                outcomes[4],
            );
        }
    });
}

/// Both do what spec/grudges.spock says, in runs that spock makes up.
#[test]
fn both_remember_as_the_model_does() {
    spock_test("spec/grudges.spock")
        .driver("grudges-driver", env!("CARGO_BIN_EXE_grudges-driver"))
        .env("MONSTERS", program())
        .gives(&[
            agrees("hatred_cpp"),
            agrees("fear_cpp"),
            agrees("hatred_rust"),
            agrees("fear_rust"),
            differs(
                "hatred_forgets_everybody",
                "Grudges::forgiven",
                &["memory", "would"],
            ),
        ]);
}
