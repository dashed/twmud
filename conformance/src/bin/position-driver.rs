//! Lets `spock test` drive the rule for a character's position: the driver for the tests in
//! spec/position.spock.
//!
//! With `--cpp` it asks `update_pos` in the server's own objects, through the program that
//! `UPDATE_POS` names (`drive/position.c`), and with `--rust` it asks `rules::position`.
//! `--off-by-one` is the Rust rule for somebody who has one hit point less than they have,
//! which spock must notice.

use std::io::{BufRead, Write};

use conformance::position::{Character, POSITIONS};
use rules::position::{Condition, Position};
use serde_json::{Value, json};

fn main() {
    let mode = std::env::args()
        .nth(1)
        .expect("--cpp, --rust or --off-by-one");
    let mut server = (mode == "--cpp").then(|| {
        let program = std::env::var_os("UPDATE_POS").expect("UPDATE_POS is not set");
        Character::new(program.as_ref())
    });
    let mut rule = |position: Position, condition: Condition| match (&mut server, mode.as_str()) {
        (Some(server), _) => server.update(Some(position), condition),
        (None, "--rust") => position.updated(condition),
        (None, "--off-by-one") => position.updated(Condition {
            hit_points: condition.hit_points - 1,
            ..condition
        }),
        (None, _) => panic!("no such rule: {mode}"),
    };
    let start = Condition {
        hit_points: 1,
        paralysed: false,
        mounted: false,
    };
    let (mut position, mut condition) = (Position::Standing, start);
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let args = &request["args"];
        match (request["op"].as_str(), request["action"].as_str()) {
            (Some("reset"), _) => (position, condition) = (Position::Standing, start),
            (Some("step"), Some("State::change")) => {
                condition = Condition {
                    hit_points: args[0].as_i64().unwrap().try_into().unwrap(),
                    paralysed: args[1].as_bool().unwrap(),
                    mounted: args[2].as_bool().unwrap(),
                };
                position = rule(position, condition);
            }
            (Some("step"), Some("State::put")) => {
                let name = args[0].as_str().unwrap();
                let chosen = POSITIONS.iter().find(|(p, _)| format!("{p:?}") == name);
                position = rule(chosen.unwrap().0, condition);
            }
            (Some("quit"), _) => break,
            _ => panic!("no such request: {request}"),
        }
        let state = json!({
            "position": format!("{position:?}"),
            "hit_points": condition.hit_points,
            "paralysed": condition.paralysed,
            "mounted": condition.mounted,
        });
        println!("{}", json!({"outcome": "took", "state": state}));
        std::io::stdout().flush().unwrap();
    }
}
