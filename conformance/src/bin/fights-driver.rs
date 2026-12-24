//! Lets `spock test` have people fight, stop, move, die and leave, before and in a round: the driver
//! for the tests in spec/fights.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `COMBAT` names
//! (`drive/combat.c`), and with `--rust` the `World` of `game`, of those who fight, or with
//! `--charges` of those who charge. `--from-afar` is the Rust one with a mistake that spock must
//! notice.

use std::collections::BTreeSet;
use std::io::{BufRead, Write};

use conformance::combat::Server;
use conformance::fights::{Body, Cpp, Outcome, Rust, Side, Step};
use serde_json::{Value, json};

enum Code {
    Cpp(Box<Cpp>),
    Rust(Box<Rust>),
}

impl Code {
    fn side(&mut self) -> &mut dyn Side {
        match self {
            Code::Cpp(cpp) => cpp.as_mut(),
            Code::Rust(rust) => rust.as_mut(),
        }
    }
}

struct Driver {
    code: Code,
    /// Those who came, in this order. A name can come again, for somebody new.
    people: Vec<String>,
    going: bool,
    /// Who had a turn in this round, and who had two.
    had: BTreeSet<String>,
    again: BTreeSet<String>,
    /// Who struck somebody who was dead, gone or somewhere else, or had a turn and fought nobody.
    wrong: BTreeSet<String>,
}

impl Driver {
    fn new(code: Code) -> Driver {
        Driver {
            code,
            people: Vec::new(),
            going: false,
            had: BTreeSet::new(),
            again: BTreeSet::new(),
            wrong: BTreeSet::new(),
        }
    }

    fn reset(self) -> Driver {
        Driver::new(match self.code {
            Code::Cpp(cpp) => Code::Cpp(Box::new(Cpp::new(cpp.server()))),
            Code::Rust(rust) => Code::Rust(Box::new(rust.again())),
        })
    }

    /// The one of this name who is there.
    fn place(&mut self, name: &Value) -> Option<usize> {
        let place = self.people.iter().rposition(|one| name == one)?;
        self.code.side().seen().people[place].map(|_| place)
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        let who = self.place(&args[0]);
        let step = match (action, who) {
            ("round", _) if !self.going => Step::Round,
            ("end", _) if self.going => Step::End,
            ("come", None) => Step::Come,
            ("move", Some(who)) => Step::Move(who),
            ("stop", Some(who)) => Step::Stop(who),
            ("die", Some(who)) => Step::Die(who),
            ("go", Some(who)) => Step::Leave(who),
            ("turn", Some(_)) if self.going => Step::Turn,
            ("begin", Some(who)) => match self.place(&args[1]) {
                Some(whom) => Step::Begin(who, whom),
                None => return false,
            },
            _ => return false,
        };
        let before = self.code.side().seen().clone();
        // The code gives the turn to whoever is next, whom the model may not have asked for.
        if step == Step::Turn && before.waiting.first().copied() != who {
            return false;
        }
        match self.code.side().step(step) {
            Outcome::Refused => return false,
            Outcome::Done => {}
            Outcome::Turn(who, struck) => {
                let name = self.people[who].clone();
                let fights = before.people[who].and_then(|one| one.aims_at);
                let together = |whom: usize| match (before.people[who], before.people[whom]) {
                    (Some(one), Some(other)) => !other.is_dead && one.room == other.room,
                    _ => false,
                };
                let is_right = match struck {
                    Some(whom) => fights == Some(whom) && together(whom),
                    None => fights.is_some_and(|whom| !together(whom)),
                };
                if !is_right {
                    self.wrong.insert(name.clone());
                }
                if !self.had.insert(name.clone()) {
                    self.again.insert(name);
                }
            }
        }
        match step {
            Step::Come => self.people.push(args[0].as_str().unwrap().to_owned()),
            Step::Round => {
                self.going = true;
                self.had.clear();
            }
            Step::End => self.going = false,
            _ => {}
        }
        true
    }

    fn state(&mut self) -> Value {
        let seen = self.code.side().seen();
        let name = |who: &usize| &self.people[*who];
        let people = || self.people.iter().zip(&seen.people);
        let those = |is: &dyn Fn(&Body) -> bool| -> Vec<&String> {
            let some = people().filter(|(_, body)| body.as_ref().is_some_and(is));
            some.map(|(name, _)| name).collect()
        };
        let aims = people().filter_map(|(who, body)| Some((who, name(&body.as_ref()?.aims_at?))));
        let list = &seen.list;
        let before = list.iter().enumerate().flat_map(|(place, first)| {
            let behind = list[place + 1..].iter();
            behind.map(move |second| (name(first), name(second)))
        });
        json!({
            "there": those(&|_| true),
            "dead": those(&|body| body.is_dead),
            "here": those(&|body| body.room == 0),
            "aims": aims.collect::<Vec<_>>(),
            "aiming": list.iter().map(name).collect::<Vec<_>>(),
            "before": before.collect::<Vec<_>>(),
            "going": self.going,
            "waiting": seen.waiting.iter().map(name).collect::<Vec<_>>(),
            "had": self.had,
            "again": self.again,
            "wrong": self.wrong,
        })
    }
}

fn main() {
    let modes: Vec<String> = std::env::args().skip(1).collect();
    let has = |mode: &str| modes.iter().any(|m| m == mode);
    let code = if has("--cpp") {
        let program = std::env::var_os("COMBAT").expect("COMBAT is not set");
        Code::Cpp(Box::new(Cpp::new(Server::new(program.as_ref()))))
    } else {
        assert!(
            has("--rust") || has("--from-afar"),
            "no such side: {modes:?}"
        );
        Code::Rust(Box::new(Rust::new(has("--charges"), has("--from-afar"))))
    };
    let mut driver = Driver::new(code);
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
