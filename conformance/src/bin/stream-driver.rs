//! Drive one admitted game through spec/stream.spock. Refresh and command
//! ordering run at a fixed instant. The deadline has its own timed chart.

use std::io::{BufRead, Write};
use std::time::Instant;

use serde_json::{Value, json};

#[path = "../../../runner/src/web/lease.rs"]
mod lease;
use lease::Lease;

// Probe the three possible turns. Zero denotes the absence of a writer.
fn writer(lease: &Lease) -> u64 {
    let mut owners = (1..=3).filter(|&turn| lease.owns(turn));
    let turn = owners.next().unwrap_or(0);
    assert!(owners.next().is_none());
    turn
}

fn main() {
    let fault = std::env::args().nth(1).unwrap_or_default();
    let mut game = Lease::new();
    let mut latest = 0;
    let mut seen = Vec::new();
    let now = Instant::now();
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let op = request["op"].as_str().unwrap();
        if op == "quit" {
            break;
        }
        let args = &request["args"];
        let accepted = if op == "reset" {
            game = Lease::new();
            true
        } else {
            let current = writer(&game);
            let turn = args[0].as_u64().unwrap_or(0);
            let stale = turn > 0 && turn < current;
            match request["action"].as_str().unwrap() {
                "Stream::attach" => game.attach(turn, now),
                "Stream::detach" => {
                    let old = stale && fault == "--late-close";
                    game.detach(if old { current } else { turn }, now);
                    false
                }
                "Stream::claim" => {
                    let old = stale && fault == "--late-command";
                    let mut ordinal = args[1].as_u64().unwrap();
                    if fault == "--skip-first" && ordinal == 2 {
                        ordinal = 1;
                    }
                    game.claim(if old { current } else { turn }, ordinal)
                }
                "Stream::finish" => {
                    game.finish();
                    false
                }
                other => panic!("unknown stream action {other}"),
            }
        };
        let ended = game.expire(now);
        let owner = writer(&game);
        // Keep only successful observations. Never inspect the private
        // turn or counter to find out what should be accepted next.
        if accepted {
            if request["action"] == "Stream::claim" {
                seen.push(args[1].as_u64().unwrap());
            } else {
                latest = owner;
                seen.clear();
            }
        }
        let state = json!({
            "writer": owner, "ended": ended, "accepted": accepted, "latest": latest, "seen": seen,
        });
        let reply = if op == "reset" {
            json!({"state": state})
        } else {
            json!({"state": state, "outcome": "took"})
        };
        writeln!(out, "{reply}").unwrap();
        out.flush().unwrap();
    }
}
