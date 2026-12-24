//! What comes back to a zone, who gets it, and when: the same steps in both servers.

use std::path::Path;
use std::process::Command;

use conformance::drive::Program;
use conformance::zones::small::{self, ITEM_KINDS, MONSTER_KINDS, ROOMS, Zone, room};
use conformance::zones::{Game, Step};
use ephyra::{Source, cover};
use game::random::Random;
use game::world::flags::DoorFlags;
use game::world::live::Place;
use game::world::number::{Direction, RoomNumber, ZoneNumber};
use game::world::template;

use super::program;
use crate::world::copy_of_shipped;
use crate::{reaches, spock_test};

/// The C++ server and the one in Rust, in the same world.
struct Both {
    cpp: Program,
    rust: Game,
    /// The last thing that happened in them, for whoever reads how they differ.
    last: String,
}

impl Both {
    fn new(lib: &Path, seed: u64) -> Both {
        let mut cpp = Program::start(Command::new(program()).current_dir(lib));
        cpp.lines(&format!("seed {seed}"));
        cpp.lines("load");
        let loaded = template::load(&conformance::world::files(lib));
        let loaded = loaded.unwrap_or_else(|e| panic!("{e}"));
        let rust = Game::new(loaded.definitions, seed);
        let last = "load".to_owned();
        Both { cpp, rust, last }
    }

    /// Both do it, and say the same. That is what they say.
    #[track_caller]
    fn does(&mut self, step: Step) -> Vec<String> {
        let cpp = self.cpp.lines(&step.to_string());
        let rust = self.rust.does(step);
        if !matches!(step, Step::Zones | Step::State) {
            self.last = step.to_string();
        }
        let differs = cpp.iter().zip(&rust).position(|(one, other)| one != other);
        if let Some(line) = differs {
            let before = &cpp[line.saturating_sub(5)..line];
            let (cpp, rust) = (&cpp[line], &rust[line]);
            let last = &self.last;
            panic!(
                "{step} after {last}, line {line}:\n C++  {cpp}\n Rust {rust}\nafter {before:#?}"
            );
        }
        assert_eq!(cpp.len(), rust.len(), "{step}: {:#?}", cpp.last());
        cpp
    }

    /// All that there is.
    #[track_caller]
    fn look(&mut self) {
        self.does(Step::Zones);
        self.does(Step::State);
        assert_eq!(self.rust.world.check(), Vec::<String>::new());
    }

    fn zones(&self) -> Vec<ZoneNumber> {
        let all = 0..self.rust.world.zones().len();
        all.map(|zone| ZoneNumber(zone as u16)).collect()
    }
}

/// Every command of every shipped zone, with the same random numbers: as the server starts; again,
/// when most is still there; and twice after much of it was taken away and doors were moved.
#[test]
fn every_shipped_zone_is_reset_as_in_the_original() {
    let lib = copy_of_shipped();
    let mut both = Both::new(&lib, 1);
    let mut chance = conformance::world::Seeded::new(2);
    both.does(Step::Start);
    both.look();
    let rooms: Vec<_> = both.rust.world.rooms().map(|(id, _)| id).collect();
    let mut did = [0; 3];
    for round in 0..3 {
        for zone in both.zones() {
            both.does(Step::Reset(zone));
        }
        both.look();
        if round == 2 {
            break;
        }
        for &id in &rooms {
            let room = both.rust.world.room(id).unwrap();
            let (number, exits) = (room.number(), room.exits.clone());
            let people = both.rust.world.people(id).count();
            let items = both.rust.world.items_in(Place::Room(id)).count();
            // The later ones first, as those behind them move up.
            for nth in (0..people).rev() {
                if chance.number(0, 1) == 0 {
                    did[0] += 1;
                    both.does(Step::Gone(number, nth));
                }
            }
            for nth in (0..items).rev() {
                if chance.number(0, 1) == 0 {
                    did[1] += 1;
                    both.does(Step::Used(number, nth));
                }
            }
            for exit in Direction::ALL {
                if exits[exit].is_some() && chance.number(0, 7) == 0 {
                    did[2] += 1;
                    let flags = DoorFlags(chance.number(0, 7) as _);
                    both.does(Step::Door(number, exit, flags));
                }
            }
        }
        both.look();
    }
    assert!(did.iter().all(|&times| times > 1000), "{did:?}");
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();
}

/// Each shipped zone that is ever reset by itself comes when it is old enough, also one that lives for
/// 999 hours. Players walk around meanwhile, and some lose the connection.
#[test]
fn every_shipped_zone_comes_back() {
    let lib = copy_of_shipped();
    let mut both = Both::new(&lib, 3);
    let mut chance = conformance::world::Seeded::new(4);
    both.does(Step::Start);
    let rooms: Vec<_> = both.rust.world.rooms().map(|(_, r)| r.number()).collect();
    let mut came = vec![false; both.zones().len()];
    // Whole hours, in which all that makes a sound has its turns, too.
    for hour in 0..12 {
        both.does(Step::Time(1 + hour * 75));
        for who in 0..4 {
            let room = rooms[chance.number(0, rooms.len() as i32 - 1) as usize];
            let god = who == 0;
            both.does(Step::Player { who, room, god });
        }
        both.does(Step::Idle(chance.number(1, 3) as usize));
        both.does(Step::Beat(300));
    }
    both.look();
    for hour in 0..1010 {
        both.does(Step::Hour);
        if hour % 50 == 0 {
            let room = rooms[chance.number(0, rooms.len() as i32 - 1) as usize];
            let (who, god) = (hour / 50 % 4, false);
            both.does(Step::Player { who, room, god });
        }
        for zone in both.zones() {
            for line in both.does(Step::Fire(zone)) {
                if line.starts_with("reset") || line.starts_with("cleans") {
                    came[usize::from(zone.0)] = true;
                }
            }
        }
    }
    both.look();
    for (zone, came) in both.rust.world.zones().iter().zip(came) {
        assert_eq!(came, zone.reset_mode != 0, "{} did not come", zone.name);
    }
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();
}

// ---- Zones that Ephyra makes up -----------------------------------------------------------------

/// The commands for one zone.
fn commands(g: &mut Source, zones: usize) -> Vec<String> {
    let mut lines = Vec::new();
    // One in sixteen is of nothing.
    let odd = |g: &mut Source, usual: i64| if g.int(0..16) == 0 { 99 } else { usual };
    for _ in 0..g.int(0..8) {
        let depends = g.pick(&[0, 0, 0, 1, 2]).to_owned();
        let somewhere = room(
            g.int(0..zones as i64) as usize,
            g.int(0..ROOMS.into()) as i32,
        );
        let somewhere = odd(g, somewhere.into());
        let monster = g.int(1..i64::from(MONSTER_KINDS) + 1);
        let monster = odd(g, monster);
        let limit = g.int(-2..5);
        let line = match g.int(0..12) {
            0..5 => {
                // Somebody, with all that they get.
                lines.push(format!(
                    "M {depends} {monster} {} {somewhere}",
                    limit.max(1)
                ));
                for which in 1..=g.int(0..5) {
                    let after = g.pick(&[0, 1, which]).to_owned();
                    let item = g.int(1..i64::from(ITEM_KINDS) + 1);
                    let item = odd(g, item);
                    let limit = *g.pick(&[-1, 0, 1, 2, 3, 30, 30]);
                    lines.push(match g.int(0..10) {
                        0..5 => {
                            // Every place, and one on each side. Often one that is taken.
                            let at = if g.bool() { 16 } else { g.int(-1..20) };
                            format!("E {after} {item} {limit} {at}")
                        }
                        5..7 => format!("G {after} {item} {limit}"),
                        7 => {
                            let flags = g.pick(&[0, 1 << 5, 1 << 20]);
                            format!("C {after} {monster} {limit} {flags}")
                        }
                        8 => format!("H {after} {} {}", g.int(0..9), g.int(-400..400)),
                        _ => format!("F {after} {} {}", g.int(0..9), g.int(-400..400)),
                    });
                }
                continue;
            }
            which => {
                let item = g.int(1..i64::from(ITEM_KINDS) + 1);
                let item = odd(g, item);
                match which {
                    5 | 6 => format!("O {depends} {item} {limit} {somewhere}"),
                    7 => {
                        let into = g.pick(&[7, 7, 7, 1, 99]);
                        let item = if g.bool() { item } else { 7 };
                        format!("P {depends} {item} {limit} {into}")
                    }
                    8 => {
                        let (exit, state) = (g.int(-1..8), g.int(-1..9));
                        let room = if g.int(0..4) == 0 { 99 } else { somewhere };
                        format!("D {depends} {room} {exit} {state}")
                    }
                    9 => format!("X {depends} {item} {somewhere}"),
                    10 => format!("R {depends} {}", g.pick(&[0, 1, 50, 99, 100])),
                    _ => format!("{} {depends} {item} {limit}", g.pick(&["L", "G", "Q"])),
                }
            }
        };
        lines.push(line);
    }
    lines
}

fn zones(g: &mut Source) -> Vec<Zone> {
    let all = g.int(2..5) as usize;
    let zone = |which| Zone {
        lifespan: g.int(-1..2) as i32,
        // The zone of the void is not swept while the game runs, as in the shipped world.
        mode: if which == 0 {
            0
        } else {
            *g.pick(&[0, 1, 1, 2, 3])
        },
        // One that is has to be entered first, and left.
        can_be_swept: g.int(0..3) != 0,
        commands: commands(g, all),
    };
    (0..all).map(zone).collect()
}

fn steps(g: &mut Source, zones: usize) -> Vec<Step> {
    let one = |g: &mut Source| {
        let zone = ZoneNumber(g.int(0..zones as i64) as u16);
        let place = RoomNumber(room(zone.0.into(), g.int(0..ROOMS.into()) as i32).into());
        let who = g.int(0..3) as usize;
        match g.int(0..16) {
            0 => Step::Reset(zone),
            2..6 => Step::Beat(*g.pick(&[1, 15, 299, 300, 900, 900])),
            6 => Step::Fire(zone),
            7 => Step::Time(g.int(0..100_000)),
            8..11 => Step::Player {
                who,
                room: place,
                god: g.int(0..4) == 0,
            },
            1 | 11 => Step::Idle(who),
            12 | 13 => Step::Gone(place, g.int(0..4) as usize),
            14 => Step::Used(place, g.int(0..4) as usize),
            _ => {
                let exit = *g.pick(&[Direction::East, Direction::West]);
                Step::Door(place, exit, DoorFlags(g.int(0..8) as _))
            }
        }
    };
    (0..g.int(10..40)).map(|_| one(g)).collect()
}

/// What some of the cases have to come to.
const SEEN: [&str; 24] = [
    "made",
    "arrived",
    "follows",
    "worn",
    "zapped",
    "hears",
    "cleans",
    "ends",
    "removes",
    "banishes",
    "log Loading mob in non-existent room",
    "log Loading object in nonexistent room",
    "log Setting door in non-existent room",
    "log Setting non existent door",
    "log Loading charmed with no master",
    "log No object #",
    "log No mob to give",
    "log Nobody equipped",
    "log Nobody gets a hatred",
    "log Nobody gets a fear",
    "log Cannot equip object",
    "log Error in zone file: mob",
    "log Undefd cmd",
    "timer",
];

#[test]
fn zones_that_are_made_up_are_reset_as_in_the_original() {
    let inputs = |g: &mut Source| {
        let zones = zones(g);
        let steps = steps(g, zones.len());
        (zones, steps, g.int(0..1_i64 << 40) as u64)
    };
    reaches(&SEEN, 300, inputs, |(zones, steps, seed)| {
        let lib = small::write(&zones);
        let mut both = Both::new(&lib, seed);
        let mut said = both.does(Step::Start);
        let mut here = [false; 3];
        for step in steps {
            // Nobody loses a connection that they do not have.
            match step {
                Step::Player { who, .. } => here[who] = true,
                Step::Idle(who) if !std::mem::take(&mut here[who]) => continue,
                _ => {}
            }
            said.extend(both.does(step));
            both.does(Step::Zones);
            said.extend(both.does(Step::State));
        }
        assert_eq!(both.rust.world.check(), Vec::<String>::new());
        for seen in SEEN {
            cover(said.iter().any(|line| line.starts_with(seen)), seen);
        }
        std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();
    });
}

// ---- The model ----------------------------------------------------------------------------------

/// spec/zones_driven.slow picks who goes where, who dies, when an hour begins and which zone is due,
/// and each server must be where the model is after every step. A mistake is noticed.
#[test]
fn both_servers_follow_the_model_of_zones() {
    let lib = small::write(&small::driven());
    let results = spock_test("spec/zones_driven.slow", |spock| {
        let driver = env!("CARGO_BIN_EXE_zones-driver");
        spock.args(["--entry-bin", &format!("zones-driver={driver}")]);
        spock.env("ZONES", program()).env("ZONES_LIB", &lib);
    });
    let results: Vec<_> = results
        .iter()
        .map(|(name, outcome)| (name.as_str(), outcome.as_str()))
        .collect();
    assert_eq!(
        results,
        [
            ("zones_cpp", "ok"),
            ("zones_rust", "ok"),
            ("zones_that_look_for_nobody", "diverges"),
            ("zones_that_open_nothing", "diverges"),
        ]
    );
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();
}
