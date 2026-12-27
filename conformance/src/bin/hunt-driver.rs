//! Lets `spock test` have a monster hunt a player through a row of rooms: the driver for the tests in
//! spec/hunt.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `MONSTERS` names
//! (`drive/monsters.c`), and with `--rust` the world of `game`. Where the two are, the trail and the
//! turns that are left are what the server says after each step.
//!
//! `--takes-two-turns` is the Rust one with a mistake that spock must notice.

use std::io::{BufRead, Write};

use conformance::land::{Character, Exit, Land, Room, Vitals};
use conformance::monsters::{Happens, Ours, Server};
use conformance::movement::flag::ACT_ISNPC;
use conformance::telling::Scene;
use conformance::world::NOW;
use game::hunt::Tracked;
use game::world::live::Feeling;
use game::world::number::Direction;
use serde_json::{Value, json};

const HUNTER: usize = 0;
const QUARRY: usize = 1;
/// `ROOMS` of the model.
const ROOMS: usize = 4;

enum Driven {
    Cpp(Server),
    Rust(Box<Ours<'static>>),
}

struct Driver {
    scene: &'static Scene,
    driven: Driven,
    takes_two_turns: bool,
    names: bool,
    forgets: bool,
}

/// What a server says of the two.
struct Seen {
    hunter: usize,
    quarry: Option<usize>,
    hunt: Value,
    left: usize,
    struck: bool,
    hates: bool,
}

/// The first of the numbers behind this word.
fn after<'a>(words: &'a [&str], word: &str) -> Option<&'a [&'a str]> {
    let place = words.iter().position(|other| *other == word)?;
    Some(&words[place + 1..])
}

fn land() -> Scene {
    let character = |name: &str, body: i64, room: usize| Character {
        room: Some(room),
        words: name.into(),
        name: name.into(),
        body,
        // For so many turns: 1 for the level, and 1000 * 1 / 1000. `PATIENCE` of the model.
        level: 1,
        alignment: 1000,
        position: 8,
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
        characters: vec![
            character("troll", ACT_ISNPC, 0),
            Character {
                classes: 1,
                ..character("ann", 0, ROOMS - 1)
            },
        ],
        ..Land::default()
    };
    for room in 0..ROOMS {
        let mut exit = |go, to| {
            let to = land.number_of(to);
            let exit = Exit {
                to,
                ..Exit::default()
            };
            land.rooms[room].exits.push((go, exit));
        };
        if room + 1 < ROOMS {
            exit(Direction::North, room + 1);
        }
        if room > 0 {
            exit(Direction::South, room - 1);
        }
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
        if self.names {
            self.happens(Happens::Moves(QUARRY, 1));
        }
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

    fn seen(&mut self) -> Seen {
        let (lines, feelings) = match &mut self.driven {
            Driven::Cpp(server) => (server.hunters(), server.feelings()),
            Driven::Rust(ours) => (ours.hunters(), ours.feelings()),
        };
        let number = |word: &str| word.parse::<usize>().unwrap();
        let line = |who: usize| {
            let mut lines = lines.iter().map(|line| line.split(' ').collect::<Vec<_>>());
            lines.find(|words| words[0] == who.to_string() && words[1] == "in")
        };
        let hunter = line(HUNTER).expect("nobody takes the hunter out of the world");
        let hunt = after(&hunter, "hunts").map(|words| {
            assert_eq!(words[0], QUARRY.to_string(), "it hunts somebody else");
            let steps = after(words, "by").unwrap();
            // From the end back to where it begins, and each with a direction.
            json!({
                "from": number(steps[steps.len() - 2]),
                "to": number(steps[0]),
                "led": number(after(words, "to").unwrap()[0]),
                "left": number(after(words, "for").unwrap()[0]),
            })
        });
        Seen {
            hunter: number(hunter[2]),
            quarry: line(QUARRY).map(|words| number(words[2])),
            left: number(
                after(&hunter, "for")
                    .or_else(|| after(&hunter, "idle"))
                    .unwrap()[0],
            ),
            hunt: hunt.unwrap_or(Value::Null),
            struck: lines.iter().any(|line| line.starts_with("struck")),
            hates: feelings[HUNTER].starts_with("0 hateful 1"),
        }
    }

    fn stops(&mut self) {
        match &mut self.driven {
            Driven::Cpp(server) => {
                server.stops(HUNTER);
                server.over();
            }
            Driven::Rust(ours) => ours.stops(HUNTER),
        }
    }

    fn kneels(&mut self, name: &str) {
        match &mut self.driven {
            Driven::Cpp(server) => {
                server.kneels(HUNTER, name);
                server.over();
            }
            Driven::Rust(ours) => ours.kneels(HUNTER, name),
        }
    }

    /// The two adjoining rooms and one trail of the names model.
    fn named(&mut self, action: &str, seen: Seen) -> bool {
        let (here, hunts) = (seen.quarry.is_some(), !seen.hunt.is_null());
        match action {
            "begins" if here && !hunts => self.happens(Happens::Hunts(HUNTER, QUARRY)),
            "asks" => {
                if self.forgets && !hunts && seen.quarry == Some(1 - seen.hunter) {
                    self.stops();
                }
                self.kneels("ann");
            }
            "here" => self.kneels("troll"),
            "nobody" if hunts => self.kneels("nobody"),
            "turn" if hunts => self.happens(Happens::Turn(HUNTER)),
            "stops" => self.stops(),
            "quits" if here => self.happens(Happens::Leaves(QUARRY)),
            "comes_back" if !here => {
                self.happens(Happens::Returns(QUARRY));
                self.happens(Happens::Moves(QUARRY, 1 - seen.hunter));
            }
            "begins" | "turn" | "nobody" | "quits" | "comes_back" => return false,
            _ => panic!("no such step: {action}"),
        }
        true
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        let seen = self.seen();
        if self.names {
            return self.named(action, seen);
        }
        let (is_there, hunts) = (seen.quarry.is_some(), !seen.hunt.is_null());
        let to = || args[0].as_u64().unwrap() as usize;
        match action {
            "begins" if is_there && !hunts => self.happens(Happens::Hunts(HUNTER, QUARRY)),
            // Whoever is not there has no name for a program either.
            "tracks" => self.happens(Happens::Tracks(HUNTER, Tracked::Somebody, "ann")),
            "turn" if hunts => {
                self.happens(Happens::Turn(HUNTER));
                if self.takes_two_turns {
                    self.happens(Happens::Turn(HUNTER));
                }
            }
            "runs" if is_there => self.happens(Happens::Moves(QUARRY, to())),
            "strays" => self.happens(Happens::Moves(HUNTER, to())),
            "quits" if is_there => self.happens(Happens::Leaves(QUARRY)),
            "comes_back" if !is_there => {
                self.happens(Happens::Returns(QUARRY));
                self.happens(Happens::Moves(QUARRY, to()));
            }
            "learns_to_hate" if is_there && !seen.hates => {
                self.happens(Happens::Feels(HUNTER, Feeling::Hate, QUARRY));
            }
            "forgives" if is_there && seen.hates => {
                self.happens(Happens::Forgets(HUNTER, Feeling::Hate, QUARRY));
            }
            "begins" | "turn" | "runs" | "quits" | "comes_back" | "learns_to_hate" | "forgives" => {
                return false;
            }
            _ => panic!("no such step: {action}"),
        }
        true
    }

    fn state(&mut self) -> Value {
        let seen = self.seen();
        if self.names {
            if !seen.hunt.is_null() {
                assert_eq!(seen.hunt["from"], seen.hunter);
                assert_eq!(seen.hunt["to"], 1 - seen.hunter);
            }
            return json!({
                "hunter": seen.hunter,
                "quarry": seen.quarry,
                "turns": seen.hunt["left"],
                "left": seen.left,
            });
        }
        json!({
            "hunter": seen.hunter,
            "quarry": seen.quarry,
            "hunt": seen.hunt,
            "hates": seen.hates,
            "struck": seen.struck,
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
            "--rust" | "--takes-two-turns" | "--forgets" => {
                Driven::Rust(Box::new(Ours::new(scene)))
            }
            mode => panic!("no such mode: {mode}"),
        },
        takes_two_turns: args[0] == "--takes-two-turns",
        names: args.iter().any(|arg| arg == "--names"),
        forgets: args[0] == "--forgets",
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
