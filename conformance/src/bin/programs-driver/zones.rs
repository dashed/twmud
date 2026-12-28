//! The shipped programs for the school and the flag game. Complete both
//! turns from the same start. A step replays all the earlier commands in this visit.

use std::cell::RefCell;
use std::rc::Rc;

use conformance::programs::both::Both;
use conformance::programs::host::Survivor;
use conformance::programs::play::{Fire, Hex, Request, from_hex};
use conformance::steps;
use serde_json::{Value, json};

use super::Server;

struct Visit {
    visitor: String,
    colour: String,
    death: &'static str,
    arena: &'static str,
    room: i64,
    experience: i64,
    healthy: bool,
    rested: bool,
    looks: usize,
}

impl Visit {
    fn empty() -> Self {
        Self {
            visitor: "Away".into(),
            colour: "Unassigned".into(),
            death: "Unasked",
            arena: "Unasked",
            room: 0,
            experience: 0,
            healthy: false,
            rested: false,
            looks: 0,
        }
    }

    fn state(&self) -> Value {
        json!({
            "visitor": self.visitor, "colour": self.colour,
            "death": self.death, "arena": self.arena,
            "room": self.room, "experience": self.experience,
            "healthy": self.healthy, "rested": self.rested, "looks": self.looks,
        })
    }

    fn step(
        &mut self,
        both: &mut Both,
        server: &Server,
        mixes: bool,
        action: &str,
        args: &[&str],
    ) -> bool {
        let waiting = self.visitor != "Away" && self.death == "Unasked";
        match (action, args) {
            ("comes", [who]) if self.visitor == "Away" && *who != "Away" => {
                self.visitor = (*who).to_owned();
                self.room = self.starts().0;
                self.experience = 17;
            }
            ("joins", [team]) if waiting && self.visitor == "OnField" && self.colour != *team => {
                self.colour = (*team).to_owned();
            }
            ("falls", []) if waiting => self.ask(both, server, false, false),
            ("rises", []) if self.death == "Agrees" && self.arena == "Unasked" => {
                self.ask(both, server, true, mixes);
            }
            ("anew", []) if self.death == "Declines" || self.arena != "Unasked" => {
                *self = Self::empty();
            }
            _ => return false,
        }
        true
    }

    fn starts(&self) -> (i64, i64) {
        match self.visitor.as_str() {
            "Young" => (1800, 10),
            "Older" => (1800, 11),
            "InTown" => (3001, 10),
            "OnField" => (33300, 20),
            _ => unreachable!(),
        }
    }

    fn ask(&mut self, both: &mut Both, server: &Server, rises: bool, mixes: bool) {
        let (room, level) = self.starts();
        let mut history = vec![
            Request::Player {
                name: "anna",
                room,
                sex: 1,
                level,
            },
            Request::Set(1, "exp", "17".into()),
            Request::Set(1, "hit", "1".into()),
            Request::Set(1, "mana", "1".into()),
        ];
        if self.colour != "Unassigned" {
            let team = match self.colour.as_str() {
                "Red" if !mixes => "red",
                "Red" | "Blue" => "blue",
                _ => unreachable!(),
            };
            let value = format!("1:{}", Hex(team.as_bytes()));
            history.push(Request::Variable("c1".into(), "ctf_team".into(), value));
        }
        history.push(Request::Fire(Fire::Who("zdeath", 1)));
        if rises {
            history.push(Request::Fire(Fire::Who("zarena", 1)));
        }
        let (now, lines) = match server {
            Server::Cpp => {
                let lines = both.play(1, &history);
                (Survivor::from_trace(1, &lines), lines)
            }
            Server::Rust { .. } => {
                let did = Rc::new(RefCell::new(Vec::new()));
                let notes = did.clone();
                let now = both.in_rust(1, &history, |host| host.noting(notes).survivor(1));
                (now, did.take())
            }
        };
        let mut replies = lines.iter().filter_map(|line| line.strip_prefix("< "));
        let mut reply = || match replies.next() {
            Some("0") => "Declines",
            Some("1") => "Agrees",
            other => panic!("unexpected answer {other:?}"),
        };
        let death = reply();
        if rises {
            assert_eq!(death, self.death);
            self.arena = reply();
        } else {
            self.death = death;
        }
        assert!(replies.next().is_none());
        self.room = now.room;
        self.experience = now.experience;
        assert!(now.max_hit > 1 && now.max_mana > 1);
        assert!(now.hit == 1 || now.hit == now.max_hit);
        assert!(now.mana == 1 || now.mana == now.max_mana);
        self.healthy = now.hit == now.max_hit;
        self.rested = now.mana == now.max_mana;
        self.looks = lines
            .iter()
            .filter_map(|line| line.strip_prefix("? command 1 1 "))
            .filter(|text| from_hex(text).trim_ascii() == b"look")
            .count();
    }
}

pub(super) fn serve(server: Server, mixes: bool) {
    let path = std::env::var_os("PROGRAMS").expect("PROGRAMS is not set");
    let mut both = Both::start(path.as_ref());
    let mut visit = Visit::empty();
    steps::serve(|step| {
        let took = match step {
            None => {
                visit = Visit::empty();
                true
            }
            Some((action, args)) => visit.step(&mut both, &server, mixes, action, args),
        };
        (took, visit.state())
    });
}
