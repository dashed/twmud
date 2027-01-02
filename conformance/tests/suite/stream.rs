//! Refresh and late operations on one admitted game.

use crate::{not_in_the_model, spock_test};
use conformance::spock::{agrees, differs};
use serde_json::json;
use std::time::{Duration, Instant};

#[path = "../../../runner/src/web/lease.rs"]
mod lease;
use lease::Lease;

#[test]
fn a_turn_accepts_its_commands_in_order() {
    spock_test("spec/stream.spock")
        .driver("stream-driver", env!("CARGO_BIN_EXE_stream-driver"))
        .gives(&[
            agrees("game_stream"),
            differs("late_close", "Stream::detach", &["writer"]),
            differs("late_command", "Stream::claim", &["accepted", "seen"]),
            differs("skips_first", "Stream::claim", &["accepted", "seen"]),
        ]);
}

#[test]
fn the_deadline_wins_even_between_sweeps() {
    enum Step {
        Attach(u64),
        Detach(u64),
        Sweep,
        Race(u64),
        Finish,
    }
    use Step::*;
    let observe = |game: &mut Lease, now| {
        let ended = game.expire(now);
        let writer = (1..=3).find(|turn| game.owns(*turn)).unwrap_or(0);
        json!({"writer": writer, "ended": ended})
    };
    let half = Duration::from_secs(30);
    for edge in [Sweep, Race(3), Finish] {
        let mut game = Lease::new();
        let mut now = Instant::now();
        let mut trace = vec![json!({"state": observe(&mut game, now)})];
        for step in [
            Detach(1),
            Sweep,
            Attach(2),
            Detach(1),
            Detach(2),
            Sweep,
            Detach(2),
            Detach(1),
            edge,
        ] {
            let mut row = match step {
                Attach(turn) => {
                    game.attach(turn, now);
                    json!({"action": "Attach", "params": [turn]})
                }
                Detach(turn) => {
                    game.detach(turn, now);
                    json!({"action": "Detach", "params": [turn]})
                }
                Sweep => {
                    now += half;
                    json!({"action": "Sweep"})
                }
                Race(turn) => {
                    // This refresh arrives at the deadline before the next poll.
                    now += half;
                    game.attach(turn, now);
                    json!({"action": "Race", "params": [turn]})
                }
                Finish => {
                    game.finish();
                    json!({"action": "Finish"})
                }
            };
            row["state"] = observe(&mut game, now);
            trace.push(row);
        }
        assert_eq!(not_in_the_model("lease/Lease", &[], &trace), None);
        assert!(!game.attach(3, now));
        assert!(!game.claim(3, 1));

        // A writer that slipped in at the end must fail on that observation.
        trace.last_mut().unwrap()["state"] = json!({"writer": 3, "ended": false});
        assert_eq!(
            not_in_the_model("lease/Lease", &[], &trace),
            Some(trace.len())
        );
    }
}
