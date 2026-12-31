//! What comes back to a zone, who gets it, and when: the same steps in both servers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use conformance::calendar::EPOCH;
use conformance::drive::Program;
use conformance::spock::{agrees, differs, refuses};
use conformance::waking::Waking;
use conformance::world::Seeded;
use conformance::zones::small::{self, ITEM_KINDS, MONSTER_KINDS, ROOMS, Zone, room};
use conformance::zones::{Game, Mistake, Shape, Step};
use ephyra::Source;
use game::color::colored;
use game::gods::show::show;
use game::random::Random;
use game::world::flags::DoorFlags;
use game::world::live::Place;
use game::world::number::{Direction, RoomNumber, ZoneNumber};
use game::world::template;
use game::world::trust::Trust;

use super::program;
use crate::world::copy_of_shipped;
use crate::{cover, reaches, spock_test};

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

    /// A god reads the same list, with pages and colors off, also while zones sleep.
    #[track_caller]
    fn show(&mut self, trust: i8, what: &str) -> Vec<u8> {
        let cpp = self.cpp.lines(&format!("show {trust} {what}"));
        let rank = Trust::from_number(trust);
        let text = show(&self.rust.world, &self.rust.zones, rank, what.as_bytes());
        let text = match text {
            Ok(text) => colored(&text, false),
            Err(why) => why.as_bytes().to_vec(),
        };
        let same = cpp.len() == 1 && conformance::session::unhex(&cpp[0]) == text;
        assert!(same, "show {what} for trust {trust} after {}", self.last);
        text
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

/// Whoever begins a reset and leaves it halfway has not ended it: with the next timer of any zone
/// comes the rest. No C++ function can stop there, so this is about the Rust server alone.
#[test]
fn nobody_ends_a_reset_halfway() {
    // As small::driven has them. One is swept until somebody comes, and one is always due.
    let [quiet, stage, open, shut] = [1, 2, 3, 4];
    let lib = small::write(&small::driven());
    let new = || {
        let loaded = template::load(&conformance::world::files(&lib));
        Game::new(loaded.unwrap_or_else(|e| panic!("{e}")).definitions, 1)
    };
    let first = |zone| RoomNumber(room(zone, 0).into());
    // Characters and items.
    let there = |game: &Game, zone| {
        let room = game.world.find_room(first(zone)).unwrap();
        let items = game.world.items_in(Place::Room(room)).count();
        (game.world.people(room).count(), items)
    };
    let number = |zone| ZoneNumber(zone as u16);
    let hours = |game: &mut Game| (0..3).for_each(|_| drop(game.does(Step::Hour)));

    let mut game = new();
    game.does(Step::Start);
    hours(&mut game);
    game.does(Step::Gone(first(quiet), 0));
    game.does(Step::Used(first(quiet), 0));
    game.mistake = Mistake::StopsHalfway;
    let (who, god) = (1, false);
    game.does(Step::Reset(number(quiet)));
    game.does(Step::Player {
        who,
        room: first(stage),
        god,
    });
    // Whoever wanted to go to the zone that sleeps is not there.
    assert_eq!((there(&game, quiet), there(&game, stage)), ((0, 0), (0, 0)));
    game.mistake = Mistake::None;
    game.does(Step::Fire(number(open)));
    // The key of the quiet zone comes only once.
    assert_eq!((there(&game, quiet), there(&game, stage)), ((1, 0), (1, 0)));

    let mut game = new();
    game.mistake = Mistake::StopsHalfway;
    game.does(Step::Start);
    assert_eq!(
        [quiet, open, shut].map(|zone| there(&game, zone)),
        [(0, 0); 3]
    );
    game.mistake = Mistake::None;
    hours(&mut game);
    game.does(Step::Fire(number(open)));
    assert_eq!(
        [quiet, open, shut].map(|zone| there(&game, zone)),
        [(1, 1), (2, 1), (1, 1)]
    );
    std::fs::remove_dir_all(lib).unwrap();
}

/// Every command of every shipped zone, with the same random numbers: as the server starts; again,
/// when most is still there; and twice after much of it was taken away and doors were moved.
#[test]
fn every_shipped_zone_is_reset_as_in_the_original() {
    let lib = copy_of_shipped();
    let mut both = Both::new(&lib, 1);
    let mut chance = Seeded::new(2);
    both.does(Step::Start);
    both.look();
    let rooms: Vec<_> = both.rust.world.rooms().map(|(id, _)| id).collect();
    // How many there were, and how many of them were taken away.
    let (mut monsters, mut things, mut doors) = ((0, 0), (0, 0), 0);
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
            monsters.0 += people;
            things.0 += items;
            for nth in (0..people).rev() {
                if chance.number(0, 1) == 0 {
                    monsters.1 += 1;
                    both.does(Step::Gone(number, nth));
                }
            }
            for nth in (0..items).rev() {
                if chance.number(0, 1) == 0 {
                    things.1 += 1;
                    both.does(Step::Used(number, nth));
                }
            }
            for exit in Direction::ALL {
                if exits[exit].is_some() && chance.number(0, 7) == 0 {
                    doors += 1;
                    let flags = DoorFlags(chance.number(0, 7) as _);
                    both.does(Step::Door(number, exit, flags));
                }
            }
        }
        both.look();
    }
    let did = format!("{monsters:?}, {things:?}, {doors}");
    println!("cover: {did}");
    let half = |(all, gone): (usize, usize)| gone * 5 > all * 2 && all > 1000;
    assert!(half(monsters) && half(things) && doors > 5000, "{did}");
    let mut reset_counts: BTreeMap<char, usize> = BTreeMap::new();
    for zone in both.rust.world.zones() {
        for command in &zone.commands {
            *reset_counts
                .entry(command.action.letter() as char)
                .or_default() += 1;
        }
    }
    let observations: Vec<_> = reset_counts
        .into_iter()
        .map(|(letter, count)| {
            let summary = format!(
                "commands={count};monsters={};things={};doors={doors}",
                monsters.0, things.0
            );
            conformance::inventory::behavior::Observation::paired(
                "zone reset",
                letter.to_string(),
                "zones::resets::every_shipped_zone_is_reset_as_in_the_original",
                format!("zone reset {letter}"),
                "zone_reset",
                summary.clone(),
                summary,
            )
        })
        .collect();
    conformance::inventory::behavior::shows_behaviors(
        "zones::resets::every_shipped_zone_is_reset_as_in_the_original",
        &observations,
    );
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();
}

/// Each shipped zone with a reset mode comes when it is old enough, also one that lives for 999
/// hours. One that can be swept starts empty, and stays so for as long as no mortal walks in, however
/// old it could be. It is filled for the first who does, and swept again when all have gone.
#[test]
fn every_shipped_zone_comes_back() {
    /// What became of each zone by itself.
    type Came = Vec<BTreeSet<&'static str>>;

    fn hours(both: &mut Both, hours: i32, rooms: &[RoomNumber], chance: &mut Seeded) -> Came {
        let mut came = vec![BTreeSet::new(); both.zones().len()];
        for hour in 0..hours {
            both.does(Step::Hour);
            if hour % 50 == 0 {
                let room = rooms[chance.number(0, rooms.len() as i32 - 1) as usize];
                let (who, god) = (hour as usize / 50 % 4, false);
                both.does(Step::Player { who, room, god });
            }
            for zone in both.zones() {
                for line in both.does(Step::Fire(zone)) {
                    for what in ["reset", "cleans"] {
                        if line.starts_with(what) {
                            came[usize::from(zone.0)].insert(what);
                        }
                    }
                }
            }
        }
        both.look();
        came
    }

    let lib = copy_of_shipped();
    let mut both = Both::new(&lib, 3);
    let mut chance = Seeded::new(4);
    both.does(Step::Start);
    let zones = both.rust.world.zones().to_vec();
    for what in [
        "",
        "zones",
        "mobiles guard",
        // The name of 8005 starts with a blank line in the file.
        "mobiles haakon",
        "objects key",
        "rooms death",
        "rooms n",
        "rooms",
        "rooms private",
        "rooms +010",
        "m 0X1e",
        "o 12abc",
        "r 0x",
        "o 09",
        "o -1",
        "r 9999",
        "mobiles 9999",
        "objects 9999",
        "objects long sword",
        "on the roOMs 0",
    ] {
        both.show(5, what);
    }
    // Where a player stays: movement has the rooms that carry them on, and their timers.
    let rooms = both.rust.world.rooms().map(|(_, room)| room);
    let rooms = rooms.filter(|room| room.teleport.is_none() && room.river.is_none());
    let rooms = rooms.map(|room| (room.zone, room.number()));
    let can_swap = |zone: ZoneNumber| zones[usize::from(zone.0)].can_swap;
    let (swept, open): (Vec<_>, Vec<_>) = rooms.partition(|&(zone, _)| can_swap(zone));
    let open: Vec<_> = open.into_iter().map(|(_, room)| room).collect();

    // Whole hours, in which all that makes a sound has its turns, too.
    for hour in 0..12 {
        both.does(Step::Time(EPOCH + hour * 75));
        for who in 0..4 {
            let room = open[chance.number(0, open.len() as i32 - 1) as usize];
            let god = who == 0;
            both.does(Step::Player { who, room, god });
        }
        both.does(Step::Idle(chance.number(1, 3) as usize));
        both.does(Step::Beat(300));
    }
    // Nobody walks in: those with a reset mode live for 10 and for 50 hours, and do not come.
    let came = hours(&mut both, 60, &open, &mut chance);
    both.show(5, "zones");
    for zone in both.zones() {
        for what in ["rooms", "mobiles", "objects"] {
            both.show(5, &format!("{what} {}", zone.0));
        }
    }
    let with_mode = |zone: &&template::Zone| zone.can_swap && zone.reset_mode != 0;
    let lives: Vec<_> = zones.iter().filter(with_mode).map(|z| z.lifespan).collect();
    assert_eq!(lives, [10, 50]);
    // The zone of the void, the first, is never swept by a timer.
    let void = both.rust.world.find_room(RoomNumber(0)).unwrap();
    let void = both.rust.world.room(void).unwrap().zone;
    assert_eq!((void, zones[0].reset_mode), (ZoneNumber(0), 0));
    for (zone, came) in zones.iter().zip(&came) {
        assert!(!zone.can_swap || came.is_empty(), "{}: {came:?}", zone.name);
    }
    // A god does not count, and a mortal does. Two more that can be swept have no room.
    let first_rooms: BTreeMap<_, _> = swept.iter().rev().copied().collect();
    let to_visit: Vec<_> = first_rooms.keys().map(|zone| zone.0).collect();
    assert_eq!(to_visit, [0, 6, 90, 149]);
    for (zone, room) in first_rooms {
        for (who, god) in [(0, true), (1, false)] {
            let lines = both.does(Step::Player { who, room, god });
            let reset = format!("reset {} 0", zone.0);
            assert_eq!(lines.contains(&reset), !god, "{room}: {lines:?}");
        }
    }
    let all: Vec<_> = swept.iter().map(|&(_, room)| room).chain(open).collect();
    let came = hours(&mut both, 1010, &all, &mut chance);
    both.show(5, "zones");
    let other: Vec<_> = zones
        .iter()
        .zip(came)
        .filter(|(zone, came)| {
            let all: &[&str] = match (zone.reset_mode, zone.can_swap) {
                (0, _) => &[],
                (_, true) => &["cleans"],
                (_, false) => &["reset"],
            };
            !came.iter().eq(all)
        })
        .map(|(zone, came)| format!("{}: {came:?}", zone.name))
        .collect();
    assert_eq!(other, [""; 0]);

    // Two arrivals ask for just one timer. Stop before it goes off:
    // movement itself is part of the stories of the two whole games.
    for (who, room) in [586, 13648, 586, 13648].into_iter().enumerate() {
        both.does(Step::Player {
            who,
            room: RoomNumber(room),
            god: false,
        });
    }
    let state = both.does(Step::State);
    for ending in [
        "of another part: teleport 586",
        "of another part: river 13648",
    ] {
        assert_eq!(
            state.iter().filter(|line| line.ends_with(ending)).count(),
            1
        );
    }
    conformance::inventory::behavior::shows_behaviors(
        "zones::resets::every_shipped_zone_comes_back",
        &[
            conformance::inventory::behavior::Observation::paired(
                "loop",
                "zones age",
                "zones::resets::every_shipped_zone_comes_back",
                "loop:zone_age",
                "hour_tick",
                "zone_aging_matched",
                "zone_aging_matched",
            ),
            conformance::inventory::behavior::Observation::paired(
                "timer",
                "zone reset",
                "zones::resets::every_shipped_zone_comes_back",
                "timer:zone_reset",
                "zone_timer",
                "zone_reset_matched",
                "zone_reset_matched",
            ),
        ],
    );
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();
}

/// A noise in one room, and somebody of every shape in it and next door, silenced or not, in every
/// position. Two doors lead there, so that whoever hears it there hears it twice.
#[test]
fn whoever_can_hear_a_noise_does() {
    let zone = Zone {
        lifespan: 1,
        mode: 0,
        can_be_swept: false,
        // One that growls, and something that rings.
        commands: vec!["M 0 3 1 0".to_owned(), "O 0 8 1 0".to_owned()],
    };
    let lib = small::write(&[zone]);
    let rooms = lib.join("tinyworld.wld");
    let (west, there) = ("D3\n~\ndoor~\n1 -1 2\n", "D3\n~\ndoor~\n1 -1 1\n");
    let text = std::fs::read_to_string(&rooms).unwrap();
    assert!(text.contains(west));
    std::fs::write(&rooms, text.replacen(west, there, 1)).unwrap();

    let mut both = Both::new(&lib, 1);
    both.does(Step::Start);
    let mut listeners = Vec::new();
    for room in [0, 1] {
        for shape in [Shape::Player, Shape::Monster, Shape::PlayerAsMonster] {
            // A monster can only be as healthy as it is. Nobody plays with 10.
            let positions = if shape == Shape::Player {
                0..=10
            } else {
                4..=6
            };
            for position in positions {
                for silenced in [false, true] {
                    listeners.push((room, shape, silenced, position));
                }
            }
        }
    }
    for (who, &(room, shape, silenced, position)) in listeners.iter().enumerate() {
        let room = RoomNumber(room);
        both.does(Step::Listener {
            who,
            room,
            shape,
            silenced,
            position,
        });
    }
    let said = both.does(Step::Beat(9000));
    // Each timer must fire again and be heard through both doors.
    for sound in ["growls", "rings"] {
        let mut heard = vec![0; listeners.len()];
        for line in said.iter().filter(|line| line.contains(sound)) {
            heard[line.split(' ').nth(1).unwrap().parse::<usize>().unwrap()] += 1;
        }
        let most = *heard.iter().max().unwrap();
        assert!(most > 10, "it {sound} {most} times in the ears of anybody");
        for (heard, &(room, shape, silenced, position)) in heard.iter().zip(&listeners) {
            let near = room == 0;
            let hears = !silenced
                && position > 4
                && match shape {
                    Shape::Player => true,
                    Shape::Monster => false,
                    Shape::PlayerAsMonster => !near,
                };
            let times = if near { most / 2 } else { most };
            let should = if hears { times } else { 0 };
            assert_eq!(
                *heard, should,
                "{sound}, {shape:?} in {room}, {silenced}, {position}"
            );
        }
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
        let somewhere = room(g.int(0..zones as i64) as usize, g.int(0..ROOMS));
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
                    5 | 6 => {
                        let room = if g.int(0..8) == 0 { 99 } else { somewhere };
                        let line = format!("O {depends} {item} {limit} {room}");
                        if g.int(0..3) != 0 {
                            line
                        } else {
                            // What it brought goes again.
                            lines.push(line);
                            format!("X {depends} {item} {room}")
                        }
                    }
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
        lifespan: g.int(-1..2),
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
        let place = RoomNumber(room(zone.0.into(), g.int(0..ROOMS)).into());
        let who = g.int(0..3) as usize;
        match g.int(0..16) {
            0 => Step::Reset(zone),
            2..6 => Step::Beat(*g.pick(&[1, 15, 299, 300, 900, 900])),
            6 => Step::Fire(zone),
            7 => Step::Time(EPOCH + g.int(0..100_000)),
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
    let mut places = small::driven();
    // In the last zone, which is awake from the start. Only the second chance can succeed.
    // Taking the bag from room 40 succeeds twice, even though it has gone the second time.
    places[4].commands.extend(
        [
            "R 0 0",
            "O 1 12 1 41",
            "R 0 100",
            "O 1 7 -1 42",
            "O 0 7 -1 40",
            "X 0 7 40",
            "X 1 7 40",
            "O 1 11 -1 40",
            // The monster already made in room 40 leads the new follower. The newest
            // bag is now the one they carry, then the bag nested inside that one.
            "C 0 4 2 32",
            "E 1 3 -1 16",
            "G 1 7 -1",
            "P 1 7 -1 7",
            "P 1 11 -1 7",
            "D 1 40 1 2",
        ]
        .map(str::to_owned),
    );
    let lib = small::write(&places);
    // Blank rooms, a name beginning with a different number, and one last blank.
    let rooms = lib.join("tinyworld.wld");
    let text = std::fs::read_to_string(&rooms).unwrap();
    let text = text
        .replace("#0\nA room~", "#0\n0~")
        .replace("#1\nA room~", "#1\n1st room~")
        .replace("#2\nA room~", "#2\n26 letters~")
        .replace("#12\nA room~", "#12\n12~");
    std::fs::write(&rooms, text).unwrap();
    // Two entries with the same number, and one with the last name of the index.
    let monsters = lib.join("tinyworld.mob");
    let text = std::fs::read_to_string(&monsters).unwrap();
    let text = text
        .replace("#2\nbeast2~", "#1\nbeast2~")
        .replace("#3\nbeast3~", "#3\nbeast3~ ")
        .replace("#6\nbeast6~", "#99999\nbeast6~");
    std::fs::write(&monsters, text).unwrap();
    {
        let mut both = Both::new(&lib, 1);
        both.does(Step::Start);
        let state = both.does(Step::State);
        let count = |start: &str| state.iter().filter(|line| line.starts_with(start)).count();
        assert_eq!(count("here item 12|"), 0);
        assert_eq!(count("here item 7|"), 1);
        assert_eq!(count("here item 11|"), 1);
        assert_eq!(count("room 40 1:7 3:1"), 1);
        let carries = state.windows(7).any(|lines| {
            let follower = &lines[0];
            follower.starts_with("monster 4|")
                && follower.split('|').nth(5) == Some("1")
                && follower.split('|').nth(6) == Some("5")
                && lines[1].starts_with("16 worn item 3|")
                && lines[2].starts_with("carried item 7|")
                && lines[3].starts_with("in it item 7|")
                && lines[4].starts_with("in it item 11|")
                && lines[5] == "out"
                && lines[6] == "out"
        });
        assert!(carries, "{state:?}");
        let rooms = both.show(5, "rooms 0");
        assert!(String::from_utf8_lossy(&rooms).contains("rooms 0-1 are blank\n\r"));
        let usage = both.show(5, "");
        assert!(String::from_utf8_lossy(&usage).contains("death|nomagic"));
        assert_eq!(
            both.show(5, "objects 9999"),
            b"That is not a valid zone_number\n\r"
        );
        for trust in i8::MIN..=i8::MAX {
            for what in ["z", "r 0", "o 0", "m 0"] {
                both.show(trust, what);
            }
        }
        both.show(5, "rooms 1");
        both.show(5, "mobiles omega");
        // A space behind the terminator is handled differently in the index.
        both.show(5, "mobiles beast3~");
    }
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();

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
    // A god can give a growing zone a second turn. A player delays the old timer even
    // while the new age advances. This is the quiet zone of the model.
    {
        let quiet = ZoneNumber(1);
        let mut both = Both::new(&lib, 1);
        both.does(Step::Start);
        both.does(Step::Player {
            who: 1,
            room: RoomNumber(room(1, 0).into()),
            god: false,
        });
        for (step, age, waiting) in [
            (Step::Hour, 1, 0),
            (Step::Hour, 2, 0),
            (Step::Hour, -1, 1),
            (Step::Reset(quiet), 0, 1),
            (Step::Hour, 1, 1),
            (Step::Fire(quiet), 1, 1),
            (Step::Hour, 2, 1),
            (Step::Hour, -1, 2),
            (Step::Hour, -1, 2),
            (Step::Idle(1), -1, 2),
            (Step::Fire(quiet), 0, 1),
            (Step::Fire(quiet), 0, 0),
        ] {
            both.does(step);
            let zones = both.does(Step::Zones);
            assert!(zones[1].starts_with(&format!("zone 1 {age} 0 ")), "{step}");
            let state = both.does(Step::State);
            let there = state
                .iter()
                .filter(|line| line.starts_with("timer ") && line.ends_with(" zone 1"));
            assert_eq!(there.count(), waiting, "{step}");
        }
    }
    let walks = spock_test("spec/zones_driven.slow")
        .driver("zones-driver", env!("CARGO_BIN_EXE_zones-driver"))
        .env("ZONES", program())
        .env("ZONES_LIB", &lib)
        .gives(&[
            agrees("zones_cpp"),
            agrees("zones_rust"),
            differs(
                "zones_that_look_for_nobody",
                "here::Zones::goes_off",
                &["grows", "monsters", "timers"],
            ),
            agrees("sweep_cpp"),
            agrees("sweep_rust"),
            refuses("sweep_refused", "here::Zones::god_sweeps"),
        ]);
    for args in ["--cpp sweep", "--rust sweep"] {
        walks.assert_often(args, 50, &["god_sweeps"]);
    }
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();
}

/// `spec/waking.spock` picks who comes to a zone that sleeps, and when: also while its reset or its
/// sweep goes on. A mortal gets in when the zone is awake, one reset is enough for all of them, and a
/// god waits for nothing.
#[test]
fn the_rust_server_wakes_a_zone_as_the_model_does() {
    let walks = spock_test("spec/waking.spock")
        .driver("waking-driver", env!("CARGO_BIN_EXE_waking-driver"))
        .gives(&[
            agrees("waking_rust"),
            differs("waking_begins_again", "Zone::goes_on", &["sleeps", "left"]),
            differs("waking_keeps_a_god", "Zone::becomes_mortal", &["gods"]),
        ]);
    walks.assert_often("--rust", 25, &["becomes_mortal"]);
}

/// The first zone ends at 20, the second has no rooms and the third ends at 29.
/// The third must leave room 20 alone. It also leaves a new room 30 beyond
/// the last boundary alone, even though its visitors count towards the third.
fn sweeping_uses_the_zone_of_each_room() {
    let mut places = small::driven();
    places.truncate(3);
    for zone in &mut places {
        zone.commands.clear();
    }
    let lib = small::write(&places);
    let path = lib.join("tinyworld.zon");
    let zones = std::fs::read_to_string(&path).unwrap();
    let changed = zones.replacen("Zone 0~\n9 ", "Zone 0~\n20 ", 1);
    assert_ne!(changed, zones);
    std::fs::write(path, changed).unwrap();
    let stage = ZoneNumber(2);
    let neighbour = RoomNumber(20);
    let extra = RoomNumber(30);
    for sweep in [Step::Sweep(stage), Step::Fire(stage)] {
        let mut both = Both::new(&lib, 1);
        both.does(Step::Start);
        both.does(Step::Create(extra));
        both.does(Step::Reset(stage));
        for (who, room) in [neighbour, extra].into_iter().enumerate() {
            both.does(Step::Player {
                who,
                room,
                god: false,
            });
        }
        let world = &both.rust.world;
        let stays = world.players_in(ZoneNumber(0)).next().unwrap();
        let outside = world.players_in(stage).next().unwrap();
        assert_eq!(world.room_of(stays), world.find_room(neighbour));
        assert_eq!(world.room_of(outside), world.find_room(extra));
        assert!(both.does(Step::Sweep(stage)).is_empty());
        both.does(Step::Idle(1));
        if matches!(sweep, Step::Fire(_)) {
            for _ in 0..3 {
                both.does(Step::Hour);
            }
        }
        let swept = both.does(sweep);
        // The exact comparison above includes the random draw count after each action.
        let actions = swept
            .iter()
            .filter_map(|line| line.split_once(" @").map(|(what, _)| what));
        let rooms = actions
            .clone()
            .filter_map(|line| line.strip_prefix("cleans "));
        assert_eq!(rooms.collect::<Vec<_>>(), ["21", "22"]);
        assert_eq!(actions.filter(|&what| what == "banishes").count(), 0);
        let world = &both.rust.world;
        assert!(world.is_asleep(stage));
        assert_eq!(world.room_of(stays), world.find_room(neighbour));
        assert_eq!(world.room_of(outside), world.find_room(extra));
        both.look();
    }
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();
}

/// A zone can sleep while the linkless wait in the Void or beyond its boundary.
/// A mortal left in any room the sweep clears still needs the immediate reset.
#[test]
fn no_zone_falls_asleep_around_a_player() {
    sweeping_uses_the_zone_of_each_room();
    let mut zones = small::driven();
    // Nothing waits in room 0 except whoever came. A sweep does not touch that room.
    zones[0].commands.clear();
    let lib = small::write(&zones);
    for where_from in [0, 1] {
        let mut both = Both::new(&lib, 1);
        both.does(Step::Start);
        let void = ZoneNumber(0);
        let room = RoomNumber(where_from);
        for who in 0..2 {
            both.does(Step::Player {
                who,
                room,
                god: false,
            });
            assert!(both.does(Step::Sweep(void)).is_empty());
            both.does(Step::Idle(who));
        }
        let swept = both.does(Step::Sweep(void));
        assert_eq!(swept.iter().filter(|s| s.starts_with("cleans ")).count(), 2);
        assert!(!swept.iter().any(|s| s.starts_with("reset ")), "{swept:?}");
        assert!(both.rust.world.is_asleep(void));
        // Those already in room 0 keep their order. Those in room 1 arrive
        // there one after another, the last to leave at the front.
        let order: Vec<_> = both
            .does(Step::State)
            .into_iter()
            .filter(|s| s.starts_with("player "))
            .collect();
        let wanted = match where_from {
            0 => ["player 1", "player 0"],
            _ => ["player 0", "player 1"],
        };
        assert_eq!(order, wanted);
        both.look();

        // A god can still visit. The first mortal after the sweep wakes
        // the zone once, whether they enter room zero or its neighbour.
        for (who, god, resets) in [(2, true, 0), (3, false, 1), (4, false, 0)] {
            let arrival = both.does(Step::Player { who, room, god });
            let came_back = arrival.iter().filter(|line| *line == "reset 0 0").count();
            assert_eq!(came_back, resets, "{arrival:?}");
            assert_eq!(both.rust.world.is_asleep(void), god);
            both.look();
        }
    }
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();

    for reenters in [false, true] {
        let result = Waking::sweeps_around_somebody(reenters);
        assert_eq!(result, (1, false), "{reenters}");
    }

    // In a partial world there is no room to send somebody to. Even with
    // nobody in the zone its timer must choose a reset instead of a sweep.
    let mut places = small::driven();
    places[0].commands.clear();
    let lib = small::write(&places);
    let path = lib.join("tinyworld.wld");
    let rooms = std::fs::read_to_string(&path).unwrap();
    let (_, after) = rooms.split_once("\n#1\n").unwrap();
    let rest = after.replace("1 -1 0\n", "1 -1 1\n");
    std::fs::write(path, format!("#1\n{rest}")).unwrap();
    let mut both = Both::new(&lib, 1);
    let zone = ZoneNumber(2);
    assert!(both.rust.world.find_room(RoomNumber::VOID).is_none());
    both.does(Step::Start);
    both.does(Step::Reset(zone));
    let due = |both: &mut Both| {
        for _ in 0..3 {
            both.does(Step::Hour);
        }
        let changes = both.does(Step::Fire(zone));
        assert!(
            changes.iter().any(|line| line == "reset 2 0"),
            "{changes:?}"
        );
        assert!(!both.rust.world.is_asleep(zone));
        both.look();
    };
    due(&mut both);
    let room = RoomNumber(room(2, 0).into());
    both.does(Step::Player {
        who: 1,
        room,
        god: false,
    });
    let visitor = both.rust.world.players_in(zone).next().unwrap();
    both.does(Step::Idle(1));
    due(&mut both);
    let world = &both.rust.world;
    assert_eq!(world.room_of(visitor), world.find_room(room));
    drop(both);
    std::fs::remove_dir_all(lib.parent().unwrap()).unwrap();
}
