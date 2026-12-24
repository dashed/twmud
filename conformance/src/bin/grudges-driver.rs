//! Lets `spock test` have a monster hate or fear somebody: the driver for the tests in
//! spec/grudges.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `MONSTERS` names
//! (`drive/monsters.c`), and with `--rust` the world of `game`. Who is on the monster's list, and
//! whom it would attack or flee from, is what the server says after each step.
//!
//! `--forgets-everybody` is the Rust one with a mistake that spock must notice.

use std::io::{BufRead, Write};

use conformance::land::{Character, Land, Room};
use conformance::monsters::{Happens, Ours, Server};
use conformance::movement::flag::ACT_ISNPC;
use conformance::telling::Scene;
use game::world::live::Feeling;
use serde_json::{Value, json};

/// The monster whose list it is. The others follow, in the order of [`NAMES`].
const MONSTER: usize = 0;
const NAMES: [&str; 3] = ["ann", "ben", "rat"];

enum Driven {
    Cpp(Server),
    Rust(Box<Ours<'static>>),
}

struct Driver {
    scene: &'static Scene,
    driven: Driven,
    feeling: Feeling,
    forgets_everybody: bool,
    numb: bool,
    there: [bool; NAMES.len()],
}

fn land() -> Scene {
    let character = |name: &str, body: i64| Character {
        room: Some(0),
        words: name.into(),
        name: name.into(),
        body,
        level: 1,
        position: 8,
        ..Character::default()
    };
    Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters: vec![
                character("troll", ACT_ISNPC),
                character("ann", 0),
                character("ben", 0),
                character("rat", ACT_ISNPC),
            ],
            ..Land::default()
        },
        ..Scene::default()
    }
}

impl Driver {
    fn reset(&mut self) {
        match &mut self.driven {
            Driven::Cpp(server) => server.lay_out(self.scene),
            Driven::Rust(ours) => **ours = Ours::new(self.scene),
        }
        (self.numb, self.there) = (false, [true; NAMES.len()]);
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

    /// What the monster remembers of each, and whom it would attack or flee from now.
    fn feels(&mut self) -> ([&'static str; NAMES.len()], Vec<&'static str>) {
        let lines = match &mut self.driven {
            Driven::Cpp(server) => server.feelings(),
            Driven::Rust(ours) => ours.feelings(),
        };
        let words: Vec<_> = lines[0].split(' ').collect();
        let afraid = words.iter().position(|word| *word == "afraid").unwrap();
        let mut memory = ["Nothing"; NAMES.len()];
        let listed = match self.feeling {
            Feeling::Hate => &words[3..afraid],
            Feeling::Fear => &words[afraid + 2..],
        };
        for word in listed {
            // What comes after the list of fears has no name in it.
            let Some((who, name)) = word.split_once(':') else {
                break;
            };
            let is_of = |known: &&str| {
                name.trim_matches('"') == conformance::commands::hex(known.as_bytes())
            };
            let one = NAMES.iter().position(is_of).unwrap();
            assert_eq!(memory[one], "Nothing", "{} is on it twice", NAMES[one]);
            memory[one] = match who {
                "-1" => "Away",
                _ => {
                    assert_eq!(who, (one + 1).to_string(), "somebody else is held for them");
                    "Here"
                }
            };
        }
        let pairs = &words[words.len() - 1 - self.there.iter().filter(|there| **there).count()..];
        let which = match self.feeling {
            Feeling::Hate => 0,
            Feeling::Fear => 1,
        };
        assert_eq!(pairs[0], "00", "it has nothing against itself");
        let there = NAMES.iter().zip(self.there).filter(|(_, there)| *there);
        let would = there.zip(&pairs[1..]);
        let would = would.filter(|(_, pair)| pair.as_bytes()[which] == b'1');
        (memory, would.map(|((name, _), _)| *name).collect())
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        if action == "turns_numb" || action == "wakes" {
            let numb = action == "turns_numb";
            if self.numb == numb {
                return false;
            }
            self.numb = numb;
            self.happens(Happens::Paralysed(MONSTER, numb));
            return true;
        }
        let name = args[0].as_str().unwrap();
        let one = NAMES.iter().position(|known| *known == name).unwrap();
        let who = one + 1;
        // Nothing happens to who is not there, and only a player comes back.
        if self.there[one] == (action == "returns") || action == "returns" && name == "rat" {
            return false;
        }
        match action {
            "begins" => {
                if self.feels().0[one] != "Nothing" {
                    return false;
                }
                self.happens(Happens::Feels(MONSTER, self.feeling, who));
            }
            "stops" => self.happens(Happens::Forgets(MONSTER, self.feeling, who)),
            "forgiven" if self.forgets_everybody => {
                for (other, there) in self.there.into_iter().enumerate() {
                    if there {
                        self.happens(Happens::Forgiven(other + 1));
                    }
                }
            }
            "forgiven" => self.happens(Happens::Forgiven(who)),
            "leaves" => {
                self.happens(Happens::Leaves(who));
                self.there[one] = false;
            }
            "returns" => {
                self.happens(Happens::Returns(who));
                self.there[one] = true;
            }
            _ => panic!("no such step: {action}"),
        }
        true
    }

    fn state(&mut self) -> Value {
        let (memory, would) = self.feels();
        let memory: Vec<_> = NAMES.iter().zip(memory).collect();
        let there = NAMES.iter().zip(self.there);
        let there: Vec<_> = there
            .filter(|(_, there)| *there)
            .map(|(name, _)| name)
            .collect();
        json!({"there": there, "numb": self.numb, "memory": memory, "would": would})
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
            "--rust" | "--forgets-everybody" => Driven::Rust(Box::new(Ours::new(scene))),
            mode => panic!("no such mode: {mode}"),
        },
        feeling: match args[1].as_str() {
            "hate" => Feeling::Hate,
            "fear" => Feeling::Fear,
            feeling => panic!("no such feeling: {feeling}"),
        },
        forgets_everybody: args[0] == "--forgets-everybody",
        numb: false,
        there: [true; NAMES.len()],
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
