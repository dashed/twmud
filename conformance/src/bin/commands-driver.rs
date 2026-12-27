//! Lets `spock test` drive a line from who types it to its command: the driver for the tests in
//! spec/commands.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `COMMANDS` names
//! (`drive/commands.c`), and with `--rust` `game::commands`. `--falls-through` is the Rust one, with
//! special procedures whose answer that they take the line is lost, which spock must notice.
//!
//! Neither stops in the middle of a line to be asked what is next. So the line is typed again for
//! each step, with the answers that spock has given so far, and whoever has not been given one yet
//! takes the line: the last who was asked is then whose turn it is. What this program knows itself
//! is only who is there and what they answer.

use std::io::{BufRead, Write};

use conformance::commands::{
    Change, Event, Head, Owner, PARALYSED, Program, Server, Special, World, interpreted,
};
use game::commands::Holder;
use serde_json::{Value, json};

/// What spock had somebody answer, and what that leaves the character able to do.
#[derive(Clone, Copy, PartialEq)]
struct Answer {
    to: Turn,
    /// What the program returns, or 1 for a special procedure that takes the line.
    returns: Option<i64>,
    may: bool,
}

/// Whose program or special procedure it is, by the place in [`Line::there`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Turn {
    Program(usize),
    Special(usize),
}

#[derive(Default)]
struct Line {
    known: bool,
    walks: bool,
    /// Whether the character may use the command when the line comes.
    may: bool,
    there: Vec<(String, Holder, usize)>,
    typed: bool,
    checked: bool,
    ran: bool,
    could: bool,
    answers: Vec<Answer>,
}

/// Whose turn it was, in this order, and what came of the line if nobody took it.
struct Seen {
    turns: Vec<Turn>,
    end: Option<&'static str>,
    may: bool,
}

enum Interpreter {
    Cpp(Server),
    Rust { falls_through: bool },
}

/// Those of the model `line`.
const OWNERS: [&str; 3] = ["dog", "lamp", "ring"];

const HOLDERS: [Holder; 5] = [
    Holder::Room,
    Holder::Monsters,
    Holder::Floor,
    Holder::Carried,
    Holder::Worn,
];

impl Line {
    fn new(seed: u64) -> Line {
        // Mostly a command that they may use, as only that one gets to the special procedures.
        let may = !seed.is_multiple_of(8);
        Line {
            known: seed % 8 != 1,
            walks: seed % 8 == 2,
            may,
            could: may,
            ..Line::default()
        }
    }

    fn world(&self, falls_through: bool) -> World {
        let affected = |may: bool| Change::Affected(if may { 0 } else { PARALYSED });
        // Those of a list are in the order of their places.
        let mut order: Vec<usize> = (0..self.there.len()).collect();
        order.sort_by_key(|n| self.there[*n].2);
        let owners = order.iter().map(|n| {
            let (_, holder, place) = &self.there[*n];
            let answer = |to| self.answers.iter().find(|a| a.to == to);
            let program = answer(Turn::Program(*n));
            let special = answer(Turn::Special(*n));
            Owner {
                holder: *holder,
                place: if *holder == Holder::Worn { *place } else { 0 },
                program: Some(Program {
                    // Every line.
                    head: vec![Head::Text("all".into()), Head::Number(0)],
                    then: program.map(|a| affected(a.may)),
                    goes: None,
                    returns: program.map_or(Some(1), |a| a.returns),
                }),
                special: Some(Special {
                    then: special.map(|a| affected(a.may)),
                    takes: special.is_none_or(|a| a.returns.is_some() && !falls_through),
                }),
            }
        });
        World {
            character: vec![Change::Level(60), affected(self.may)],
            aliases: Vec::new(),
            owners: owners.collect(),
            is_handed_on: false,
            no_specials: false,
        }
    }

    fn see(&self, interpreter: &mut Interpreter) -> Seen {
        let line = match (self.known, self.walks) {
            (false, _) => "qqq",
            (true, true) => "north",
            (true, false) => "kill",
        };
        let result = match interpreter {
            Interpreter::Cpp(server) => {
                let world = self.world(false);
                server.interpret(&world, line.as_bytes()).unwrap()
            }
            Interpreter::Rust { falls_through } => {
                interpreted(&self.world(*falls_through), line.as_bytes()).1
            }
        };
        let mut order: Vec<usize> = (0..self.there.len()).collect();
        order.sort_by_key(|n| self.there[*n].2);
        let mut seen = Seen {
            turns: Vec::new(),
            end: None,
            may: result.end[3] & PARALYSED == 0,
        };
        for event in &result.events {
            match event {
                Event::Text(text) => {
                    for line in text.lines() {
                        if let Some(rest) = line.trim_matches('\r').strip_prefix("program ") {
                            let owner: usize = rest.split(' ').next().unwrap().parse().unwrap();
                            seen.turns.push(Turn::Program(order[owner]));
                        } else if line.contains("Wanna try") {
                            seen.end = Some("Unknown");
                        } else if line.contains("paralyzed") {
                            seen.end = Some("Refused");
                        }
                    }
                }
                Event::Asked(owner, ..) => seen.turns.push(Turn::Special(order[*owner])),
                Event::Ran(..) => seen.end = Some("Ran"),
            }
        }
        seen
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value, interpreter: &mut Interpreter) -> bool {
        let known = |line: &Line, name: &Value| {
            let mut there = line.there.iter();
            there.position(|(n, ..)| Some(n.as_str()) == name.as_str())
        };
        match action {
            "arrive" => {
                let holder = args[1].as_str().unwrap();
                let holder = HOLDERS.into_iter().find(|h| format!("{h:?}") == holder);
                let (holder, place) = (holder.unwrap(), args[2].as_u64().unwrap() as usize);
                let taken = |(_, h, p): &(String, Holder, usize)| {
                    *h == holder && (*p == place || holder == Holder::Room)
                };
                if self.typed || known(self, &args[0]).is_some() || self.there.iter().any(taken) {
                    return false;
                }
                let name = args[0].as_str().unwrap().to_owned();
                self.there.push((name, holder, place));
                return true;
            }
            "type_line" => return !std::mem::replace(&mut self.typed, true),
            _ if !self.typed => return false,
            _ => {}
        }
        let seen = self.see(interpreter);
        let next = seen.turns.get(self.answers.len()).copied();
        let owner = known(self, &args[0]);
        match action {
            "hear" => {
                let turn = owner.map(Turn::Program);
                if self.checked || turn.is_none() || next != turn {
                    return false;
                }
                self.answers.push(Answer {
                    to: turn.unwrap(),
                    returns: match args[1].as_str().unwrap() {
                        "Nothing" => None,
                        "Passes" => Some(0),
                        _ => Some(1),
                    },
                    may: args[2].as_bool().unwrap(),
                });
            }
            "check" => {
                let through = matches!(next, Some(Turn::Special(_)));
                if self.checked || !(through || next.is_none() && seen.end.is_some()) {
                    return false;
                }
                self.checked = true;
                self.ran = self.walks && seen.end == Some("Ran");
                self.could = seen.may;
            }
            "ask" => {
                let turn = owner.map(Turn::Special);
                if !self.checked || turn.is_none() || next != turn {
                    return false;
                }
                self.answers.push(Answer {
                    to: turn.unwrap(),
                    returns: args[1].as_bool().unwrap().then_some(1),
                    may: args[2].as_bool().unwrap(),
                });
            }
            "run" => {
                if !self.checked || self.ran || next.is_some() || seen.end != Some("Ran") {
                    return false;
                }
                self.ran = true;
            }
            _ => panic!("no such step: {action}"),
        }
        true
    }

    fn state(&self, interpreter: &mut Interpreter) -> Value {
        let seen = if self.typed {
            self.see(interpreter)
        } else {
            Seen {
                turns: Vec::new(),
                end: None,
                may: self.may,
            }
        };
        let name = |n: usize| self.there[n].0.clone();
        let answered = &seen.turns[..self.answers.len().min(seen.turns.len())];
        let whose = |turn: fn(Turn) -> Option<usize>| -> Vec<String> {
            answered.iter().filter_map(|t| turn(*t)).map(name).collect()
        };
        let waits = seen.turns.len() > self.answers.len();
        let stage = match (seen.end, answered.last()) {
            _ if !self.typed => json!("Gathering"),
            (None, Some(Turn::Program(n) | Turn::Special(n))) if !waits => {
                json!({"Taken": name(*n)})
            }
            _ if !self.checked => json!("Programs"),
            (Some("Ran"), _) if !self.ran => json!("Specials"),
            (Some(end), _) => json!(end),
            (None, _) => json!("Specials"),
        };
        // Those who are not there are nowhere in particular, as in the model.
        let of = |owner: &str| {
            let mut there = self.there.iter();
            there.find(|(name, ..)| name == owner)
        };
        let holders = OWNERS.map(|o| {
            let holder = of(o).map_or(Holder::Room, |(_, holder, _)| *holder);
            (o, format!("{holder:?}"))
        });
        let places = OWNERS.map(|o| (o, of(o).map_or(0, |(.., place)| *place)));
        // Which groups are done with follows from what was answered.
        let mut settled: Vec<&str> = Vec::new();
        for answer in &self.answers {
            if let (Turn::Program(n), Some(0)) = (answer.to, answer.returns) {
                settled.push(match self.there[n].1 {
                    Holder::Room => "OfRoom",
                    Holder::Monsters => "OfMonsters",
                    _ => "OfItems",
                });
            }
        }
        json!({
            "known": self.known,
            "walks": self.walks,
            "may": seen.may,
            "could": self.could,
            "stage": stage,
            "present": self.there.iter().map(|(name, ..)| name).collect::<Vec<_>>(),
            "holder": holders,
            "place": places,
            "heard": whose(|turn| match turn {
                Turn::Program(n) => Some(n),
                Turn::Special(_) => None,
            }),
            "settled": settled,
            "asked": whose(|turn| match turn {
                Turn::Special(n) => Some(n),
                Turn::Program(_) => None,
            }),
        })
    }
}

fn main() {
    let mode = std::env::args().nth(1);
    let mut interpreter = match mode.as_deref() {
        Some("--cpp") => {
            let program = std::env::var_os("COMMANDS").expect("COMMANDS is not set");
            Interpreter::Cpp(Server::new(program.as_ref()))
        }
        Some("--rust") => Interpreter::Rust {
            falls_through: false,
        },
        Some("--falls-through") => Interpreter::Rust {
            falls_through: true,
        },
        _ => panic!("--cpp, --rust or --falls-through"),
    };
    let mut line = Line::default();
    for request in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&request.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => line = Line::new(request["seed"].as_u64().unwrap()),
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let action = action.strip_prefix("Line::").unwrap();
                if !line.step(action, &request["args"], &mut interpreter) {
                    outcome = "refused";
                }
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        }
        let state = line.state(&mut interpreter);
        println!("{}", json!({"outcome": outcome, "state": state}));
        std::io::stdout().flush().unwrap();
    }
}
