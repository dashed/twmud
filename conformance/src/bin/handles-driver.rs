//! Lets `spock test` drive the owner of the things that come and go: the driver for the tests in
//! spec/handles.spock.
//!
//! With `--arena` it is `game::world::live::Arena`, with room for five things in all. The things are
//! numbered as they come. `--the-newest` asks the same arena, but for whatever came last when the
//! thing of a handle is gone, which spock must notice.

use std::io::{BufRead, Write};

use game::world::live::{Arena, Id};
use serde_json::{Value, json};

const IN_ALL: u64 = 5;

struct Driver {
    the_newest: bool,
    arena: Arena<u64>,
    came: u64,
    /// Every handle that the arena gave, with what it was given for.
    handles: Vec<(Id<u64>, u64)>,
    reached: Option<u64>,
    meant: Option<u64>,
}

fn new(the_newest: bool) -> Driver {
    Driver {
        the_newest,
        arena: Arena::limited(IN_ALL),
        came: 0,
        handles: Vec::new(),
        reached: None,
        meant: None,
    }
}

/// As the model counts, from 0.
fn number(id: Id<u64>) -> u64 {
    id.birth().number() - (u64::MAX - IN_ALL)
}

fn numbered(id: Id<u64>, thing: u64) -> Value {
    json!({"birth": number(id), "thing": thing})
}

impl Driver {
    fn state(&self) -> Value {
        let things = self.arena.iter().map(|(id, thing)| numbered(id, *thing));
        let handles = self.handles.iter().map(|(id, thing)| numbered(*id, *thing));
        json!({
            "things": things.collect::<Vec<_>>(),
            "next": IN_ALL - self.arena.left(),
            "came": self.came,
            "handles": handles.collect::<Vec<_>>(),
            "reached": self.reached,
            "meant": self.meant,
        })
    }

    /// The handle that spock means, and what it was given for.
    fn meant(&self, argument: &Value) -> Option<(Id<u64>, u64)> {
        let mut handles = self.handles.iter();
        let (id, thing) = *handles.find(|(id, thing)| numbered(*id, *thing) == *argument)?;
        let newest = self.arena.iter().next_back().map(|(id, _)| id);
        match newest {
            Some(newest) if self.the_newest && self.arena.get(id).is_none() => {
                Some((newest, thing))
            }
            _ => Some((id, thing)),
        }
    }

    /// Whether the arena did it.
    fn step(&mut self, action: &str, argument: &Value) -> bool {
        match action {
            "State::insert" => {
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
    let the_newest = match mode.as_deref() {
        Some("--arena") => false,
        Some("--the-newest") => true,
        _ => panic!("--arena or --the-newest"),
    };
    let mut driver = new(the_newest);
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let done = match request["op"].as_str() {
            Some("reset") => {
                driver = new(the_newest);
                true
            }
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                driver.step(action, &request["args"][0])
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        };
        let outcome = if done { "took" } else { "refused" };
        println!("{}", json!({"outcome": outcome, "state": driver.state()}));
        std::io::stdout().flush().unwrap();
    }
}
