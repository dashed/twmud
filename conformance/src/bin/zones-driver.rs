//! Lets `spock test` drive the zones: the driver for the tests in spec/zones_driven.slow.
//!
//! With `--cpp` they are the server's own, in the program that `ZONES` names (`drive/zones.c`), and
//! with `--rust` those of `game::zones`, both in the small world in the directory `ZONES_LIB`
//! (`conformance::zones::small::driven`). `--looks-for-nobody` is a Rust game with
//! a mistake, which spock must notice.
//!
//! All of the state is read from what the two print of their world.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::Command;

use conformance::drive::Program;
use conformance::zones::{Game, Mistake, Step};
use game::world::number::{RoomNumber, ZoneNumber};
use game::world::template;
use serde_json::{Value, json};

/// As the model has them. They are the zones of the world in the same order.
const ZONES: [&str; 5] = ["void", "quiet", "stage", "open", "shut"];
/// The first is a god.
const PLAYERS: [&str; 3] = ["god", "mortal", "other"];

enum Side {
    Cpp(Box<Program>),
    Rust(Box<Game>),
}

impl Side {
    fn new(mode: &str) -> Side {
        let mistake = match mode {
            "--cpp" => None,
            "--rust" | "--never-sweeps" => Some(Mistake::None),
            "--looks-for-nobody" => Some(Mistake::LooksForNobody),
            _ => panic!("no such zones: {mode}"),
        };
        let path = |name| PathBuf::from(std::env::var_os(name).expect("the variable is not set"));
        let lib = path("ZONES_LIB");
        match mistake {
            None => {
                let mut program = Program::start(Command::new(path("ZONES")).current_dir(lib));
                program.lines("seed 1");
                program.lines("load");
                Side::Cpp(Box::new(program))
            }
            Some(mistake) => {
                let loaded = template::load(&conformance::world::files(&lib));
                let loaded = loaded.unwrap_or_else(|e| panic!("{e}"));
                let mut game = Game::new(loaded.definitions, 1);
                game.mistake = mistake;
                Side::Rust(Box::new(game))
            }
        }
    }

    fn does(&mut self, step: Step) -> Vec<String> {
        match self {
            Side::Cpp(program) => program.lines(&step.to_string()),
            Side::Rust(game) => game.does(step),
        }
    }
}

/// What there is now.
#[derive(Default)]
struct Seen {
    ages: [i64; 5],
    swept: [bool; 5],
    timers: [i64; 5],
    monsters: [i64; 5],
    /// Where in the first room of each zone the first monster stands.
    first_monster: [usize; 5],
    keys: [usize; 5],
}

struct Driver {
    side: Side,
    /// Where each player is who has come to the game, and whether they are connected. The driver says
    /// who is who: in a room one player looks like another.
    never_sweeps: bool,
    players: [Option<(usize, bool)>; 3],
}

fn place(names: &[&str], name: &Value) -> usize {
    let name = name.as_str().unwrap();
    names.iter().position(|one| *one == name).unwrap()
}

fn first_room(zone: usize) -> RoomNumber {
    RoomNumber(conformance::zones::small::room(zone, 0).into())
}

impl Driver {
    fn new(mode: &str) -> Driver {
        let mut side = Side::new(mode);
        side.does(Step::Start);
        Driver {
            side,
            never_sweeps: mode == "--never-sweeps",
            players: [None; 3],
        }
    }

    fn goes(&mut self, who: usize, zone: usize) {
        let (room, god) = (first_room(zone), who == 0);
        self.side.does(Step::Player { who, room, god });
        self.players[who] = Some((zone, true));
    }

    fn look(&mut self) -> Seen {
        let mut seen = Seen::default();
        for line in self.side.does(Step::Zones) {
            let words: Vec<i64> = line
                .split(' ')
                .skip(1)
                .map(|n| n.parse().unwrap())
                .collect();
            let zone = words[0] as usize;
            seen.ages[zone] = words[1];
            seen.swept[zone] = words[2] != 0;
        }
        let mut players = [0; 5];
        let (mut zone, mut nth) = (0, 0);
        for line in self.side.does(Step::State) {
            let mut words = line.split(' ');
            match words.next().unwrap() {
                "room" => {
                    let room: usize = words.next().unwrap().parse().unwrap();
                    (zone, nth) = (room / 10, 0);
                }
                "player" => {
                    players[zone] += 1;
                    nth += 1;
                }
                "monster" => {
                    if seen.monsters[zone] == 0 {
                        seen.first_monster[zone] = nth;
                    }
                    seen.monsters[zone] += 1;
                    nth += 1;
                }
                "here" => seen.keys[zone] += 1,
                "timer" if words.nth(1) == Some("zone") => {
                    seen.timers[words.next().unwrap().parse::<usize>().unwrap()] += 1;
                }
                "timer" | "next" => {}
                _ => panic!("{line:?} is not expected here"),
            }
        }
        // Whoever is not where they went was idle in a zone that was swept.
        for (at, connected) in self.players.iter_mut().flatten() {
            if seen.swept[*at] && !*connected && players[*at] == 0 {
                *at = 0;
            }
        }
        for (zone, there) in players.into_iter().enumerate() {
            let all = self.players.iter().flatten();
            let should = all.filter(|(at, _)| *at == zone).count();
            assert_eq!(there, should, "players in zone {zone}");
        }
        seen
    }

    /// Do this step of the model, or refuse it.
    fn step(&mut self, action: &str, args: &[Value]) -> bool {
        let zone = |which: usize| place(&ZONES, &args[which]);
        let number = |zone| ZoneNumber(zone as u16);
        match action {
            "hour" => {
                self.side.does(Step::Hour);
            }
            "goes_off" => {
                if self.look().timers[zone(0)] == 0 {
                    return false;
                }
                self.side.does(Step::Fire(number(zone(0))));
            }
            "god_resets" | "god_sweeps" => {
                // The bound in spec/zones_driven.slow is for the finite model alone.
                const BY_HAND: i64 = 2;
                let sweep = action == "god_sweeps";
                let index = zone(0);
                let seen = self.look();
                if (sweep && index == 0) || seen.timers[index] >= BY_HAND {
                    return false;
                }
                // Refuse only a sweep which would have gone ahead.
                if self.never_sweeps
                    && sweep
                    && ZONES[index] == "stage"
                    && !seen.swept[index]
                    && !self.players.contains(&Some((index, true)))
                {
                    return false;
                }
                let which = number(zone(0));
                self.side.does(if sweep {
                    Step::Sweep(which)
                } else {
                    Step::Reset(which)
                });
            }
            "goes" => self.goes(place(&PLAYERS, &args[0]), zone(1)),
            "loses_the_line" => {
                let who = place(&PLAYERS, &args[0]);
                let connected = self.players[who].as_mut().map(|(_, connected)| connected);
                if !connected.is_some_and(std::mem::take) {
                    return false;
                }
                self.side.does(Step::Idle(who));
            }
            "dies" => {
                let seen = self.look();
                if seen.monsters[zone(0)] == 0 {
                    return false;
                }
                let nth = seen.first_monster[zone(0)];
                self.side.does(Step::Gone(first_room(zone(0)), nth));
            }
            "taken" => {
                if self.look().keys[zone(0)] == 0 {
                    return false;
                }
                self.side.does(Step::Used(first_room(zone(0)), 0));
            }
            _ => panic!("no such step: {action}"),
        }
        true
    }

    fn state(&mut self) -> Value {
        let seen = self.look();
        let set = |is: &dyn Fn(usize) -> bool| -> Vec<&str> {
            (0..ZONES.len())
                .filter(|z| is(*z))
                .map(|z| ZONES[z])
                .collect()
        };
        let map = |of: &dyn Fn(usize) -> i64| -> BTreeMap<&str, i64> {
            (0..ZONES.len()).map(|z| (ZONES[z], of(z))).collect()
        };
        let is_in = PLAYERS.iter().zip(&self.players);
        let is_in: Vec<(&str, &str)> = is_in
            .filter_map(|(who, is)| Some((*who, ZONES[(*is)?.0])))
            .collect();
        let playing = PLAYERS.iter().zip(&self.players);
        let playing: Vec<_> = playing
            .filter(|(_, is)| is.is_some_and(|(_, connected)| connected))
            .map(|(who, _)| *who)
            .collect();
        json!({
            "grows": set(&|z| seen.ages[z] >= 0),
            "age": map(&|z| seen.ages[z].max(0)),
            "swept": set(&|z| seen.swept[z]),
            "timers": map(&|z| seen.timers[z]),
            "is_in": is_in,
            "playing": playing,
            "monsters": map(&|z| seen.monsters[z]),
            "relic": set(&|z| seen.keys[z] > 0),
        })
    }
}

fn main() {
    let mode = std::env::args().nth(1).expect("which zones");
    let mut driver = Driver::new(&mode);
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => driver = Driver::new(&mode),
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let action = action.rsplit("::").next().unwrap();
                if !driver.step(action, request["args"].as_array().unwrap()) {
                    outcome = "refused";
                }
            }
            _ => break,
        }
        let answer = json!({ "outcome": outcome, "state": driver.state() });
        println!("{answer}");
        std::io::stdout().flush().unwrap();
    }
}
