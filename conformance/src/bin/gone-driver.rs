//! Lets `spock test` take people and items out of the C++ server while programs run: the driver
//! for the tests in spec/gone.spock.
//!
//! `--cpp` plays each step with the server's own functions, in `drive/gone.c`. With `--unguarded`
//! the server forgets, before somebody is taken out a second time, that they have left, and with
//! `--open` before somebody is put into a room or a fight: spock must notice both.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::process::Command;

use conformance::compile::{Build, driver};
use conformance::drive::{Program, numbers};
use conformance::repo;
use serde_json::{Value, json};

/// Those of the model `gone`, and what they are.
const THINGS: [(&str, &str); 3] = [("guard", "monster"), ("loaf", "item"), ("anna", "player")];

#[derive(PartialEq)]
enum Mistake {
    /// Who has left is taken out again.
    Unguarded,
    /// Who has left is put into a room or a fight.
    Open,
}

struct Game {
    server: Program,
    /// What it does not look at: a deliberate mistake.
    mistake: Option<Mistake>,
    /// Who came, in this order: their numbers in the server.
    came: Vec<&'static str>,
    /// What the server said last: how many programs run, whether the log says that somebody who has
    /// left would do something, and five numbers for each thing.
    state: Vec<i64>,
    began: usize,
}

impl Game {
    fn new(mistake: Option<Mistake>) -> Game {
        // With the sanitizers, so that memory that is given back twice ends the program.
        let mut server = Command::new(driver("gone", Build::Sanitize));
        server
            .current_dir(repo().join("lib"))
            .env("ASAN_OPTIONS", "detect_leaks=0:alloc_dealloc_mismatch=0");
        Game {
            server: Program::start(&mut server),
            mistake,
            came: Vec::new(),
            state: vec![0, 0],
            began: 0,
        }
    }

    fn reset(&mut self) {
        assert_eq!(self.server.ask("end"), "over");
        self.came.clear();
        self.state = vec![0, 0];
        self.began = 0;
    }

    fn tell(&mut self, step: &str) {
        self.state = numbers(&self.server.ask(step));
    }

    fn running(&self) -> i64 {
        self.state[0]
    }

    /// Whether this one is in the game and in anything there, how often in the list, how often
    /// freed, and whether the log has said that they would do something when they had left.
    fn of(&self, name: &str) -> Option<(usize, [i64; 5])> {
        let number = self.came.iter().position(|came| *came == name)?;
        let at = 2 + 5 * number;
        Some((number, self.state[at..at + 5].try_into().unwrap()))
    }

    fn state(&self) -> Value {
        let (mut here, mut inside, mut menu) = (Vec::new(), Vec::new(), Vec::new());
        let mut told = Vec::new();
        let (mut kept, mut freed) = (BTreeMap::new(), BTreeMap::new());
        for (name, kind) in THINGS {
            let known = self.of(name);
            let [is_here, is_inside, in_list, given_back, was_told] =
                known.map_or([0; 5], |(_, state)| state);
            if is_here > 0 {
                here.push(name);
            } else if known.is_some() && kind == "player" {
                menu.push(name);
            }
            if is_inside > 0 {
                inside.push(name);
            }
            if was_told > 0 {
                told.push(name);
            }
            kept.insert(name, in_list);
            freed.insert(name, given_back);
        }
        json!({
            "here": here,
            "inside": inside,
            "kept": kept,
            "freed": freed,
            "menu": menu,
            "depth": self.running(),
            "said": self.state[1] > 0,
            "told": told,
        })
    }

    /// Whether the server can do that now. What it cannot do is not in the game: the main loop
    /// waits for the programs, and nothing has a pointer to memory that was given back.
    fn step(&mut self, action: &str, argument: &Value) -> bool {
        let name = argument.as_str().unwrap_or_default();
        let known = self.of(name);
        let outside = self.running() == 0;
        let player = THINGS.contains(&(name, "player"));
        match (action, known) {
            ("Game::come", None) => {
                let (name, kind) = THINGS.into_iter().find(|(n, _)| *n == name).unwrap();
                self.came.push(name);
                self.tell(&format!("come {kind}"));
            }
            ("Game::enter", Some((number, [0, ..]))) if outside && player => {
                self.tell(&format!("enter {number}"));
            }
            ("Game::leave", Some((number, [1, ..]))) => self.tell(&format!("leave {number}")),
            ("Game::leave_again", Some((number, [0, _, in_list, ..]))) if in_list > 0 || player => {
                if self.mistake == Some(Mistake::Unguarded) {
                    self.tell(&format!("forget {number}"));
                }
                self.tell(&format!("leave {number}"));
            }
            ("Game::put_back", Some((number, [0, _, in_list, ..]))) if in_list > 0 || player => {
                if self.mistake == Some(Mistake::Open) {
                    self.tell(&format!("forget {number}"));
                }
                self.tell(&format!("put {number}"));
            }
            ("Game::begin", _) if self.running() < 3 => {
                self.began += 1;
                let language = ["new", "old"][self.began % 2];
                self.tell(&format!("begin {language}"));
            }
            ("Game::finish", _) if !outside => self.tell("finish"),
            ("Game::pulse_ends", _) if outside => self.tell("pulse"),
            _ => return false,
        }
        true
    }
}

fn main() {
    let mistake = match std::env::args().nth(1).as_deref() {
        Some("--cpp") => None,
        Some("--unguarded") => Some(Mistake::Unguarded),
        Some("--open") => Some(Mistake::Open),
        _ => panic!("--cpp, --unguarded or --open"),
    };
    let mut game = Game::new(mistake);
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let done = match request["op"].as_str() {
            Some("reset") => {
                game.reset();
                true
            }
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                game.step(action, &request["args"][0])
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        };
        let outcome = if done { "took" } else { "refused" };
        println!("{}", json!({"outcome": outcome, "state": game.state()}));
        std::io::stdout().flush().unwrap();
    }
}
