//! Lets `spock test` have two of a group give, bank, drop, take and split their gold: the driver for
//! the tests in spec/purses.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `PLACES` names
//! (`drive/places.c`), and with `--rust` the `World` of `game`. How much is in each purse it reads
//! there. No server keeps how much gold was made and destroyed: that is what the steps asked for.
//!
//! `--loses-the-rest` is the Rust one that splits as the C++ server did before patch 0151.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use conformance::places::{GROUP, Ours, Seen, Server, Step, makes_sense};
use serde_json::{Value, json};

enum Table {
    Cpp(Server),
    Rust(Box<Ours>, bool),
}

/// The first leads the group. Each has a bank, called so.
const HANDS: [&str; 2] = ["ann", "ben"];
const BANK_OF: &str = "bank_of_";

struct Driver {
    table: Table,
    /// The piles that lie there, by name.
    piles: BTreeMap<String, usize>,
    /// How many ever lay there.
    came: usize,
    made: i64,
    destroyed: i64,
    seen: Seen,
}

fn hand(name: &str) -> Option<usize> {
    HANDS.iter().position(|hand| *hand == name)
}

impl Driver {
    fn reset(&mut self) {
        self.piles.clear();
        (self.came, self.made, self.destroyed) = (0, 0, 0);
        let rooms = [(false, false)];
        self.seen = match &mut self.table {
            Table::Cpp(server) => server.begin(&rooms),
            Table::Rust(ours, _) => {
                **ours = Ours::begin(&rooms);
                ours.seen()
            }
        };
        for _ in HANDS {
            let room = Some(0);
            let monster = false;
            assert!(self.does(&Step::Character { monster, room }));
        }
        // Whoever begins to follow somebody is in no group yet.
        assert!(self.does(&Step::Follow(1, 0)));
        for who in 0..HANDS.len() {
            assert!(self.does(&Step::Flags(who, GROUP)));
        }
    }

    /// False if it is refused.
    fn does(&mut self, step: &Step) -> bool {
        let can = makes_sense(&self.seen, step);
        match &mut self.table {
            Table::Cpp(server) => {
                // Whoever has too little is refused by the server itself, and nothing may change
                // then. But a drop has to make a pile here.
                if can || !matches!(step, Step::Drops(..)) {
                    self.seen = server.step(step);
                }
                can
            }
            Table::Rust(ours, loses_the_rest) => {
                let took = ours.step(step).is_ok();
                if let (true, true, Step::Splits(who, coins)) = (took, *loses_the_rest, step) {
                    let rest = *coins as usize % HANDS.len();
                    ours.step(&Step::Gold(*who, -(rest as i32))).unwrap();
                }
                self.seen = ours.seen();
                took
            }
        }
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &[Value]) -> bool {
        let name = |n: usize| args[n].as_str().unwrap();
        let amount = || args.last().unwrap().as_i64().unwrap();
        let Some(one) = hand(name(0)) else {
            return false;
        };
        match action {
            "give" => match hand(name(1)) {
                Some(other) => self.does(&Step::Gives(one, other, amount() as u32)),
                None => false,
            },
            "deposit" => self.does(&Step::Banks(one, amount() as i32)),
            "withdraw" => self.does(&Step::Banks(one, -amount() as i32)),
            "find" => {
                let found = self.does(&Step::Gold(one, amount() as i32));
                if found {
                    self.made += amount();
                }
                found
            }
            "lose" => {
                let lost = self.does(&Step::Gold(one, -amount() as i32));
                if lost {
                    self.destroyed += amount();
                }
                lost
            }
            "drop" => {
                let is_pile = hand(name(1)).is_none() && !name(1).starts_with(BANK_OF);
                if !is_pile || self.piles.contains_key(name(1)) {
                    return false;
                }
                let dropped = self.does(&Step::Drops(one, amount() as u32));
                if dropped {
                    self.piles.insert(name(1).to_owned(), self.came);
                    self.came += 1;
                }
                dropped
            }
            "gather" => match self.piles.get(name(1)).copied() {
                Some(pile) => {
                    let gathered = self.does(&Step::Gets(one, pile));
                    let items = &self.seen.items;
                    self.piles.retain(|_, pile| items.contains_key(pile));
                    gathered
                }
                None => false,
            },
            "split" => self.does(&Step::Splits(one, amount() as u32)),
            _ => panic!("no such step: {action}"),
        }
    }

    fn state(&self) -> Value {
        let mut has: BTreeMap<String, i64> = BTreeMap::new();
        for (who, name) in HANDS.iter().enumerate() {
            let is = &self.seen.characters[&who];
            has.insert((*name).to_owned(), is.in_hand);
            has.insert(format!("{BANK_OF}{name}"), is.in_bank);
        }
        // All that lies there is known, and is gold.
        assert_eq!(self.seen.items.len(), self.piles.len());
        for (name, pile) in &self.piles {
            has.insert(name.clone(), self.seen.items[pile].coins.expect("gold"));
        }
        let is_open: Vec<_> = has.keys().cloned().collect();
        for name in ["pile", "heap"] {
            has.entry(name.to_owned()).or_insert(0);
        }
        let has: Vec<_> = has.into_iter().collect();
        let (made, destroyed) = (self.made, self.destroyed);
        json!({"gold": {"is_open": is_open, "has": has, "made": made, "destroyed": destroyed}})
    }
}

fn main() {
    let mode = std::env::args().nth(1).expect("a mode");
    let rust = |loses_the_rest| Table::Rust(Box::new(Ours::begin(&[])), loses_the_rest);
    let table = match mode.as_str() {
        "--cpp" => {
            let program = std::env::var_os("PLACES").expect("PLACES is not set");
            Table::Cpp(Server::new(program.as_ref()))
        }
        "--rust" => rust(false),
        "--loses-the-rest" => rust(true),
        mode => panic!("no such table: {mode}"),
    };
    let mut driver = Driver {
        table,
        piles: BTreeMap::new(),
        came: 0,
        made: 0,
        destroyed: 0,
        seen: Seen::default(),
    };
    for request in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&request.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => driver.reset(),
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let (_, action) = action.split_once("::").unwrap();
                if !driver.step(action, request["args"].as_array().unwrap()) {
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
