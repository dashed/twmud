//! Takes the steps of spec/blackjack.spock through the two command handlers.
//! Only the model names chairs. To find who is at the table and whether a hand
//! is still open, ask each player to peek. The story takes the last seat and
//! tests the real connections and purses.
use std::io::{BufRead, Write};

use conformance::land::{Character, Land, Own, Room};
use conformance::telling::{Does, Event, Ours, Say, Scene, Server, Way};
use game::commands::Command;
use serde_json::{Value, json};

const WHO: [&str; 3] = ["ann", "bob", "cid"];
const CHAIRS: [&str; 2] = ["one", "two"];
const OUTSIDE: usize = 0;
const CASINO: usize = 1;
const STAKE: i64 = 100;

fn scene() -> Scene {
    Scene {
        land: Land {
            rooms_before: 2627,
            rooms: vec![Room::default(); 2],
            characters: WHO
                .into_iter()
                .map(|name| Character {
                    room: Some(OUTSIDE),
                    words: name.into(),
                    name: name.into(),
                    level: 40,
                    position: 8,
                    own: Some(Own {
                        gold: [100_000, 0],
                        ..Own::default()
                    }),
                    ..Character::default()
                })
                .collect(),
            ..Land::default()
        },
        connections: (0..WHO.len()).map(Some).collect(),
        ..Scene::default()
    }
}

enum Game<'a> {
    Cpp(Server),
    Rust(Box<Ours<'a>>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    Outside,
    Standing,
    Sitting,
    Playing,
}

impl Game<'_> {
    fn goes(&mut self, person: usize, room: usize) {
        match self {
            Self::Cpp(game) => game.come(Way::Alone, person, room),
            Self::Rust(game) => game.come(Way::Alone, person, room),
        };
    }

    fn asks(&mut self, who: usize, name: &str) -> Vec<u8> {
        let command = Command::all()
            .find(|c| c.name() == name)
            .expect("a command");
        let argument = if name == "bet" {
            STAKE.to_string()
        } else {
            String::new()
        };
        let request = Say::Do(Does {
            who,
            command,
            argument: argument.as_str().into(),
        });
        let events = match self {
            Self::Cpp(game) => game.say(&request),
            Self::Rust(game) => game.say(&request),
        };
        let mut words = vec![];
        for event in events {
            if let Event::Read(reader, text) = event
                && reader == who
            {
                words.extend_from_slice(text.as_bytes());
            }
        }
        words
    }

    fn sees(&mut self, who: usize) -> Visit {
        let reply = self.asks(who, "peek");
        match reply.as_slice() {
            b"So you think you are in a casino?\n\r" => Visit::Outside,
            b"You are not sitting at the blackjack table yet.\n\r" => Visit::Standing,
            b"You are not playing a game of blackjack yet!\n\r" => Visit::Sitting,
            bytes if bytes.starts_with(b"You peek at your hand:") => Visit::Playing,
            _ => panic!("unexpected reply to peek"),
        }
    }

    /// The purse starts well below its ceiling. Compare the coins with the actual
    /// deal, also for the hands that begin and end in the same command.
    fn wagers(&mut self, who: usize) -> bool {
        let had = self.gold(who);
        let text = self.asks(who, "bet");
        let says = |line: &[u8]| text.windows(line.len()).any(|words| words == line);
        assert!(says(b"You are dealt:"));
        let player = says(b"You get a blackjack!");
        let dealer = says(b"The dealer grins evilly as he gets a blackjack!");
        let won = if player { STAKE * 5 / 2 } else { 0 };
        assert_eq!(self.gold(who), had - STAKE + won);
        !player && !dealer
    }

    fn settles(&mut self, who: usize) {
        let had = self.gold(who);
        let text = self.asks(who, "stay");
        let won = if text.ends_with(b"You win!!\n\r") {
            STAKE * 2
        } else if text.ends_with(b"You tie.\n\r") {
            STAKE
        } else {
            assert!(text.ends_with(b"You lose.\n\r"));
            0
        };
        assert_eq!(self.gold(who), had + won);
    }

    fn gold(&mut self, who: usize) -> i64 {
        (match self {
            Self::Cpp(game) => game.purses(),
            Self::Rust(game) => game.purses(),
        })[who][0]
    }
}

struct Driver<'a> {
    game: Game<'a>,
    // The label that the model gave the chair. Neither server takes a
    // requested chair number. An unavailable label is no command.
    chair: [Option<usize>; WHO.len()],
    stays_open: bool,
}

impl<'a> Driver<'a> {
    fn new(scene: &'a Scene, mode: &str) -> Self {
        let game = match mode {
            "--cpp" => {
                let program = std::env::var_os("TELLING").expect("TELLING");
                let mut server = Server::new(program.as_ref());
                server.lay_out(scene);
                Game::Cpp(server)
            }
            "--rust" | "--stays-open" => Game::Rust(Box::new(Ours::new(scene))),
            _ => panic!("no such game"),
        };
        Self {
            game,
            chair: [None; WHO.len()],
            stays_open: mode == "--stays-open",
        }
    }

    fn step(&mut self, action: &str, args: &[Value]) -> bool {
        let who = WHO.iter().position(|name| args[0] == *name).unwrap();
        let before = self.game.sees(who);
        match action {
            "enters" => {
                self.game.goes(who, CASINO);
                return true;
            }
            "leaves" => {
                if before == Visit::Outside {
                    return false;
                }
                self.game.goes(who, OUTSIDE);
                return true;
            }
            _ => {}
        }
        let chair = CHAIRS.iter().position(|name| args[1] == *name).unwrap();
        let has = self.chair[who] == Some(chair);
        if action == "sits" {
            if before == Visit::Outside
                || (!has && (self.chair[who].is_some() || self.chair.contains(&Some(chair))))
            {
                return false;
            }
            self.game.asks(who, "sit");
            self.chair[who] = Some(chair);
            return true;
        }
        if self.chair[who].is_some() && !has {
            return false;
        }
        match action {
            "rises" => {
                if has {
                    self.game.asks(who, "stand");
                }
                has
            }
            "wagers" if before == Visit::Sitting => {
                // Opening blackjacks start and finish together. At most four
                // can come up in this pack and four after the next shuffle.
                for _ in 0..9 {
                    if self.game.wagers(who) {
                        return true;
                    }
                    assert!(self.game.sees(who) == Visit::Sitting);
                }
                panic!("no open hand")
            }
            "settles" if before == Visit::Playing => {
                if !self.stays_open {
                    self.game.settles(who);
                }
                true
            }
            "wagers" | "settles" => {
                let gold = self.game.gold(who);
                self.game
                    .asks(who, if action == "wagers" { "bet" } else { "stay" });
                assert_eq!(self.game.gold(who), gold);
                false
            }
            _ => panic!("no such step"),
        }
    }

    fn state(&mut self) -> Value {
        let (mut here, mut seated, mut playing) = (vec![], vec![], vec![]);
        for (who, name) in WHO.into_iter().enumerate() {
            let at = self.game.sees(who);
            if at != Visit::Outside {
                here.push(name);
            }
            if matches!(at, Visit::Sitting | Visit::Playing) {
                let seat = (
                    name,
                    CHAIRS[self.chair[who].expect("nobody sits without asking")],
                );
                seated.push(seat);
                if at == Visit::Playing {
                    playing.push(seat);
                }
            } else {
                self.chair[who] = None;
            }
        }
        if let Game::Rust(game) = &self.game {
            assert!(game.land.world.check().is_empty());
        }
        // Each one just answered a peek on their own connection.
        json!({"here":here,"linked":WHO,"seated":seated,"playing":playing})
    }
}

fn main() {
    let scene = scene();
    let mode = std::env::args().nth(1).expect("a mode");
    let mut driver = None;
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => driver = Some(Driver::new(&scene, &mode)),
            Some("step") => {
                let action = request["action"]
                    .as_str()
                    .unwrap()
                    .split_once("::")
                    .unwrap()
                    .1;
                if !driver
                    .as_mut()
                    .unwrap()
                    .step(action, request["args"].as_array().unwrap())
                {
                    outcome = "refused";
                }
            }
            Some("quit") => break,
            _ => panic!("no such request"),
        }
        let state = driver.as_mut().unwrap().state();
        println!("{}", json!({"state":state,"outcome":outcome}));
        std::io::stdout().flush().unwrap();
    }
}
