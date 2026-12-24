//! Lets `spock test` drive the owner of the things that come and go: the driver for the tests in
//! spec/handles.spock.
//!
//! With `--arena` it is `game::world::live::Arena`, with room for three things at a time and for
//! five in all. The things are numbered as they come. `--place-alone` asks the same arena, but
//! for whatever is in the place of a handle now, which spock must notice.

use std::io::{BufRead, Write};

use game::world::live::{Arena, Birth, Id};
use serde_json::{Value, json};

const PLACES: u32 = 3;
const IN_ALL: u64 = 5;

struct Driver {
    place_alone: bool,
    arena: Arena<u64>,
    came: u64,
    /// Every handle that the arena gave, with what it was given for.
    handles: Vec<(Id<u64>, u64)>,
    reached: Option<u64>,
    meant: Option<u64>,
}

fn new(place_alone: bool) -> Driver {
    Driver {
        place_alone,
        arena: Arena::limited(PLACES, IN_ALL),
        came: 0,
        handles: Vec::new(),
        reached: None,
        meant: None,
    }
}

/// As the model counts, from 0.
fn number(birth: Birth) -> u64 {
    IN_ALL - birth.left()
}

fn place(id: Id<u64>) -> String {
    format!("p{}", id.place())
}

fn handle((id, thing): &(Id<u64>, u64)) -> Value {
    json!({"place": place(*id), "birth": number(id.birth()), "thing": thing})
}

impl Driver {
    fn state(&self) -> Value {
        let mut places = json!({});
        for which in 0..PLACES {
            places[format!("p{which}")] = Value::Null;
        }
        for (id, thing) in self.arena.iter() {
            places[place(id)] = json!({"birth": number(id.birth()), "thing": thing});
        }
        json!({
            "places": places,
            "next": number(self.arena.next_birth()),
            "came": self.came,
            "handles": self.handles.iter().map(handle).collect::<Vec<_>>(),
            "reached": self.reached,
            "meant": self.meant,
        })
    }

    /// The handle that spock means, and what it was given for.
    fn meant(&self, argument: &Value) -> Option<(Id<u64>, u64)> {
        let found = self.handles.iter().find(|known| handle(known) == *argument);
        let (id, thing) = *found?;
        if !self.place_alone {
            return Some((id, thing));
        }
        let mut all = self.arena.iter().map(|(there, _)| there);
        let there = all.find(|there| there.place() == id.place());
        Some((there.unwrap_or(id), thing))
    }

    /// Whether the arena did it.
    fn step(&mut self, action: &str, argument: &Value) -> bool {
        match action {
            "State::insert" => {
                // The arena chooses the place. The model has any of the empty ones.
                let Ok(id) = self.arena.insert(self.came) else {
                    return false;
                };
                self.handles.push((id, self.came));
                self.came += 1;
                (self.reached, self.meant) = (None, None);
                true
            }
            "State::remove" => {
                let Some((id, thing)) = self.meant(argument) else {
                    return false;
                };
                let Some(gone) = self.arena.remove(id) else {
                    return false;
                };
                (self.reached, self.meant) = (Some(gone), Some(thing));
                true
            }
            "State::ask" => {
                let Some((id, thing)) = self.meant(argument) else {
                    return false;
                };
                (self.reached, self.meant) = (self.arena.get(id).copied(), Some(thing));
                true
            }
            _ => panic!("no such action: {action}"),
        }
    }
}

fn main() {
    let mode = std::env::args().nth(1);
    let place_alone = match mode.as_deref() {
        Some("--arena") => false,
        Some("--place-alone") => true,
        _ => panic!("--arena or --place-alone"),
    };
    let mut driver = new(place_alone);
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let done = match request["op"].as_str() {
            Some("reset") => {
                driver = new(place_alone);
                true
            }
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                driver.step(action, &request["args"][0])
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        };
        driver.arena.check().expect("an arena that fits together");
        let outcome = if done { "took" } else { "refused" };
        println!("{}", json!({"outcome": outcome, "state": driver.state()}));
        std::io::stdout().flush().unwrap();
    }
}
