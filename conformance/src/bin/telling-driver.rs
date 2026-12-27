//! Lets `spock test` have somebody tell something: the driver for the tests in spec/telling.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `TELLING` names
//! (`drive/telling.c`), and with `--rust` the `telling` of `game`. What the world is like this
//! program keeps itself, and has it made anew for each thing that is told. Who read it, and whose
//! names, it finds in what the server sends to each.
//!
//! `--overheard` is the Rust one with a mistake that spock must notice.

#[path = "telling-driver/mallune.rs"]
mod mallune;

#[path = "telling-driver/lessons.rs"]
mod lessons;

use std::io::{BufRead, Write};

use conformance::land::{Character, Land, Room};
use conformance::movement::flag::{AFF_DETECT_INVISIBLE, AFF_INVISIBLE};
use conformance::telling::{Act, Event, Other, Ours, Part, Say, Scene, Server};
use game::telling::To;
use serde_json::{Value, json};

const NAMES: [&str; 3] = ["ann", "ben", "cat"];
const ANN: usize = 0;

enum Teller {
    Cpp(Server),
    Rust,
    Overheard,
}

/// One of the three.
#[derive(Clone, Default)]
struct Body {
    mind: String,
    unseen: bool,
    keen: bool,
    far: bool,
}

/// What was told last.
struct Told {
    way: &'static str,
    by: usize,
    to: usize,
    got: Vec<usize>,
    names: Vec<(usize, usize)>,
}

struct Driver {
    teller: Teller,
    bodies: [Body; 3],
    told: Option<Told>,
}

impl Driver {
    fn reset(&mut self) {
        self.bodies = std::array::from_fn(|_| Body {
            mind: "Reads".into(),
            ..Body::default()
        });
        self.told = None;
    }

    fn scene(&self) -> Scene {
        let flag = |on, flag| if on { flag } else { 0 };
        let character = |(body, name): (&Body, &str)| Character {
            room: Some(usize::from(body.far)),
            words: "nobody".into(),
            name: name.into(),
            affected: flag(body.unseen, AFF_INVISIBLE) | flag(body.keen, AFF_DETECT_INVISIBLE),
            level: 1,
            position: if body.mind == "Sleeps" { 4 } else { 8 },
            ..Character::default()
        };
        let mind = |who: usize| self.bodies[who].mind.as_str();
        let all = 0..NAMES.len();
        Scene {
            land: Land {
                rooms: vec![Room::default(); 2],
                characters: self.bodies.iter().zip(NAMES).map(character).collect(),
                items: Vec::new(),
                ..Land::default()
            },
            connections: all
                .clone()
                .filter(|who| mind(*who) != "Away")
                .map(Some)
                .collect(),
            writing: all.filter(|who| mind(*who) == "Writes").collect(),

            ..Scene::default()
        }
    }

    fn tell(&mut self, way: &'static str, by: usize, to: usize) {
        let act = |readers| {
            Say::Act(Act {
                to: readers,
                hidden: way == "Shown",
                felt: way == "Felt",
                unnoticed: false,
                actor: by,
                item: None,
                other: Other::Character(to),
                // Whatever somebody types names nobody.
                text: vec![
                    Part::Coded("It is $n who tells $N '".into()),
                    Part::Typed("$n $N".into()),
                    Part::Coded("'.".into()),
                ],
            })
        };
        let say = act(match way {
            "Privately" | "Felt" => To::Other,
            "Here" | "Shown" => To::Room,
            _ => To::Elsewhere,
        });
        let scene = self.scene();
        let events = match &mut self.teller {
            Teller::Cpp(server) => {
                server.lay_out(&scene);
                server.say(&say)
            }
            Teller::Rust => Ours::new(&scene).say(&say),
            Teller::Overheard => {
                let mut ours = Ours::new(&scene);
                let mut events = ours.say(&say);
                if way == "Privately" {
                    events.extend(ours.say(&act(To::Room)));
                }
                events
            }
        };
        let mut told = Told {
            way,
            by,
            to,
            got: Vec::new(),
            names: Vec::new(),
        };
        for event in events {
            let Event::Read(who, text) = event else {
                panic!("{event:?}");
            };
            assert!(!told.got.contains(&who), "{} read it twice", NAMES[who]);
            told.got.push(who);
            let text = String::from_utf8(text.as_bytes().into()).unwrap();
            assert!(text.contains("'$n $N'"), "{text:?}");
            let named = |other: &usize| text.contains(NAMES[*other]);
            let named = (ANN..NAMES.len()).filter(named);
            told.names.extend(named.map(|other| (who, other)));
        }
        self.told = Some(told);
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        // One thing is told at a time.
        if self.told.is_some() != (action == "rest") {
            return false;
        }
        let name = |n: usize| {
            let name = args[n].as_str().unwrap();
            NAMES.iter().position(|one| *one == name).unwrap()
        };
        let way = match action {
            "rest" => {
                self.told = None;
                return true;
            }
            "thinks" => {
                let (mind, body) = (args[1].as_str().unwrap(), &mut self.bodies[name(0)]);
                let other = body.mind != mind;
                body.mind = mind.into();
                return other;
            }
            "turns" | "looks" | "walks" => {
                let body = &mut self.bodies[name(0)];
                let what = match action {
                    "turns" => &mut body.unseen,
                    "looks" => &mut body.keen,
                    _ => &mut body.far,
                };
                *what = !*what;
                return true;
            }
            "privately" => "Privately",
            "felt" => "Felt",
            "here" => "Here",
            "shown" => "Shown",
            "elsewhere" => "Elsewhere",
            _ => panic!("no such step: {action}"),
        };
        self.tell(way, name(0), name(1));
        true
    }

    fn state(&self) -> Value {
        let those = |is: fn(&Body) -> bool| -> Vec<&str> {
            let all = self.bodies.iter().zip(NAMES);
            all.filter(|(body, _)| is(body))
                .map(|(_, name)| name)
                .collect()
        };
        let minds = NAMES.iter().zip(&self.bodies);
        let minds: Vec<_> = minds.map(|(name, body)| (name, &body.mind)).collect();
        let told = self.told.as_ref();
        let names = |who: &[usize]| -> Vec<&str> { who.iter().map(|who| NAMES[*who]).collect() };
        let read = told.iter().flat_map(|told| &told.names);
        let read: Vec<_> = read
            .map(|(who, whose)| (NAMES[*who], NAMES[*whose]))
            .collect();
        json!({
            "mind": minds,
            "unseen": those(|body| body.unseen),
            "keen": those(|body| body.keen),
            "near": those(|body| !body.far),
            "way": told.map_or("Silence", |told| told.way),
            "by": told.map(|told| names(&[told.by])).unwrap_or_default(),
            "to": told.map(|told| names(&[told.to])).unwrap_or_default(),
            "got": told.map(|told| names(&told.got)).unwrap_or_default(),
            "names": read,
        })
    }
}

fn main() {
    let mode = std::env::args().nth(1).expect("which one");
    let teller = match mode.as_str() {
        "--cpp" => {
            let program = std::env::var_os("TELLING").expect("TELLING is not set");
            Teller::Cpp(Server::new(program.as_ref()))
        }
        "--rust" => Teller::Rust,
        "--overheard" => Teller::Overheard,
        "--lessons" => return lessons::serve(),
        "--mallune" => return mallune::serve(),
        mode => panic!("no such mode: {mode}"),
    };
    let mut driver = Driver {
        teller,
        bodies: Default::default(),
        told: None,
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
