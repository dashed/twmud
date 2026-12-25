//! Lets `spock test` hurt, heal, kill and bury people: the driver for the tests in
//! spec/life.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `COMBAT` names
//! (`drive/combat.c`), and with `--rust` the `World` of `game`. `--arena` and `--later` say what
//! becomes of a death. `--too-long` is the Rust one with a mistake that spock must notice.

use std::io::{BufRead, Write};

use conformance::combat::Server;
use conformance::life::{Body, Cpp, Next, Outcome, Rust, STANDING, Side, Step, Whose};
use serde_json::{Value, json};

struct Driver {
    side: Side,
    next: Next,
    /// Whoever should die has one hit point more than that.
    too_long: bool,
    /// Those who came, in this order, and the things.
    people: Vec<String>,
    things: Vec<String>,
    /// Those for whose last death somebody got experience.
    paid: Vec<String>,
    /// Those for whose one death somebody got it twice.
    again: Vec<String>,
    vanished: Vec<String>,
}

/// POSITION_STUNNED.
const STUNNED: i64 = 3;

impl Driver {
    fn new(side: Side, next: Next, too_long: bool) -> Driver {
        Driver {
            side,
            next,
            too_long,
            people: Vec::new(),
            things: Vec::new(),
            paid: Vec::new(),
            again: Vec::new(),
            vanished: Vec::new(),
        }
    }

    fn reset(self) -> Driver {
        let side = match self.side {
            Side::Cpp(cpp) => Side::Cpp(Box::new(Cpp::new(cpp.server(), self.next))),
            Side::Rust(_) => Side::Rust(Box::new(Rust::new(self.next))),
        };
        Driver::new(side, self.next, self.too_long)
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        let name = |n: usize| args[n].as_str().unwrap().to_owned();
        let of = |names: &[String], name: &str| names.iter().position(|n| n == name);
        if action == "come" {
            if of(&self.people, &name(0)).is_some() {
                return false;
            }
            self.people.push(name(0));
            return self.side.step(Step::Come(STANDING)) != Outcome::Refused;
        }
        let one = if action == "give" { name(1) } else { name(0) };
        let Some(who) = of(&self.people, &one) else {
            return false;
        };
        let step = match action {
            "give" => {
                if of(&self.things, &name(0)).is_some() {
                    return false;
                }
                Step::Give(who, None)
            }
            "hurt" => Step::Hurt(who, self.wound(who, &name(1))),
            "heal" => Step::Heal(who),
            "end" => Step::End(who),
            "leave" => Step::Leave(who),
            "see_to" => Step::Bury(who),
            "wake" => Step::Wake(who),
            "vanish" => Step::Vanish(who),
            _ => panic!("no such step: {action}"),
        };
        let Outcome::Done { paid } = self.side.step(step) else {
            return false;
        };
        if action == "give" {
            self.things.push(name(0));
        }
        if action == "vanish" {
            self.vanished.push(one.clone());
        }
        if action == "wake" {
            self.paid.retain(|n| *n != one);
        }
        for _ in 0..paid {
            let twice = self.paid.contains(&one);
            let list = if twice {
                &mut self.again
            } else {
                &mut self.paid
            };
            list.push(one.clone());
        }
        true
    }

    /// How many hit points this wound takes: as many as leave the most or the fewest that it may.
    fn wound(&self, who: usize, wound: &str) -> i32 {
        let body = self.side.seen().people[who];
        let has = body.map_or(0, |Body { hit_points, .. }| hit_points);
        let left = match wound {
            "Scratch" => return 0,
            "Bad" if has > 0 => 0,
            "Bad" => -10,
            "Deadly" => -11 + i64::from(self.too_long),
            _ => panic!("no such wound: {wound}"),
        };
        i32::try_from(has - left).unwrap()
    }

    fn state(&self) -> Value {
        let seen = self.side.seen();
        let people = || self.people.iter().zip(&seen.people);
        let those = |is: &dyn Fn(&Body) -> bool| -> Vec<&String> {
            let some = people().filter(|(_, body)| body.as_ref().is_some_and(is));
            some.map(|(name, _)| name).collect()
        };
        let buried = |name: &String| {
            let mut corpses = seen.corpses.iter();
            corpses.any(|(who, _)| self.people[*who] == *name)
        };
        let gone = people().filter(|(_, body)| body.is_none());
        let gone = gone.map(|(name, _)| name);
        let left = gone.filter(|name| !buried(name) && !self.vanished.contains(name));
        let mut again = self.again.clone();
        for (n, (who, _)) in seen.corpses.iter().enumerate() {
            if seen.corpses[..n].iter().any(|(other, _)| other == who) {
                again.push(self.people[*who].clone());
            }
        }
        let things = || self.things.iter().zip(&seen.things);
        let with = things().filter_map(|(thing, whose)| match whose {
            Some(Whose::With(who)) => Some((thing, &self.people[*who])),
            _ => None,
        });
        let inside = things().filter_map(|(thing, whose)| match whose {
            Some(Whose::InCorpseOf(who)) => Some((thing, &self.people[*who])),
            _ => None,
        });
        json!({
            "came": self.people,
            "there": those(&|_| true),
            "well": those(&|body| body.hit_points > 0 && body.position != 0),
            "up": those(&|body| body.position > STUNNED),
            "dying": those(&|body| body.position == 0),
            "corpses": self.people.iter().filter(|name| buried(name)).collect::<Vec<_>>(),
            "left": left.collect::<Vec<_>>(),
            "vanished": self.vanished,
            "made": self.things,
            "with": with.collect::<Vec<_>>(),
            "inside": inside.collect::<Vec<_>>(),
            "paid": self.paid,
            "again": again,
        })
    }
}

fn main() {
    let modes: Vec<String> = std::env::args().skip(1).collect();
    let has = |mode: &str| modes.iter().any(|m| m == mode);
    let next = if has("--arena") {
        Next::Arena
    } else if has("--later") {
        Next::Later
    } else {
        Next::Corpse
    };
    let side = if has("--cpp") {
        let program = std::env::var_os("COMBAT").expect("COMBAT is not set");
        Side::Cpp(Box::new(Cpp::new(Server::new(program.as_ref()), next)))
    } else {
        assert!(
            has("--rust") || has("--too-long"),
            "no such side: {modes:?}"
        );
        Side::Rust(Box::new(Rust::new(next)))
    };
    let mut driver = Driver::new(side, next, has("--too-long"));
    for request in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&request.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => driver = driver.reset(),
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
