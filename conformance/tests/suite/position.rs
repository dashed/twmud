//! What hit points make of a character's position: `rules::position` must answer as
//! `update_pos` in fight.c does, and both as spec/position.spock says. So must `update_pos` when
//! it asks the Rust rule, in the builds that `tw build --rules` makes.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use conformance::compile::{Build, driver, driver_with_rules_of};
use conformance::position::{Character, POSITIONS};
use conformance::repo;
use rules::position::{Condition, Position};
use rules_bridge::{REFUSED, rules_position};

use crate::spock_test;

/// The C++ rule as it was, the Rust rule in its place, and both of them.
const SERVERS: [Build; 3] = [Build::Normal, Build::Rust, Build::Both];

/// `drive/position.c`, which calls `update_pos` on a character and says what became of them,
/// with the objects of this server.
fn with(build: Build) -> &'static Path {
    static DRIVERS: Mutex<BTreeMap<Build, &'static Path>> = Mutex::new(BTreeMap::new());
    let mut drivers = DRIVERS.lock().unwrap_or_else(|e| e.into_inner());
    drivers
        .entry(build)
        .or_insert_with(|| Box::leak(driver("position", build).into_boxed_path()))
}

const fn condition(hit_points: i32, paralysed: bool, mounted: bool) -> Condition {
    Condition {
        hit_points,
        paralysed,
        mounted,
    }
}

/// The hit points at which the rule changes its mind, with their neighbours, and the ends.
fn hit_points() -> impl Iterator<Item = i32> {
    (-12..=2).chain([i32::MIN, i32::MAX])
}

/// Characters in each position and condition that the rule tells apart, at the first and the
/// last hit points of each part of it, and what `update_pos` made of them in the original game.
#[test]
fn each_part_of_the_rule_is_as_in_the_original() {
    use Position::*;
    const PARALYSED: u8 = 1;
    const ON_A_MOUNT: u8 = 2;
    let cases = [
        // Who is hurt this badly is in that position, whatever they did before.
        (Standing, i32::MIN, 0, Dead),
        (Standing, -11, 0, Dead),
        (Standing, -10, 0, MortallyWounded),
        (Standing, -6, 0, MortallyWounded),
        (Standing, -5, 0, Incapacitated),
        (Standing, -3, 0, Incapacitated),
        (Standing, -2, 0, Stunned),
        (Mounted, 0, ON_A_MOUNT, Stunned),
        // Healing does not wake a sleeper, nor does it look at what else they are.
        (Sleeping, 1, 0, Sleeping),
        (Sleeping, i32::MAX, PARALYSED | ON_A_MOUNT, Sleeping),
        (Fighting, 1, ON_A_MOUNT, Fighting),
        (Standing, 1, PARALYSED, Standing),
        // Who lay there gets up, the dead too, unless they cannot move.
        (Stunned, 1, 0, Standing),
        (Dead, 1, 0, Standing),
        (Stunned, 1, ON_A_MOUNT, Mounted),
        (Stunned, 1, PARALYSED | ON_A_MOUNT, Stunned),
        (Dead, 1, PARALYSED, Stunned),
    ];
    let mut servers = SERVERS.map(|build| (build, Character::new(with(build))));
    for (position, hit_points, flags, expected) in cases {
        let condition = condition(hit_points, flags & PARALYSED != 0, flags & ON_A_MOUNT != 0);
        for (build, character) in &mut servers {
            let server = character.update(Some(position), condition);
            assert_eq!(
                server, expected,
                "update_pos of {build:?}: {position:?}, {condition:?}"
            );
        }
        let rule = position.updated(condition);
        assert_eq!(rule, expected, "the rule: {position:?}, {condition:?}");
    }
}

#[test]
fn the_rule_agrees_with_every_server_in_every_case() {
    let mut servers = SERVERS.map(|build| (build, Character::new(with(build))));
    let mut cases = 0;
    let mut wrong = Vec::new();
    for hit_points in hit_points() {
        for (position, _) in POSITIONS {
            for (paralysed, mounted) in [(false, false), (false, true), (true, false), (true, true)]
            {
                let condition = condition(hit_points, paralysed, mounted);
                let rule = position.updated(condition);
                cases += 1;
                for (build, character) in &mut servers {
                    let server = character.update(Some(position), condition);
                    if rule != server {
                        wrong.push(format!(
                            "{position:?}, {condition:?}: {rule:?}, not {server:?} as {build:?}"
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(cases, 680);
    let first = &wrong[..wrong.len().min(10)];
    assert!(wrong.is_empty(), "{} wrong: {first:#?}", wrong.len());
}

/// Three monsters of the world have position 10, and structs.h stops at 9. The server lets such
/// a number be while they have hit points, and so must every build.
#[test]
fn a_position_that_does_not_exist_is_left_alone() {
    let mut servers = SERVERS.map(|build| (build, Character::new(with(build))));
    for number in ["10", "11", "127"] {
        for hit_points in hit_points() {
            for (paralysed, mounted) in [(false, false), (false, true), (true, false), (true, true)]
            {
                let condition = condition(hit_points, paralysed, mounted);
                let [cpp, rust, both] = servers
                    .each_mut()
                    .map(|(_, character)| character.ask(number, condition).unwrap());
                assert_eq!((&rust, &both), (&cpp, &cpp), "{number}, {condition:?}");
                assert_eq!(
                    cpp == number,
                    hit_points > 0,
                    "{cpp}: {number}, {condition:?}"
                );
            }
        }
    }
}

/// What no character has gets no answer from Rust, and the server then stops. It does not fall
/// back on the C++ rule, which has an answer for a negative position too.
#[test]
fn what_no_character_has_stops_the_server() {
    for (position, paralysed, mounted) in [(-1, 0, 0), (i32::MIN, 1, 1), (8, 0x4000, 0), (8, 0, -1)]
    {
        for hit_points in hit_points() {
            let answer = rules_position(position, hit_points, paralysed, mounted);
            assert_eq!(answer, REFUSED, "{position}, {paralysed}, {mounted}");
        }
    }
    let whole = condition(1, false, false);
    let ask = |build| Character::new(with(build)).ask("-1", whole);
    assert_eq!(ask(Build::Normal), Ok("POSITION_STANDING".to_owned()));
    for build in [Build::Rust, Build::Both] {
        let ended = ask(build).expect_err("an answer");
        assert_eq!(ended.signal(), Some(libc::SIGABRT), "{build:?}: {ended}");
    }
}

/// A mistake in the rule or on the way to it stops the server that asks both, at the first
/// character for whom it matters, and not before.
#[test]
fn a_wrong_rule_is_noticed_by_the_server_that_asks_both() {
    for (what, file, right, wrong, fine, not_fine) in [
        (
            "dead one hit point early",
            "src/position.rs",
            "..=-11 => Position::Dead,\n            -10..=",
            "..=-10 => Position::Dead,\n            -9..=",
            condition(-9, false, false),
            condition(-10, false, false),
        ),
        (
            "the mount turned round",
            "bridge/src/lib.rs",
            "        mounted,\n    });",
            "        mounted: !mounted,\n    });",
            condition(-2, false, true),
            condition(1, false, true),
        ),
    ] {
        let checkout = conformance::scratch("wrong-rule");
        let copied = Command::new("cp")
            .arg("-R")
            .arg(repo().join("rules"))
            .arg(checkout.join("rules"))
            .status();
        assert!(copied.unwrap().success());
        let file = checkout.join("rules").join(file);
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text.matches(right).count(), 1, "{what}: {right}");
        fs::write(&file, text.replace(right, wrong)).unwrap();

        let program = driver_with_rules_of(&checkout, "position", Build::Both);
        let mut character = Character::new(&program);
        let answer = character.ask("POSITION_STUNNED", fine);
        assert!(answer.is_ok(), "{what}: {answer:?}");
        let ended = character.ask("POSITION_STUNNED", not_fine);
        let ended = ended.expect_err(what);
        assert_eq!(ended.signal(), Some(libc::SIGABRT), "{what}: {ended}");
        fs::remove_dir_all(&checkout).unwrap();
    }
}

/// `spock test` makes up histories from spec/position.spock, in which a character is hurt,
/// healed, paralysed, mounted or put in a position, and compares every step.
#[test]
fn both_do_what_the_spec_says() {
    let driver = concat!("position-driver=", env!("CARGO_BIN_EXE_position-driver"));
    let results = spock_test("spec/position.spock", |spock| {
        spock
            .args(["--entry-bin", driver])
            .env("UPDATE_POS", with(Build::Normal));
    });
    let expected = [
        ("position_cpp", "ok"),
        ("position_rust", "ok"),
        ("position_off_by_one", "diverges"),
    ];
    assert_eq!(
        results,
        expected.map(|(name, result)| (name.into(), result.into()))
    );
}
