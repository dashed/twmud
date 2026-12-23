//! What hit points make of a character's position: `rules::position` must answer as
//! `update_pos` in fight.c does.
//!
//! `drive/position.c` calls `update_pos` on a character and says what became of them.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use ephyra::prelude::*;
use ephyra::{BoxGen, Source, check, classify, gens};
use rules::position::{Condition, Position};

/// Every position, with its name in structs.h.
const POSITIONS: [(Position, &str); 10] = [
    (Position::Dead, "POSITION_DEAD"),
    (Position::MortallyWounded, "POSITION_MORTALLYW"),
    (Position::Incapacitated, "POSITION_INCAP"),
    (Position::Stunned, "POSITION_STUNNED"),
    (Position::Sleeping, "POSITION_SLEEPING"),
    (Position::Resting, "POSITION_RESTING"),
    (Position::Sitting, "POSITION_SITTING"),
    (Position::Fighting, "POSITION_FIGHTING"),
    (Position::Standing, "POSITION_STANDING"),
    (Position::Mounted, "POSITION_MOUNTED"),
];

/// One character in the C++ server.
struct Character {
    server: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Character {
    fn new() -> Character {
        static DRIVER: OnceLock<PathBuf> = OnceLock::new();
        let mut server = Command::new(DRIVER.get_or_init(|| driver("position", Build::Normal)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Character {
            input: server.stdin.take().unwrap(),
            output: BufReader::new(server.stdout.take().unwrap()),
            server,
        }
    }

    /// Put the character in this condition, and in a position or else the one that they are
    /// in, and call `update_pos`. The condition must stay; the position is returned.
    fn update(&mut self, position: Option<Position>, condition: Condition) -> Position {
        let name = position.map_or("-", |position| {
            let (_, name) = POSITIONS.iter().find(|(p, _)| *p == position).unwrap();
            name
        });
        let Condition {
            hit_points,
            paralysed,
            mounted,
        } = condition;
        let rest = format!("{hit_points} {} {}", paralysed as u8, mounted as u8);
        writeln!(self.input, "{name} {rest}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let (name, after) = line.trim_end().split_once(' ').expect("an answer");
        assert_eq!(after, rest, "update_pos changed the condition");
        let known = POSITIONS.iter().find(|(_, n)| *n == name);
        known.unwrap_or_else(|| panic!("no position: {line:?}")).0
    }
}

impl Drop for Character {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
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
    let mut character = Character::new();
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
    let mut character = Character::new();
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

/// What happens to a character between two calls of `update_pos`.
#[derive(Clone, Debug, PartialEq)]
enum Event {
    Hurt(i32),
    Healed(i32),
    Paralysed(bool),
    Mounted(bool),
    /// By a command, a spell or a fight, which the rule does not decide.
    Put(Position),
}

fn position() -> BoxGen<Position> {
    gens::pick_from(POSITIONS.map(|(position, _)| position).to_vec()).boxed()
}

fn events() -> BoxGen<Vec<Event>> {
    gens::vec(|g: &mut Source| match g.int(0..=9) {
        0..=2 => Event::Hurt(g.int(1..=12)),
        3..=5 => Event::Healed(g.int(1..=12)),
        6 => Event::Paralysed(g.bool()),
        7 => Event::Mounted(g.bool()),
        _ => Event::Put(g.draw(&position())),
    })
    .len(1..=40)
    .boxed()
}

/// One character in the server and one here go through the same events, each from the
/// position that its own side left it in.
#[test]
fn the_rule_agrees_with_the_server_through_a_history() {
    const GETS_UP: &str = "gets back on their feet";
    const RIDES_ON: &str = "gets up on their mount";
    const LIES: &str = "has hit points and cannot move";
    const SLEEPS: &str = "is healed and sleeps on";
    let mut character = Character::new();
    let config = Config::default().name("position").tests(2_000);
    let histories = (position(), gens::int(-12..=12), events());
    let report = check(&config, histories, |(start, hit_points, events)| {
        let mut condition = Condition {
            hit_points,
            paralysed: false,
            mounted: false,
        };
        let mut put = Some(start);
        let mut rule = start;
        for event in events {
            match event {
                Event::Hurt(points) => condition.hit_points -= points,
                Event::Healed(points) => condition.hit_points += points,
                Event::Paralysed(is) => condition.paralysed = is,
                Event::Mounted(is) => condition.mounted = is,
                Event::Put(position) => (put, rule) = (Some(position), position),
            }
            let before = rule;
            let server = character.update(put.take(), condition);
            rule = before.updated(condition);
            assert_eq!(rule, server, "{before:?}, then {event:?}: {condition:?}");

            let lay = before <= Position::Stunned;
            classify(lay && rule == Position::Standing, GETS_UP);
            classify(lay && rule == Position::Mounted, RIDES_ON);
            classify(lay && rule == before && condition.hit_points > 0, LIES);
            let healed = matches!(event, Event::Healed(_));
            classify(healed && rule == Position::Sleeping, SLEEPS);
        }
    });
    report.assert_passed();
    for seen in [GETS_UP, RIDES_ON, LIES, SLEEPS] {
        assert!(report.labels.contains_key(seen), "nobody {seen}");
    }
}
