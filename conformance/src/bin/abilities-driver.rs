//! Lets `spock test` give a monster turns with what it can do, one after the other: the driver for the
//! tests in spec/abilities.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `MONSTERS` names
//! (`drive/monsters.c`), and with `--rust` the world of `game`. The monster is a good one of level
//! 125 with the procedure `generic_paladin`, alone in a field.
//!
//! What a turn comes to is chance. So for each step that the model picks, the same turn is had again with
//! other random numbers until that is what comes of it. If it never does, the step is refused.
//!
//! `--pays-twice` is the Rust one with a mistake that spock must notice.

use std::io::{BufRead, Write};

use conformance::land::{Character, Land, Room};
use conformance::monsters::abilities::{ALL, Happens};
use conformance::monsters::{Ours, Server, Turns};
use conformance::movement::flag::ACT_ISNPC;
use conformance::telling::Scene;
use game::skills::Skill;
use game::world::flags::MoreAffectFlags;
use serde_json::{Value, json};

/// `TIMES` and `MOST` of the model.
const TIMES: u64 = 3;
const MOST: i64 = 60;

/// How often a turn is had again. A spell fails one time in eleven, so that this is more than enough.
const TRIES: u32 = 200;

const LEVEL: i64 = 125;

/// Enough for each of the cures.
const WOUNDS: i32 = 400;

const FIELD: i64 = 2;
const SITTING: i64 = 6;
const STANDING: i64 = 8;

enum Driven {
    Cpp(Server),
    Rust(Box<Ours<'static>>),
}

struct Driver {
    driven: Driven,
    pays_twice: bool,
    needs: Vec<String>,
    befalls: u64,
    mana: i64,
    sits: bool,
    had: i64,
    /// What it did in its last turn, as the model has it.
    took: Value,
}

/// What a turn has come to.
#[derive(Debug, PartialEq, Eq)]
struct Turn {
    /// The number of the spell or skill that went off.
    did: Option<i64>,
    /// The procedure says that this was the turn.
    acted: bool,
    mana: i64,
    position: i64,
}

impl Driver {
    fn needs(&self, need: &str) -> bool {
        self.needs.iter().any(|one| one == need)
    }

    /// The monster as it is now.
    fn scene(&self) -> &'static Scene {
        let shields = [
            ("Slow", MoreAffectFlags::MOVESHIELD),
            ("Weak", MoreAffectFlags::ENERGYSHIELD),
        ];
        let has = shields.iter().filter(|(need, _)| !self.needs(need));
        let poison = self
            .needs("Poisoned")
            .then_some(Skill::Poison.number() as i16);
        let monster = Character {
            room: Some(0),
            words: "guard".into(),
            name: "a guard".into(),
            body: ACT_ISNPC,
            level: LEVEL,
            alignment: 1000,
            position: if self.sits { SITTING } else { STANDING },
            at_rest: STANDING,
            hit_points: Some(1000),
            most_hit_points: 1000,
            more: has.fold(0, |all, (_, shield)| all | shield.0.cast_signed()),
            under: poison.into_iter().collect(),
            ..Character::default()
        };
        let mut land = Land {
            rooms_before: 3_000,
            rooms: vec![Room {
                sector: FIELD,
                ..Room::default()
            }],
            characters: vec![monster],
            ..Land::default()
        };
        land.ask_monsters();
        // A test has some hundred of them.
        Box::leak(Box::new(Scene {
            land,
            ..Scene::default()
        }))
    }

    fn paladin() -> usize {
        let is = |(name, _): &(String, _)| name == "generic_paladin";
        ALL.iter().position(is).expect("it is there")
    }

    fn happens(&mut self, what: Happens) {
        match &mut self.driven {
            Driven::Cpp(server) => server.is_able(what),
            Driven::Rust(ours) => ours.is_able(what),
        }
    }

    fn lay_out(&mut self) -> &'static Scene {
        let scene = self.scene();
        match &mut self.driven {
            Driven::Cpp(server) => server.lay_out(scene),
            Driven::Rust(ours) => **ours = Ours::new(scene),
        }
        self.happens(Happens::Begins {
            who: 0,
            with: Driver::paladin(),
        });
        self.has_left(if self.needs("Wounded") { WOUNDS } else { 0 });
        scene
    }

    fn has_left(&mut self, lost: i32) {
        self.happens(Happens::Left {
            who: 0,
            lost,
            mana: self.mana as i16,
            movement: 100,
        });
    }

    fn turn(&mut self, scene: &Scene, seed: u32) -> Turn {
        let turns = Turns {
            procedures: vec![None],
            seed,
            ..Turns::default()
        };
        match &mut self.driven {
            Driven::Cpp(server) => server.prepare(scene, &turns),
            Driven::Rust(ours) => ours.prepare(&turns),
        }
        self.happens(Happens::Acts {
            who: 0,
            with: Driver::paladin(),
            in_a_round: false,
        });
        let (lines, able) = match &mut self.driven {
            Driven::Cpp(server) => (server.hunters(), server.able(0)),
            Driven::Rust(ours) => (ours.hunters(), ours.able(0)),
        };
        let number = |start: &str| {
            let line = lines.iter().find_map(|line| line.strip_prefix(start))?;
            line.split(' ').next()?.parse().ok()
        };
        let turn = Turn {
            did: number("sets-off-"),
            acted: lines.iter().any(|line| line.starts_with("acted")),
            mana: able.mana[0],
            position: number("0 is ").expect("it is there"),
        };
        if self.pays_twice && turn.did.is_some() {
            return Turn {
                mana: 2 * turn.mana - self.mana,
                ..turn
            };
        }
        turn
    }

    /// It has the same turn until this comes of it. Its mana afterwards.
    fn comes_to(&mut self, does: impl Fn(&Turn) -> bool) -> Option<i64> {
        let scene = self.lay_out();
        for seed in 1..=TRIES {
            let turn = self.turn(scene, seed);
            if does(&turn) {
                return Some(turn.mana);
            }
            // Nothing else is ever different after a turn that is had again.
            if turn.position != if self.sits { SITTING } else { STANDING } {
                return None;
            }
            self.has_left(0);
        }
        None
    }

    /// Something has befallen it, if that can be.
    fn befalls(&mut self, can: bool, is: impl FnOnce(&mut Driver)) -> bool {
        if !can || self.befalls == 0 {
            return false;
        }
        is(self);
        self.befalls -= 1;
        self.afterwards();
        true
    }

    fn afterwards(&mut self) {
        self.had = self.mana;
        self.took = Value::Null;
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        match action {
            "suffers" => {
                let need = args[0].as_str().expect("one with a name").to_string();
                let can = !self.needs(&need);
                self.befalls(can, |this| this.needs.push(need))
            }
            "sits_down" => self.befalls(!self.sits, |this| this.sits = true),
            "has_left" => {
                self.mana = args[0].as_i64().unwrap();
                self.afterwards();
                true
            }
            "stands_up" => {
                let mana = self.mana;
                let is_up = |turn: &Turn| {
                    turn.position == STANDING
                        && turn.acted
                        && turn.did.is_none()
                        && turn.mana == mana
                };
                let does = self.sits && self.comes_to(is_up).is_some();
                self.sits &= !does;
                if does {
                    self.afterwards();
                }
                does
            }
            "does_nothing" => {
                let does = self.comes_to(|turn| !turn.acted).is_some();
                if does {
                    self.afterwards();
                }
                does
            }
            "turn" => {
                let (what, came_off) = (&args[0], args[1].as_bool().unwrap());
                let number = what["number"].as_i64().unwrap();
                let price = what["price"].as_i64().unwrap();
                let before = self.mana;
                // Which one has failed, only its price says. So it has to be the one that could go off.
                let mut comes_to = self.comes_to(|turn| turn.did == Some(number));
                if comes_to.is_some() && !came_off {
                    let left = before - price / 2;
                    comes_to =
                        self.comes_to(|turn| turn.acted && turn.did.is_none() && turn.mana == left);
                }
                let Some(mana) = comes_to else {
                    return false;
                };
                self.afterwards();
                self.mana = mana;
                self.took = json!([what, came_off]);
                if came_off {
                    let met = what["meets"].as_str().unwrap();
                    self.needs.retain(|need| need != met);
                }
                true
            }
            _ => panic!("no such step: {action}"),
        }
    }

    fn state(&self) -> Value {
        json!({
            "at": "Rests",
            "needs": self.needs,
            "befalls": self.befalls,
            "mana": self.mana,
            "sits": self.sits,
            "had": self.had,
            "took": self.took,
            "steps": 0,
        })
    }

    fn reset(&mut self) {
        self.needs.clear();
        self.befalls = TIMES;
        self.mana = MOST;
        self.sits = false;
        self.afterwards();
    }
}

#[path = "abilities-driver/wraith.rs"]
mod wraith;

#[path = "abilities-driver/bounty.rs"]
mod bounty;

#[path = "abilities-driver/delivery.rs"]
mod delivery;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args[0] == "--delivery" {
        return delivery::serve();
    }

    if args[0] == "--bounty" {
        return bounty::serve();
    }

    if args[0] == "--wraith" {
        return wraith::serve();
    }

    let empty: &'static Scene = Box::leak(Box::default());
    let mut driver = Driver {
        driven: match args[0].as_str() {
            "--cpp" => {
                let program = std::env::var_os("MONSTERS").expect("MONSTERS is not set");
                Driven::Cpp(Server::new(program.as_ref()))
            }
            "--rust" | "--pays-twice" => Driven::Rust(Box::new(Ours::new(empty))),
            mode => panic!("no such mode: {mode}"),
        },
        pays_twice: args[0] == "--pays-twice",
        needs: Vec::new(),
        befalls: TIMES,
        mana: MOST,
        sits: false,
        had: MOST,
        took: Value::Null,
    };
    for request in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&request.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => driver.reset(),
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let (_, action) = action.split_once("::").unwrap();
                if !driver.step(action, &request["args"]) {
                    outcome = "refused";
                }
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        }
        println!("{}", json!({"outcome": outcome, "state": driver.state()}));
        std::io::stdout().flush().unwrap();
    }
}
