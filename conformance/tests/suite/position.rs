//! What hit points make of a character's position: `rules::position` must answer as
//! `update_pos` in fight.c does, and both as spec/position.spock says.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::position::{Character, POSITIONS};
use conformance::repo;
use rules::position::{Condition, Position};
use serde_json::Value;

/// `drive/position.c`, which calls `update_pos` on a character and says what became of them.
fn cpp() -> &'static Path {
    static DRIVER: OnceLock<PathBuf> = OnceLock::new();
    DRIVER.get_or_init(|| driver("position", Build::Normal))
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
    let mut character = Character::new(cpp());
    for (position, hit_points, flags, expected) in cases {
        let condition = Condition {
            hit_points,
            paralysed: flags & PARALYSED != 0,
            mounted: flags & ON_A_MOUNT != 0,
        };
        let server = character.update(Some(position), condition);
        assert_eq!(server, expected, "update_pos: {position:?}, {condition:?}");
        let rule = position.updated(condition);
        assert_eq!(rule, expected, "the rule: {position:?}, {condition:?}");
    }
}

#[test]
fn the_rule_agrees_with_the_server_in_every_case() {
    let mut character = Character::new(cpp());
    let mut cases = 0;
    let mut wrong = Vec::new();
    for hit_points in (-12..=2).chain([i32::MIN, i32::MAX]) {
        for (position, _) in POSITIONS {
            for (paralysed, mounted) in [(false, false), (false, true), (true, false), (true, true)]
            {
                let condition = Condition {
                    hit_points,
                    paralysed,
                    mounted,
                };
                let server = character.update(Some(position), condition);
                let rule = position.updated(condition);
                cases += 1;
                if rule != server {
                    wrong.push(format!(
                        "{position:?}, {condition:?}: {rule:?}, not {server:?}"
                    ));
                }
            }
        }
    }
    assert_eq!(cases, 680);
    let first = &wrong[..wrong.len().min(10)];
    assert!(wrong.is_empty(), "{} wrong: {first:#?}", wrong.len());
}

/// `spock test` makes up histories from spec/position.spock, in which a character is hurt,
/// healed, paralysed, mounted or put in a position, and compares every step.
#[test]
fn both_do_what_the_spec_says() {
    let output = Command::new("spock")
        .current_dir(repo())
        .args(["test", "spec/position.spock", "--json", "--entry-bin"])
        .arg(concat!(
            "position-driver=",
            env!("CARGO_BIN_EXE_position-driver")
        ))
        .env("UPDATE_POS", cpp())
        .output()
        .expect("run spock, version 0.18: these tests need it on the PATH");
    let text = String::from_utf8_lossy(&output.stdout);
    let report: Vec<Value> = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{e}\n{text}\n{}", String::from_utf8_lossy(&output.stderr)));
    let seen: Vec<_> = report
        .iter()
        .map(|test| {
            (
                test["name"].as_str().unwrap(),
                test["actual"].as_str().unwrap(),
            )
        })
        .collect();
    let expected = [
        ("position_cpp", "ok"),
        ("position_rust", "ok"),
        ("position_off_by_one", "diverges"),
    ];
    assert_eq!(seen, expected, "{text}");
}
