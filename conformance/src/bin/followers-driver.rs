//! Lets `spock test` have people follow, charm, group and order each other: the driver for the tests in
//! spec/followers.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `TELLING` names
//! (`drive/telling.c`), and with `--rust` the `following` of `game`. All that a command does is done by
//! typing it. A step that the command would take for another one, such as putting out for taking in,
//! this program refuses: it looks at how things are. Everything else the server has to refuse.
//!
//! `--leads-on` is the Rust one with a mistake that spock must notice: a group outlives that its leader
//! follows somebody.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use conformance::following::AFF_GROUP;
use conformance::land::{Character, Land, Room};
use conformance::movement::flag::{ACT_IMMORTAL, ACT_ISNPC, AFF_CHARM};
use conformance::telling::{Company, Does, Event, Ours, Say, Scene, Server, Way};
use game::commands::Command;
use game::sight::View;
use serde_json::{Value, json};

/// As the model has them. Each may follow anybody and take in anybody: they are immortal, and players
/// are of the highest trust.
const KINDS: [&str; 3] = ["Player", "Monster", "Wild"];
const HIGHEST: i64 = 9;
const STANDING: i64 = 8;

/// How many can come in one run: no more than it has steps.
const COMING: usize = 40;

fn everybody() -> Scene {
    let one = |number: usize| {
        let kind = number % KINDS.len();
        Character {
            words: word(number).as_bytes().into(),
            name: word(number).as_bytes().into(),
            body: if kind == 0 {
                0
            } else {
                ACT_ISNPC | ACT_IMMORTAL
            },
            trust: if kind == 0 { HIGHEST } else { 0 },
            affected: if kind == 2 { AFF_CHARM } else { 0 },
            level: 40,
            position: STANDING,
            ..Character::default()
        }
    };
    let all = 0..COMING * KINDS.len();
    Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters: all.clone().map(one).collect(),
            ..Land::default()
        },
        connections: all.map(Some).collect(),
        ..Scene::default()
    }
}

/// What means one of them. None is the beginning of another.
fn word(number: usize) -> String {
    let letter = |n: usize| char::from(b'a' + n as u8);
    format!("who{}{}", letter(number / 26), letter(number % 26))
}

enum Game {
    Cpp(Server),
    Rust(Box<Ours<'static>>),
}

struct Driver {
    scene: &'static Scene,
    game: Game,
    leads_on: bool,
    /// By name, those who are there.
    known: BTreeMap<String, usize>,
    /// How many ever came.
    came: usize,
    company: Vec<Option<Company>>,
    flags: Vec<i64>,
}

impl Driver {
    fn reset(&mut self) {
        self.known.clear();
        self.came = 0;
        match &mut self.game {
            Game::Cpp(server) => server.lay_out(self.scene),
            Game::Rust(ours) => **ours = Ours::new(self.scene),
        }
        self.look();
    }

    fn look(&mut self) {
        let before = std::mem::take(&mut self.flags);
        (self.company, self.flags) = match &mut self.game {
            Game::Cpp(server) => (server.company(), server.magic().0),
            Game::Rust(ours) => (ours.company(), ours.magic().0),
        };
        if self.leads_on && !before.is_empty() {
            for (who, flags) in self.flags.iter_mut().enumerate() {
                let is = self.company[who].as_ref();
                if is.is_some_and(|is| is.leader.is_some()) {
                    *flags |= before[who] & AFF_GROUP;
                }
            }
        }
    }

    /// Whether they read this.
    fn types(&mut self, who: usize, command: &str, other: usize, text: &str) -> bool {
        let (command, behind) = command.split_once(' ').unwrap_or((command, ""));
        let does = Say::Do(Does {
            who,
            command: Command::find(command.as_bytes()).expect("a command"),
            argument: format!(" {}", behind.replace("{}", &word(other)))
                .into_bytes()
                .into(),
        });
        let events = match &mut self.game {
            Game::Cpp(server) => server.say(&does),
            Game::Rust(ours) => ours.say(&does),
        };
        self.look();
        reads(&events, who, text)
    }

    fn is(&self, who: usize) -> &Company {
        self.company[who].as_ref().expect("they are there")
    }

    fn has(&self, who: usize, flag: i64) -> bool {
        self.flags[who] & flag != 0
    }

    /// Those whom somebody follows, from the first on.
    fn above(&self, who: usize) -> impl Iterator<Item = usize> {
        let up = std::iter::successors(self.is(who).leader, |who| self.is(*who).leader);
        // In a circle it would go on for ever, but no longer than all of them.
        up.take(self.known.len())
    }

    fn comes(&mut self, name: String, kind: &str) -> bool {
        let kind = KINDS.iter().position(|is| *is == kind).expect("a kind");
        let who = self.came * KINDS.len() + kind;
        match &mut self.game {
            Game::Cpp(server) => server.come(Way::Alone, who, 0),
            Game::Rust(ours) => ours.come(Way::Alone, who, 0),
        };
        self.came += 1;
        self.known.insert(name, who);
        self.look();
        true
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        let name = |n: usize| args[n].as_str().unwrap().to_owned();
        let known = |n: usize| self.known.get(&name(n)).copied();
        if action == "come" {
            return known(0).is_none() && self.comes(name(0), &name(1));
        }
        let Some(one) = known(0) else {
            return false;
        };
        match action {
            "go" => {
                match &mut self.game {
                    Game::Cpp(server) => server.leaves(one),
                    Game::Rust(ours) => ours.leaves(one),
                };
                self.known.retain(|_, who| *who != one);
                self.look();
                return true;
            }
            "stop" => return self.types(one, "follow {}", one, "You stop following"),
            "wears_off" => {
                if self.is(one).charms.is_empty() {
                    return false;
                }
                match &mut self.game {
                    Game::Cpp(server) => server.wears_off(one),
                    Game::Rust(ours) => ours.wears_off(one),
                };
                self.look();
                return true;
            }
            _ => {}
        }
        let Some(other) = known(1) else {
            return false;
        };
        let is_led = |who: usize| self.is(who).leader.is_some();
        match action {
            "follow" if is_led(one) => false,
            "change" if !is_led(one) || one == other => false,
            "follow" | "change" => self.types(one, "follow {}", other, "You now follow"),
            "lose" => {
                let followed = self.is(other).leader == Some(one);
                self.types(one, "lose {}", other, "");
                followed && self.is(other).leader.is_none()
            }
            "charm" if is_led(other) => false,
            "charm_away" if !is_led(other) => false,
            "charm" | "charm_away" => self.charms(one, other),
            "charm_in_vain" => {
                let above = self.above(one).any(|who| who == other);
                (one == other || above) && !self.charms(one, other)
            }
            "take_in" if self.has(other, AFF_GROUP) => false,
            "put_out" if !self.has(other, AFF_GROUP) => false,
            "take_in" => {
                let may = self.world_lets_in(one, other);
                self.types(one, "group {}", other, "");
                let is_in = self.has(other, AFF_GROUP);
                assert!(may.is_none_or(|may| may == is_in), "`take_in` differs");
                is_in
            }
            "put_out" => {
                self.types(one, "group {}", other, "");
                !self.has(other, AFF_GROUP)
            }
            "order" => {
                let Some(third) = known(2) else {
                    return false;
                };
                let follow = format!("order {} follow {{}}", word(other));
                self.types(one, &follow, third, "Ok.")
            }
            _ => panic!("no such step: {action}"),
        }
    }

    /// What `World::take_in` says itself, whatever the command looks at before it.
    fn world_lets_in(&self, leader: usize, who: usize) -> Option<bool> {
        let Game::Rust(ours) = &self.game else {
            return None;
        };
        let [leader, who] = [leader, who].map(|who| ours.land.characters[who]);
        Some(ours.world().may_take_in(leader, who).is_ok())
    }

    fn charms(&mut self, leader: usize, who: usize) -> bool {
        let events = match &mut self.game {
            Game::Cpp(server) => server.charm(who, leader),
            Game::Rust(ours) => ours.charm(who, leader),
        };
        self.look();
        reads(&events, who, "You now follow")
    }

    fn state(&self) -> Value {
        let name = |who: usize| {
            let mut known = self.known.iter();
            known.find(|(_, n)| **n == who).unwrap().0.as_str()
        };
        let all = |is: &dyn Fn(usize) -> bool| {
            let known = self.known.iter().filter(|(_, who)| is(**who));
            known.map(|(name, _)| name.as_str()).collect::<Vec<_>>()
        };
        let pairs = |of: &dyn Fn(usize) -> Vec<usize>| {
            let known = self.known.iter();
            let pairs = known.flat_map(|(one, who)| {
                let others = of(*who).into_iter();
                others.map(|other| (one.as_str(), name(other)))
            });
            pairs.collect::<Vec<_>>()
        };
        json!({
            "there": all(&|_| true),
            "monsters": all(&|who| who % KINDS.len() != 0),
            "joined": all(&|who| self.is(who).leader.is_some()),
            "with": pairs(&|who| self.is(who).leader.into_iter().collect()),
            "under": pairs(&|who| self.above(who).collect()),
            "charmed": all(&|who| self.has(who, AFF_CHARM)),
            "by_magic": all(&|who| !self.is(who).charms.is_empty()),
            "grouped": all(&|who| self.has(who, AFF_GROUP)),
        })
    }
}

fn reads(events: &[Event], who: usize, text: &str) -> bool {
    events.iter().any(|event| match event {
        Event::Read(one, read) => *one == who && read.as_bytes().starts_with(text.as_bytes()),
        _ => false,
    })
}

fn main() {
    let mode = std::env::args().nth(1).expect("a mode");
    let scene: &'static Scene = Box::leak(Box::new(everybody()));
    let rust = || Game::Rust(Box::new(Ours::new(scene)));
    let mut driver = Driver {
        scene,
        game: match mode.as_str() {
            "--cpp" => {
                let program = std::env::var_os("TELLING").expect("TELLING is not set");
                Game::Cpp(Server::new(program.as_ref()))
            }
            "--rust" | "--leads-on" => rust(),
            mode => panic!("no such game: {mode}"),
        },
        leads_on: mode == "--leads-on",
        known: BTreeMap::new(),
        came: 0,
        company: Vec::new(),
        flags: Vec::new(),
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
