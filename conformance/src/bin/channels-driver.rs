//! Speaks on channels, blocks them and turns the quests on and off as `spock test` asks
//! (spec/channels.spock), in the C++ server or in `game`, and tells who listens to what and who has
//! heard what was said. `--share` is the one in `game` with a mistake.

use std::collections::BTreeSet;
use std::io::{BufRead, Write};

use conformance::land::{Character, Land, Room};
use conformance::speech::Voices;
use conformance::telling::{Does, Event, Ours, Say, Scene, Server};
use game::commands::Command;
use serde_json::{Value, json};

/// As the model has them, and how much of a god each is.
const PEOPLE: [(&str, i64); 3] = [("ann", 0), ("ben", 0), ("zeus", 9)];
/// `COM_*` in channels.h.
const CHANNELS: [(&str, i64); 3] = [("newbie", 0x2000), ("quest", 0x100), ("imp", 0x2)];
/// Those of the other channels of mortals, which only `deafen` blocks here.
const OTHERS: i64 = 0x5edc;
const GOD: usize = 2;
const QUEST: usize = 1;
const STANDING: i64 = 8;
/// So that nobody gets too tired to say something.
const MANA: i16 = i16::MAX;

fn everybody() -> Scene {
    let one = |(name, trust): (&str, i64)| Character {
        words: name.into(),
        name: name.into(),
        room: Some(0),
        trust,
        level: 40,
        position: STANDING,
        ..Character::default()
    };
    Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters: PEOPLE.map(one).into(),
            ..Land::default()
        },
        connections: (0..PEOPLE.len()).map(Some).collect(),
        ..Scene::default()
    }
}

struct Driver {
    scene: &'static Scene,
    /// None for the world of `game`.
    server: Option<Server>,
    ours: Box<Ours<'static>>,
    shares: bool,
    said: Option<(usize, usize)>,
    heard: BTreeSet<usize>,
}

impl Driver {
    fn reset(&mut self) {
        *self.ours = Ours::new(self.scene);
        for who in self.ours.land.characters.clone() {
            self.ours.land.world.mana_comes_back(who, MANA as u32, MANA);
        }
        if let Some(server) = &mut self.server {
            server.lay_out(self.scene);
            server.takes_points_of(&self.ours);
        }
        self.said = None;
        self.heard.clear();
    }

    fn voices(&mut self) -> Voices {
        match &mut self.server {
            Some(server) => server.voices(),
            None => self.ours.voices(),
        }
    }

    fn blocks(&mut self) -> BTreeSet<(usize, usize)> {
        let people = self.voices().people;
        let all = (0..PEOPLE.len()).flat_map(|who| (0..CHANNELS.len()).map(move |n| (who, n)));
        let blocks = all.filter(|(who, n)| people[*who].blocks & CHANNELS[*n].1 != 0);
        blocks.collect()
    }

    fn types(&mut self, who: usize, command: &str, argument: &str) -> Vec<Event> {
        let does = Say::Do(Does {
            who,
            command: Command::find(command.as_bytes()).expect("a command"),
            argument: format!(" {argument}").into_bytes().into(),
        });
        match &mut self.server {
            Some(server) => server.say(&does),
            None => self.ours.say(&does),
        }
    }

    /// Whether `channels` lists it, which it does if it can reach them now.
    fn reaches(&mut self, who: usize, channel: usize) -> bool {
        let name = format!("{} ", CHANNELS[channel].0);
        let events = self.types(who, "channels", "");
        events.iter().any(|event| reads(event, &name).is_some())
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        let of = |n: usize, among: &[(&str, i64)]| {
            let name = args[n].as_str().unwrap();
            let is = among.iter().position(|(one, _)| *one == name);
            is.expect("as the model has them")
        };
        let person = || of(0, &PEOPLE);
        let channel = || of(1, &CHANNELS);
        let said = match action {
            "quests_are" => {
                let how = if args[0] == true {
                    "activate"
                } else {
                    "deactivate"
                };
                self.types(GOD, "qcontrol", how);
                None
            }
            "deafen" => {
                self.types(person(), "deafen", "");
                None
            }
            "turn" => {
                self.turn(person(), channel());
                None
            }
            "speak" | "speak_in_vain" => {
                let (who, channel) = (person(), channel());
                if self.reaches(who, channel) != (action == "speak") {
                    return false;
                }
                let events = self.types(who, CHANNELS[channel].0, "well");
                (action == "speak").then_some((who, channel, events))
            }
            _ => panic!("no such step: {action}"),
        };
        self.said = said.as_ref().map(|(who, channel, _)| (*who, *channel));
        let events = said.iter().flat_map(|(.., events)| events);
        self.heard = events.filter_map(|event| reads(event, "well")).collect();
        true
    }

    fn turn(&mut self, who: usize, channel: usize) {
        self.types(who, CHANNELS[channel].0, "");
        if self.shares && CHANNELS[channel].0 == "newbie" {
            let blocks = self.blocks();
            if blocks.contains(&(who, channel)) != blocks.contains(&(who, QUEST)) {
                self.types(who, CHANNELS[QUEST].0, "");
            }
        }
    }

    /// Who has blocked the channels that the model has no names for: all of them or none.
    fn others(&mut self) -> BTreeSet<&'static str> {
        let people = self.voices().people.into_iter().zip(PEOPLE);
        let deaf = people.filter(|(person, (name, _))| match person.blocks & OTHERS {
            0 => false,
            OTHERS => true,
            some => panic!("{name} blocks {some:#x} of the others"),
        });
        deaf.map(|(_, (name, _))| name).collect()
    }

    fn state(&mut self) -> Value {
        let pair = |(who, channel): (usize, usize)| [PEOPLE[who].0, CHANNELS[channel].0];
        json!({
            "blocked": self.blocks().into_iter().map(pair).collect::<Vec<_>>(),
            "others": self.others(),
            "quests": self.voices().has_quests,
            "said": self.said.map(pair).into_iter().collect::<Vec<_>>(),
            "heard": self.heard.iter().map(|who| PEOPLE[*who].0).collect::<Vec<_>>(),
        })
    }
}

/// Who reads this, if it is in what somebody reads.
fn reads(event: &Event, text: &str) -> Option<usize> {
    let Event::Read(who, read) = event else {
        return None;
    };
    let mut parts = read.as_bytes().windows(text.len());
    parts.any(|part| part == text.as_bytes()).then_some(*who)
}

fn main() {
    let mode = std::env::args().nth(1).expect("a mode");
    let scene: &'static Scene = Box::leak(Box::new(everybody()));
    let mut driver = Driver {
        scene,
        server: match mode.as_str() {
            "--cpp" => {
                let program = std::env::var_os("TELLING").expect("TELLING is not set");
                Some(Server::new(program.as_ref()))
            }
            "--rust" | "--share" => None,
            mode => panic!("no such game: {mode}"),
        },
        ours: Box::new(Ours::new(scene)),
        shares: mode == "--share",
        said: None,
        heard: BTreeSet::new(),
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
