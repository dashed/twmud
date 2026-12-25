//! Lets `spock test` have the monsters of a room do what they do by themselves, pulse by pulse, while
//! some die and others come: the driver for the tests in spec/monsters.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `MONSTERS` names
//! (`drive/monsters.c`), and with `--rust` the world of `game`. Who is there, who had a turn and who
//! took a step of a hunt is what the server shows after each pulse.
//!
//! `--steps-twice` is the Rust one with a mistake that spock must notice.

use std::collections::BTreeSet;
use std::io::{BufRead, Write};

use conformance::land::{Character, Exit, Land, Room, Vitals};
use conformance::monsters::{Consequence, Deed, Happens, Ours, Server, Turns};
use conformance::movement::flag::ACT_ISNPC;
use conformance::telling::Scene;
use conformance::world::NOW;
use game::world::flags::MonsterFlags;
use game::world::number::Direction;
use serde_json::{Value, json};

/// `FIRST` and `MOST` of the model.
const FIRST: usize = 3;
const MOST: usize = 5;
/// The end of the trail is so far away that nobody arrives in one pulse.
const ROOMS: usize = 5;
/// More turns than a test has.
const PATIENCE: i16 = 1000;

enum Driven {
    Cpp(Server),
    Rust(Box<Ours<'static>>),
}

struct Driver {
    scene: &'static Scene,
    driven: Driven,
    steps_twice: bool,
    pulses: u16,
    came: usize,
    /// Of the last pulse.
    began: BTreeSet<usize>,
    turned: BTreeSet<usize>,
    stepped: BTreeSet<usize>,
    gone_had_one: bool,
    again: bool,
}

/// A monster that is there, and how many turns its hunt has left.
struct Seen {
    who: usize,
    patience: Option<i16>,
}

fn land() -> Scene {
    let monster = |beat: usize| Character {
        room: Some(0),
        words: "wolf".into(),
        name: "a wolf".into(),
        // Only a hunt leads it away.
        body: ACT_ISNPC | MonsterFlags::SENTINEL.0.cast_signed(),
        level: 1,
        beat: beat as u8,
        position: 8,
        at_rest: 8,
        vitals: Some(Vitals {
            hit_points: 10,
            most_hit_points: 10,
            mana: 0,
            more_mana: 0,
            movement: 2_000,
            more_movement: 0,
            drunk: -1,
            full: -1,
            quenched: -1,
            birth: NOW.0,
            constitution: 11,
            race: 1,
            meditation: 0,
        }),
        ..Character::default()
    };
    let mut land = Land {
        rooms_before: 3_000,
        rooms: vec![Room::default(); ROOMS],
        characters: (0..MOST).map(monster).collect(),
        ..Land::default()
    };
    for room in 1..ROOMS {
        let exit = Exit {
            to: land.number_of(room),
            ..Exit::default()
        };
        land.rooms[room - 1].exits.push((Direction::North, exit));
    }
    Scene {
        land,
        ..Scene::default()
    }
}

impl Driver {
    fn reset(&mut self) {
        match &mut self.driven {
            Driven::Cpp(server) => server.lay_out(self.scene),
            Driven::Rust(ours) => **ours = Ours::new(self.scene),
        }
        for later in FIRST..MOST {
            self.happens(Happens::Leaves(later));
        }
        self.pulses = 0;
        self.came = FIRST;
        self.began.clear();
        self.turned.clear();
        self.stepped.clear();
        self.gone_had_one = false;
        self.again = false;
    }

    fn happens(&mut self, what: Happens) {
        match &mut self.driven {
            Driven::Cpp(server) => {
                server.happens(self.scene, what);
                server.over();
            }
            Driven::Rust(ours) => ours.happens(what),
        }
    }

    fn lines(&mut self) -> Vec<String> {
        match &mut self.driven {
            Driven::Cpp(server) => server.hunters(),
            Driven::Rust(ours) => ours.hunters(),
        }
    }

    fn seen(&mut self) -> Vec<Seen> {
        let lines = self.lines();
        let lines = lines.iter().map(|line| line.split(' ').collect::<Vec<_>>());
        let there = lines.filter(|words| words.get(1) == Some(&"in"));
        let seen = there.map(|words| {
            let after = words.iter().position(|word| *word == "for");
            Seen {
                who: words[0].parse().unwrap(),
                patience: after.map(|after| words[after + 1].parse().unwrap()),
            }
        });
        seen.collect()
    }

    fn pulse(&mut self, consequence: Option<Consequence>) {
        let before = self.seen();
        self.pulses += 1;
        let turns = Turns {
            procedures: vec![None; MOST],
            consequences: consequence.into_iter().collect(),
            ..Turns::default()
        };
        match &mut self.driven {
            Driven::Cpp(server) => server.prepare(self.scene, &turns),
            Driven::Rust(ours) => ours.prepare(&turns),
        }
        let pulse = 10 * (self.pulses % 30);
        match &mut self.driven {
            Driven::Cpp(server) => server.happens(self.scene, Happens::Turns(pulse)),
            Driven::Rust(ours) => ours.happens(Happens::Turns(pulse)),
        }
        if self.steps_twice {
            for one in &before {
                if one.patience.is_some() {
                    self.step_again(one.who);
                }
            }
        }
        let lines = self.lines();
        let mut had_one = lines
            .iter()
            .filter_map(|line| line.strip_prefix("programs "));
        self.turned.clear();
        self.gone_had_one = false;
        for line in &mut had_one {
            let who: i64 = line.split(' ').next().unwrap().parse().unwrap();
            match usize::try_from(who) {
                Ok(who) => assert!(self.turned.insert(who), "{who} has two turns"),
                Err(_) => self.gone_had_one = true,
            }
        }
        let left = |who: usize| {
            let start = format!("{who} in ");
            let line = lines.iter().find(|line| line.starts_with(&start))?;
            let (_, after) = line.split_once(" for ")?;
            after.split(' ').next()?.parse::<i16>().ok()
        };
        self.began = before.iter().map(|one| one.who).collect();
        self.stepped.clear();
        self.again = false;
        for Seen { who, patience } in &before {
            if let (Some(before), Some(after)) = (patience, left(*who)) {
                self.again |= before - after > 1;
                if before != &after {
                    self.stepped.insert(*who);
                }
            }
        }
        let first_room = |line: &String| line.contains(" in 0 ");
        let away = lines
            .iter()
            .filter(|line| line.contains(" in ") && !first_room(line));
        let away: Vec<usize> = away
            .filter_map(|line| line.split(' ').next()?.parse().ok())
            .collect();
        for who in away {
            self.happens(Happens::Moves(who, 0));
        }
        if let Driven::Cpp(server) = &mut self.driven {
            server.over();
        }
    }

    fn step_again(&mut self, who: usize) {
        if let Driven::Rust(ours) = &mut self.driven
            && ours.is_there(who)
        {
            ours.happens(Happens::Turn(who));
        }
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        let there: Vec<usize> = self.seen().iter().map(|one| one.who).collect();
        let number = |n: usize| args[n].as_u64().unwrap() as usize;
        match action {
            "pulse" => self.pulse(None),
            "hunts" => {
                let who = number(0);
                let hunts = self
                    .seen()
                    .iter()
                    .any(|one| one.who == who && one.patience.is_some());
                if !there.contains(&who) || hunts {
                    return false;
                }
                self.happens(Happens::Seeks(who, ROOMS - 1, PATIENCE));
            }
            "pulse_in_which_dies" => {
                let (by, who) = (number(0), number(1));
                if !there.contains(&by) || !there.contains(&who) {
                    return false;
                }
                self.pulse(Some(Consequence {
                    of: Deed::Programs,
                    by,
                    is: Happens::Leaves(who),
                }));
            }
            "pulse_in_which_comes" => {
                let by = number(0);
                if !there.contains(&by) || self.came == MOST {
                    return false;
                }
                self.pulse(Some(Consequence {
                    of: Deed::Programs,
                    by,
                    is: Happens::Returns(self.came),
                }));
                if self.seen().iter().any(|one| one.who == self.came) {
                    self.came += 1;
                }
            }
            _ => panic!("no such step: {action}"),
        }
        true
    }

    fn state(&mut self) -> Value {
        let seen = self.seen();
        let there: Vec<_> = seen.iter().map(|one| one.who).collect();
        let hunts = seen.iter().filter(|one| one.patience.is_some());
        let hunts: Vec<_> = hunts.map(|one| one.who).collect();
        json!({
            "there": there,
            "came": self.came,
            "hunts": hunts,
            "part": self.pulses % 3,
            "next": -1,
            "turned": self.turned,
            "stepped": self.stepped,
            "began": self.began,
            "gone_had_one": self.gone_had_one,
            "again": self.again,
        })
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let scene: &'static Scene = Box::leak(Box::new(land()));
    let mut driver = Driver {
        scene,
        driven: match args[0].as_str() {
            "--cpp" => {
                let program = std::env::var_os("MONSTERS").expect("MONSTERS is not set");
                Driven::Cpp(Server::new(program.as_ref()))
            }
            "--rust" | "--steps-twice" => Driven::Rust(Box::new(Ours::new(scene))),
            mode => panic!("no such mode: {mode}"),
        },
        steps_twice: args[0] == "--steps-twice",
        pulses: 0,
        came: FIRST,
        began: BTreeSet::new(),
        turned: BTreeSet::new(),
        stepped: BTreeSet::new(),
        gone_had_one: false,
        again: false,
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
