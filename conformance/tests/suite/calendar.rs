//! The game's date. While the server runs, each hour must be the one that a server starting
//! at that time works out, so that a restart does not move the date.
//!
//! `drive/calendar.c` lets the hours of the real server pass without the rest of the game.
//! What a date should be is worked out here, from the time alone.
//!
//! The second half compares `game::calendar` with that program, call by call: every random number
//! with its bounds, every text, every program of a monster with the hour that it is given, and
//! what the game's clock shows at that moment.
//!
//! The last part holds both against the models: `spec/calendar.spock` for the date after any
//! hours and restarts, and `spec/midnight/` for the order of things within an hour.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use ephyra::gens;
use serde_json::{Value, json};

use crate::game::{GOD, enter, god, shown};
use crate::sweep::quiet_world;
use crate::{cover, not_in_the_model, reaches, spock_test};
use conformance::calendar::rust::{Mistake, Rust};
use conformance::calendar::{Answer, Clock, Cpp, EPOCH, HOUR, Note, State, at_hour};
use conformance::compile::{Build, driver};
use conformance::server::{Client, Server, World};
use conformance::spock::{agrees, differs};
use game::calendar::hour::Disaster;
use game::calendar::{Date as RustDate, Played, Span, UnixTime};
use game::random::Random;

/// In game hours.
const DAY: i64 = 24;
const MONTH: i64 = 30 * DAY;
const YEAR: i64 = 12 * MONTH;
/// The hour in which the year 1770 begins, in December 2026.
const YEAR_1770: i64 = 1770 * YEAR;

/// Each month, and what a player outdoors is told as it begins.
const MONTHS: [(&str, &str); 12] = [
    ("Breen", " A biting wind blows"),
    ("Andaria", " A biting wind blows"),
    ("Moruthus", " It is very cold "),
    ("Drellan", " It is chilly outside "),
    ("Eseris", " It starts to get a little windy "),
    ("Sperraz", " The flowers start to bloom "),
    ("Hespar", " It is warm and humid. "),
    ("Languel", " The air is getting chilly "),
    ("Produr", " The air is getting chilly "),
    ("Gethur", " The air is getting chilly "),
    ("Escharia", " The leaves start to change colors. "),
    ("Volanr", " It starts to get cold "),
];
const WEEKDAYS: [&str; 7] = [
    "Ilsday",
    "Orulsday",
    "Thurfirday",
    "Eshisday",
    "Falanday",
    "Anensday",
    "Shiprisday",
];

/// Counted from 0, except for the names in [`Date::shown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Date {
    hour: i64,
    day: i64,
    month: i64,
    year: i64,
}

impl Date {
    /// `hours` after the epoch.
    fn after(hours: i64) -> Date {
        Date {
            hour: hours % DAY,
            day: hours % MONTH / DAY,
            month: hours % YEAR / MONTH,
            year: hours / YEAR,
        }
    }

    fn of([hour, day, month, year]: [i64; 4]) -> Date {
        Date {
            hour,
            day,
            month,
            year,
        }
    }

    /// What `time` answers, with its ends of lines as the driver writes them.
    fn shown(self) -> String {
        let hour = match self.hour % 12 {
            0 => 12,
            hour => hour,
        };
        let half = if self.hour < 12 { "am" } else { "pm" };
        let weekday = WEEKDAYS[((self.month * 30 + self.day + 1) % 7) as usize];
        let day = self.day + 1;
        let suffix = match day {
            1 | 21 => "st",
            2 | 22 => "nd",
            3 | 23 => "rd",
            _ => "th",
        };
        let month = MONTHS[self.month as usize].0;
        format!(
            r"It is {hour} o'clock {half}, on {weekday}\n\rThe {day}{suffix} day of the month of {month}.\n\r"
        )
    }
}

/// What `drive/calendar.c` says of an hour.
struct Hour {
    /// Game hours since the epoch.
    at: i64,
    running: Date,
    started: Date,
    /// The moon and the sunlight: where the server ran until now, and where one starts now.
    sky: ([i64; 2], [i64; 2]),
    told: String,
    time: String,
}

impl Hour {
    fn new(state: State, told: &str) -> Hour {
        Hour {
            at: (state.unix - EPOCH) / HOUR,
            running: Date::of(state.date),
            started: Date::of(state.at_a_start.0),
            sky: (state.sky, state.at_a_start.1),
            told: told.into(),
            time: state.time,
        }
    }
}

/// `drive/calendar.c`, with the objects of the real server.
fn program() -> &'static Path {
    static DRIVER: OnceLock<PathBuf> = OnceLock::new();
    DRIVER.get_or_init(|| driver("calendar", Build::Normal))
}

/// The clock of the real server.
fn cpp() -> Cpp {
    Cpp::new(program())
}

/// Let `hours` pass in a server that started `start` hours after the epoch, for each start.
/// Each of these runs begins with the hour of its start, so it is one longer than `hours`.
fn run(hours: i64, starts: &[i64]) -> Vec<Vec<Hour>> {
    let mut clock = cpp();
    let mut run = |start: i64| {
        let state = clock.start(at_hour(start), 1);
        let mut run = vec![Hour::new(state, "")];
        for _ in 0..hours {
            let Answer { state, .. } = clock.hour(&[]);
            run.push(Hour::new(state, &clock.told));
        }
        let at: Vec<i64> = run.iter().map(|hour| hour.at).collect();
        assert_eq!(at, (start..=start + hours).collect::<Vec<_>>());
        run
    };
    starts.iter().map(|&start| run(start)).collect()
}

/// The stage of the moon, which has 28 of them and nothing to do with the months, and the
/// sunlight: 0 in the dark, 1 while the sun rises, 2 by day and 3 while it sets.
fn sky(hours: i64) -> [i64; 2] {
    let sunlight = match hours % DAY {
        5 | 6 => 1,
        7..=17 => 2,
        18 | 19 => 3,
        _ => 0,
    };
    [hours / DAY % 28 + 1, sunlight]
}

/// What is wrong with an hour that passed.
fn problems(hour: &Hour) -> Vec<String> {
    let mut problems = Vec::new();
    let mut check = |what: &str, is: String, should: String| {
        if is != should {
            problems.push(format!("hour {}: {what} {is}, not {should}", hour.at));
        }
    };
    let date = Date::after(hour.at);
    let of = |date: Date| format!("{date:?}");
    check("the server that runs has", of(hour.running), of(date));
    check("a server that starts has", of(hour.started), of(date));
    check(
        "time says",
        format!("{:?}", hour.time),
        format!("{:?}", date.shown()),
    );
    let told: Vec<&str> = hour
        .told
        .split(r"\n\r")
        .filter(|line| MONTHS.iter().any(|(_, says)| says == line))
        .collect();
    let begins = date.hour == 0 && date.day == 0;
    let should: &[&str] = if begins {
        &[MONTHS[date.month as usize].1]
    } else {
        &[]
    };
    check(
        "of the month it says",
        format!("{told:?}"),
        format!("{should:?}"),
    );
    let (running, started) = hour.sky;
    let of = |sky: [i64; 2]| format!("{sky:?}");
    check("moon and sun are at", of(running), of(sky(hour.at)));
    check(
        "after a start moon and sun are at",
        of(started),
        of(sky(hour.at)),
    );
    problems
}

/// Let `hours` pass after each start, and check every one.
fn check(hours: i64, starts: &[i64]) {
    let problems: Vec<String> = run(hours, starts)
        .iter()
        .flat_map(|run| &run[1..])
        .flat_map(problems)
        .collect();
    let first = &problems[..problems.len().min(10)];
    assert!(
        problems.is_empty(),
        "{} problems: {first:#?}",
        problems.len()
    );
}

/// The last hours of the days of the year 0 that are `wanted`, counted from 1.
fn last_hours(wanted: impl Fn(i64) -> bool) -> Vec<i64> {
    let days = (1..=YEAR / DAY).filter(|&day| wanted(day));
    days.map(|day| day * DAY - 1).collect()
}

#[test]
fn a_midnight_inside_a_month_begins_a_day() {
    let hours = last_hours(|day| day % 30 != 0);
    assert_eq!(hours.len(), 348);
    check(1, &hours);
}

#[test]
fn the_midnight_after_30_days_begins_a_month() {
    let hours = last_hours(|day| day % 30 == 0 && day != 360);
    assert_eq!(hours.len(), 11);
    check(1, &hours);
}

#[test]
fn the_midnight_after_12_months_begins_a_year() {
    check(1, &[YEAR - 1, YEAR_1770 - 1]);
}

/// A server that starts in the first hour of the calendar, and one that starts in the middle
/// of a month of 2026. Each runs for more than a year.
#[test]
fn every_hour_of_a_year_is_the_one_that_a_start_would_give() {
    let hours = YEAR + MONTH + DAY;
    check(hours, &[0, YEAR_1770 - 5 * MONTH + 100]);
}

/// Start a server at an hour of the game. Its hours last at least three seconds.
fn start_at(world: &World, hour: i64) -> Server<'_> {
    let mut server = world.launch(Build::Normal, |command| {
        World::hurry(command, 10_000);
        world.watch(command, Build::Normal);
        command.env("PACE_TIME", (EPOCH + hour * HOUR).to_string());
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    server
}

/// The second line that `time` answers.
fn day(player: &mut Client) -> String {
    let said = shown(player, "time");
    let line = said
        .lines()
        .find(|line| line.contains(" day of the month of "));
    line.unwrap_or_else(|| panic!("no day in {said:?}"))
        .trim()
        .into()
}

/// The turn of a year as a player outdoors sees it, and then a restart. A monster's programs
/// for midnight run before the date changes, and the hour that they are given is 24: one that
/// waits for hour 0 is never called.
#[test]
fn a_player_sees_the_new_year_and_a_restart_keeps_it() {
    const VAMPIRE: i32 = 5408; // Ischade, whose own program for midnight brings a fighter
    const MIDNIGHT: &str = "It is midnight.";
    const TWENTY_FOUR: &str = "It is twenty-four.";
    const ONE: &str = "It is one.";
    let programs = [
        ("midnight", MIDNIGHT),
        ("24", TWENTY_FOUR),
        ("0", "It is zero."),
        ("1", ONE),
    ];
    let programs =
        programs.map(|(hour, words)| format!(">weather_prog {hour}\n  say {words}\n~\n"));
    let world = quiet_world("newyear");
    // update_time is called at one but leaves the earlier file alone.
    let calendar = world.lib().join("time");
    fs::write(&calendar, b"earlier\n").unwrap();
    fs::write(
        world.lib().join("mobprogs/prophecy/ischade.prg"),
        programs.concat() + "@\n",
    )
    .unwrap();
    god(&world);
    let server = start_at(&world, YEAR_1770 - 1);
    let mut player = enter(&server, GOD);
    shown(&mut player, &format!("load mob {VAMPIRE}"));
    assert_eq!(day(&mut player), "The 30th day of the month of Volanr.");
    let midnight = player.wait_for(&[MIDNIGHT], Duration::from_secs(120));
    let mut heard = midnight.expect("no midnight").1;
    heard += &shown(&mut player, "time"); // with all that came since those words
    let one = player.wait_for(&[ONE], Duration::from_secs(120));
    heard += &one.expect("no one o'clock").1;
    let at = |text: &str| {
        let place = heard.find(text);
        place.unwrap_or_else(|| panic!("no {text:?}: {heard}"))
    };
    // A monster's programs run from the last to the first.
    let new_year = "The 1st day of the month of Breen.";
    let order = [TWENTY_FOUR, MIDNIGHT, MONTHS[0].1, new_year, ONE].map(at);
    assert!(order.is_sorted(), "{order:?}: {heard}");
    assert!(!heard.contains("It is zero."), "{heard}");
    player.leave();
    server.stop();

    assert_eq!(fs::read(&calendar).unwrap(), b"earlier\n");
    let server = start_at(&world, YEAR_1770);
    let mut player = enter(&server, GOD);
    assert_eq!(day(&mut player), "The 1st day of the month of Breen.");
    player.leave();
    server.stop();
    world.shows_commands("calendar::a_player_sees_the_new_year_and_a_restart_keeps_it");
    world.delete();
}

/// A server that starts a second before midnight, and the next one a minute later: both show the day that
/// has begun meanwhile, and the hour ends when it would have ended without the restart.
#[test]
#[cfg(target_os = "linux")]
fn an_hour_ends_when_the_clock_says_so_whenever_a_server_starts() {
    use crate::compare::someone;
    use crate::sweep::QUIET_ROOM;
    use conformance::compare::{History, START, Side, record};
    use conformance::world::Seeded;
    use game::calendar::hour::Calendar;

    const ANN: &str = "propann";
    let after = (START as i64 - EPOCH) / HOUR;
    let midnight = at_hour((after / DAY + 1) * DAY);
    let time = |unix| {
        let (unix, random) = (UnixTime(unix), &mut Seeded::new(0));
        let calendar = Calendar::start(unix, random).unwrap();
        calendar.shows().to_string()
    };
    let ask = [(ANN, "time")];
    let seed = (midnight - 1) as u64 - START;
    let history = History::new("midnight", seed, quiet_world)
        .player(ANN, someone(1, QUIET_ROOM, 20, 20), false)
        .log_in(ANN)
        .step("the first server", &ask, 4)
        .restart()
        .log_in(ANN)
        .step("the second server", &ask, 4)
        .step("the hour ends", &[], 48)
        .step("one o'clock", &ask, 4)
        .stop();
    let record = record(&history, &Side::of(Build::Normal));
    let reads = |name: &str| {
        let step = history.steps.iter().position(|step| step.name == name);
        record.text_of(ANN, step.expect("a step of this name"))
    };
    for (step, unix) in [
        ("the first server", midnight),
        ("the second server", midnight),
        ("one o'clock", midnight + HOUR),
    ] {
        let (is, should) = (reads(step), time(unix));
        assert!(is.contains(&should), "{step}: {is:?}, not {should:?}");
    }
    record.world.delete();
}

// ---- What patches 0081 to 0083, and 0090, mended ------------------------------------------------

/// A line of the weather that speaks of rain, or of snow.
fn falls(line: &str) -> Option<&'static str> {
    let of = |words: &[&str]| words.iter().any(|word| line.contains(word));
    match (of(&["rain", "lightning"]), of(&["snow", "blizzard"])) {
        (true, false) => Some("rain"),
        (false, true) => Some("snow"),
        (false, false) => None,
        (true, true) => panic!("both: {line}"),
    }
}

/// What falls from the clouds depends on the month, and every line says the same of it: as it
/// begins, as it turns into a storm, as that ends, and as it stops, by itself or by a spell.
#[test]
fn what_begins_as_snow_ends_as_snow() {
    let mut clock = cpp();
    let mut wrong = BTreeSet::new();
    let mut lines = BTreeSet::new();
    for month in 0..12 {
        let should = if (4..=10).contains(&month) {
            "rain"
        } else {
            "snow"
        };
        let mut check = |line: &str| {
            if let Some(falls) = falls(line) {
                lines.insert(line.to_owned());
                if falls != should {
                    wrong.insert(format!("{}: {line}", MONTHS[month as usize].0));
                }
            }
        };
        for seed in 0..4 {
            clock.start(at_hour(month * MONTH), seed);
            for _ in 0..MONTH - 1 {
                let answer = clock.hour(&[]);
                let weather = |note: &&Note| note.what == "send_to_outdoor";
                let told = answer.notes.iter().filter(weather);
                told.for_each(|note| check(note.with.trim_end_matches(r"\n\r")));
            }
        }
        for (how, skies) in [("better", [2, 3]), ("worse", [1, 2])] {
            for sky in skies {
                clock.set_sky(sky);
                let told = clock.control_weather(how);
                told.split(r"\n\r").for_each(&mut check);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Eight that the weather has by itself, and eight of the spell, of which three are the same.
    assert_eq!(lines.len(), 13, "{lines:#?}");
}

/// The crew comes before the crier calls. Compare both clocks, also laying out each turn of
/// the ship and the crew in the rooms of the game. A god can change the order or purge the pier.
#[test]
fn pirates_leave_a_pier_that_is_gone() {
    use conformance::telling::{Ours, Scene};
    use conformance::world::{shipped, shipped_items};
    use game::calendar::hour::Pirates;
    use game::pirates;
    use game::world::live::{Kind, World};
    use game::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber};

    let mut both = Both::new();
    let scene = Scene::default();
    let mut definitions = shipped_items(&[RoomNumber::VOID, RoomNumber(3144), RoomNumber(525)]);
    definitions.monsters = shipped().monsters.clone();
    // A missing pier, one rebuilt in time for the next boat, and one that stays.
    for (gone, rebuilt) in [(true, false), (true, true), (false, false)] {
        let mut game = Ours::new(&scene);
        game.land.world = World::new(definitions.clone());
        let world = &game.land.world;
        assert!(pirates::can_land(world, Pirates::Hard));
        assert!(!pirates::can_land(world, Pirates::Easy));
        let mut pier = world.find_room(RoomNumber(3144)).unwrap();
        let void = world.find_room(RoomNumber::VOID).unwrap();
        if !gone {
            let room = game.land.world.room_mut(pier).unwrap();
            let old = room.exits[Direction::West].clone().unwrap();
            assert_ne!(old.to, RoomNumber(525));
            room.exits[Direction::East] = Some(old);
        }
        both.start(at_hour(3), 1);
        both.each(|clock| {
            clock.set_pier(true);
            clock.order_pirates(1);
        });
        for hour in 4..=21 {
            if rebuilt && hour == 15 {
                let fresh = game.land.world.makes_a_room(RoomNumber(3144)).unwrap();
                assert_ne!(pier, fresh);
                pier = fresh;
                both.each(|clock| clock.set_pier(true));
            }
            let cpp = both.cpp.hour(&[]);
            let rust = both.rust.at_pier(&[], |at| pirates::happens(&mut game, at));
            assert_eq!(rust, cpp);
            let world = &game.land.world;
            let way = world
                .room(pier)
                .and_then(|room| room.exits[Direction::East].as_ref());
            assert_eq!(way.is_some(), cpp.state.way_to_the_ship);
            if hour == 4 {
                let way = way.unwrap();
                assert_eq!(way.to, RoomNumber(525));
                assert_eq!(way.key, ItemNumber::NONE);
                assert_eq!(way.flags.0, 0);
                assert!(way.description.present().is_none() && way.keyword.present().is_none());
            }
            let more = if gone { 3 } else { 2 };
            let crew = if hour < 15 { 7 } else { 7 + more };
            let in_void = if !gone || hour == 4 {
                0
            } else if rebuilt {
                7
            } else {
                crew
            };
            assert_eq!(world.people(void).count(), in_void);
            assert_eq!(world.people(pier).count(), crew - in_void);
            assert_eq!(world.characters().count(), crew);
            assert!(
                world
                    .characters()
                    .all(|(_, who)| who.kind() == Kind::Monster(MonsterNumber(529)))
            );
            if hour == 21 {
                let [.., here, visits] = cpp.state.town;
                assert_eq!((cpp.state.date[0], here, visits), (21, 0, 1));
                assert!(world.check().is_empty());
            }
            if hour == 4 && gone {
                let crew: Vec<_> = world.people(pier).collect();
                for who in crew {
                    game::movement::come_into(&mut game, who, void).unwrap();
                }
                game.land.world.remove_room(pier).unwrap();
                assert!(!pirates::can_land(&game.land.world, Pirates::Hard));
                both.each(|clock| clock.set_pier(false));
            } else if hour == 4 {
                // A new order changes who follows, but leaves the ship where it is.
                both.each(|clock| clock.order_pirates(3));
            }
        }
    }

    let mut clock = cpp();
    clock.start(at_hour(3), 1);
    clock.without_a_crew();
    clock.order_pirates(1);
    let mut tried = 0;
    let mut came = 0;
    for _ in 4..=15 {
        for note in clock.hour(&[]).notes {
            tried += usize::from(note.what == "make_mobile");
            came += usize::from(note.what == "char_to_room");
        }
    }
    assert_eq!((tried, came), (10, 0));
    let mut game = Ours::new(&scene);
    game.land.world = World::new(shipped_items(&[RoomNumber(3144)]));
    for _ in 0..tried {
        pirates::happens(&mut game, game::calendar::hour::AtPier::Pirate);
    }
    let missing = "Mobile (V) 529 does not exist in database.";
    let report = conformance::telling::Event::Log(missing.as_bytes().into());
    assert_eq!(game.happened(), vec![report; tried]);
    assert_eq!(game.land.world.characters().count(), came);

    let mut dock = cpp();
    dock.start(at_hour(3), 1);
    dock.set_pier(true);
    dock.order_pirates(1);
    let morning = dock.with_an_old_exit();
    assert!(morning.state.way_to_the_ship);
    let removed = morning.notes.iter().filter(|note| note.what == "free_exit");
    assert_eq!(removed.count(), 1);
}

/// A god who orders a disaster is told the hour in which it comes, in the words of `time`.
#[test]
fn a_god_is_told_when_a_disaster_comes() {
    let mut clock = cpp();
    let mut comes_at = |number: i32| {
        clock.start(at_hour(0), 1);
        clock.order_disaster(number);
        let strokes = (1..=DAY).find(|_| clock.hour(&[]).state.town[0] == 0);
        let stroke = strokes.unwrap_or_else(|| panic!("no disaster {number} in a day"));
        assert_eq!(
            clock.hour(&[]).state.town[1],
            1,
            "{number}: another one came by chance"
        );
        let half = if stroke % DAY < 12 { "am" } else { "pm" };
        format!("at {}{half} game time", (stroke + 11) % 12 + 1)
    };
    let world = quiet_world("disasters");
    god(&world);
    let server = world.start();
    let mut god = enter(&server, GOD);
    let told = [1, 2, 3, 4, 5].map(|number| {
        let said = shown(&mut god, &format!("@set disaster {number}"));
        let line = said.lines().find(|line| line.contains("game time"));
        (number, line.map(str::to_owned).unwrap_or(said))
    });
    for (number, line) in &told {
        let hour = comes_at(*number);
        assert!(line.contains(&hour), "{number} comes {hour}: {told:#?}");
    }
    god.leave();
    server.stop();
    world.shows_commands("calendar::a_god_is_told_when_a_disaster_comes");
    world.delete();
}

// ---- The calendar in Rust, compared with the C++ one -------------------------------------------

/// Both clocks. They must give the same answer to everything.
struct Both {
    cpp: Cpp,
    rust: Rust,
}

impl Both {
    fn new() -> Both {
        Both {
            cpp: cpp(),
            rust: Rust::new(Mistake::None),
        }
    }

    fn start(&mut self, unix: i64, seed: u64) -> State {
        let state = self.cpp.start(unix, seed);
        assert_eq!(self.rust.start(unix, seed), state, "a start at {unix}");
        state
    }

    fn hour(&mut self, first: &[i64]) -> Answer {
        let answer = self.cpp.hour(first);
        assert_eq!(self.rust.hour(first), answer);
        answer
    }

    fn each(&mut self, change: impl Fn(&mut dyn Clock)) {
        change(&mut self.cpp);
        change(&mut self.rust);
    }
}

/// Two servers that run for more than a year, with every disaster and every ship of pirates. All
/// that weather.c asks of the game is the same, in the same order, with 72 different texts for
/// players and the log. The comparisons in recovery also follow the people struck by a
/// disaster or by the lightning between the hours.
#[test]
fn every_hour_of_a_year_is_the_same_in_rust() {
    let mut both = Both::new();
    let mut texts = BTreeSet::new();
    let mut skies = BTreeSet::new();
    for (seed, start) in [(1, 0), (2, YEAR_1770 - 5 * MONTH + 100)] {
        let mut sky = both.start(at_hour(start), seed).weather[2];
        both.each(|clock| clock.set_pier(true));
        for hour in 0..YEAR + MONTH + DAY {
            if hour % DAY == 0 {
                let day = (hour / DAY) as i32;
                both.each(|clock| {
                    clock.order_disaster(day % 7);
                    clock.order_pirates(day % 5);
                });
            }
            let Answer { notes, state } = both.hour(&[]);
            let is_text = |note: &&Note| note.what.starts_with("send_to") || note.what == "slog";
            let told = notes.iter().filter(is_text);
            texts.extend(told.map(|note| (note.what.clone(), note.with.clone())));
            skies.insert((sky, state.weather[2]));
            sky = state.weather[2];
        }
    }
    let texts: Vec<_> = texts.iter().collect();
    assert_eq!(texts.len(), 72, "{texts:#?}");
    // From each sky to itself and to its neighbours.
    assert_eq!(skies.len(), 10, "{skies:?}");
}

/// The first and the last second of every hour of a year, and of the hours around the turn of
/// many more, up to the last year that 16 bits can count, and beyond.
#[test]
fn a_start_at_any_hour_is_the_same_in_rust() {
    let mut both = Both::new();
    let mut seed = 0;
    let mut both_ends = |hour: i64| {
        for second in [0, HOUR - 1] {
            seed += 1;
            both.start(at_hour(hour) + second, seed);
        }
    };
    (0..YEAR).for_each(&mut both_ends);
    let years = (1..=2000).chain([32_767, 32_768, 32_769, 65_535, 65_536, 65_537]);
    for year in years {
        (year * YEAR - 1..=year * YEAR).for_each(&mut both_ends);
    }
}

/// How a server draws the pressure that it starts with depends on the month.
#[test]
fn a_start_draws_the_same_weather_in_rust() {
    let mut both = Both::new();
    for month in 0..12 {
        let mut pressures = BTreeSet::new();
        for seed in 0..1500 {
            pressures.insert(both.start(at_hour(month * MONTH), seed).weather[0]);
        }
        let most = if (7..=10).contains(&month) { 50 } else { 80 };
        assert!(
            pressures.iter().copied().eq(961..=960 + most),
            "month {month}: {pressures:?}"
        );
    }
}

/// The year is a number of 16 bits. After 32767, in the year 2663 of the real world, comes
/// -32768, and nothing else changes.
#[test]
fn the_year_after_the_last_is_the_same_in_rust() {
    let mut both = Both::new();
    both.start(at_hour(32_768 * YEAR - DAY - 3), 1);
    let days: Vec<_> = (0..DAY * 2)
        .map(|_| {
            let State { date, time, .. } = both.hour(&[]).state;
            (date, time)
        })
        .collect();
    let turn = days.iter().position(|(date, _)| date[3] < 0).unwrap();
    assert_eq!(days[turn - 1].0, [23, 29, 11, 32_767]);
    assert_eq!(days[turn].0, [0, 0, 0, -32_768]);
    assert!(days[turn].1.contains("The 1st day of the month of Breen."));
}

/// Before the calendar begins, a C++ server has hours, days and months below 0, for which `time`
/// has no names. In Rust there is no such date, and a start says so.
#[test]
fn rust_has_no_date_before_the_first() {
    let mut clock = cpp();
    let before = [
        1,
        74,
        75,
        76,
        DAY * HOUR,
        MONTH * HOUR,
        YEAR * HOUR + 1,
        EPOCH,
        EPOCH + 1,
    ];
    for seconds in before.into_iter().chain([EPOCH - i64::from(i32::MIN)]) {
        let unix = EPOCH - seconds;
        let refused = RustDate::at(UnixTime(unix)).unwrap_err();
        assert!(refused.to_string().contains(&unix.to_string()), "{refused}");
        let State { date, .. } = clock.start(unix, 1);
        assert!(date.iter().all(|part| *part <= 0), "{unix}: {date:?}");
        let begun = seconds < HOUR; // the C++ server takes the last seconds for hour 0
        assert_eq!(
            date.iter().all(|part| *part == 0),
            begun,
            "{unix}: {date:?}"
        );
        assert_eq!(when(Span::between(UnixTime(EPOCH), UnixTime(unix))), date);
    }
    assert!(RustDate::at(UnixTime(i64::MIN)).is_err());
    assert!(RustDate::at(UnixTime(EPOCH)).is_ok());
}

fn when(span: Span) -> [i64; 4] {
    let Span {
        hours,
        days,
        months,
        years,
    } = span;
    [hours.into(), days.into(), months.into(), years.into()]
}

/// How old a character is, from any birth to any time, also where one of them is damaged.
#[test]
fn an_age_is_the_same_in_rust() {
    let mut clock = cpp();
    let same = |clock: &mut Cpp, birth: i64, now: i64| {
        let age = Span::between(UnixTime(birth), UnixTime(now));
        assert_eq!(when(age), clock.age(birth, now), "born {birth}, now {now}");
        age
    };
    for hours in [1, DAY, MONTH, YEAR, 18 * YEAR, 32_768 * YEAR, 65_536 * YEAR] {
        for birth in [EPOCH, 0, -1, i64::from(i32::MAX)] {
            for second in [-HOUR, -1, 0, 1, HOUR - 1, HOUR] {
                let lasted = hours * HOUR + second;
                same(&mut clock, birth, birth + lasted);
                same(&mut clock, birth + lasted, birth);
            }
        }
    }
    let births = gens::int(i32::MIN..=i32::MAX);
    let near = (
        gens::int(-3i64..=3),
        gens::int(-2 * DAY * HOUR..=2 * DAY * HOUR),
    );
    let far = gens::int(i64::from(i32::MIN)..=1 << 40);
    reaches(
        &[
            "a birthday",
            "nobody is born yet",
            "more than 16 bits of years",
        ],
        10_000,
        (births, gens::bool(), near, far),
        |(birth, is_near, (years, seconds), far)| {
            let birth = i64::from(birth);
            let near = birth + years * YEAR * HOUR + seconds;
            let now = if is_near { near } else { far };
            let age = same(&mut clock, birth, now);
            cover(age.is_birthday(), "a birthday");
            cover(now < birth, "nobody is born yet");
            let years = (now - birth) / (YEAR * HOUR);
            cover(years != i64::from(age.years), "more than 16 bits of years");
        },
    );
}

/// How long somebody has played, which a save counts in seconds of the real world.
#[test]
fn the_time_played_is_the_same_in_rust() {
    let mut clock = cpp();
    let mut same = |seconds: i64| {
        let Played { hours, days } = Played::seconds(seconds);
        let played = [hours.into(), days.into(), -1, -1];
        assert_eq!(played, clock.played(seconds), "{seconds}");
    };
    for hours in [0, 1, 24, 25, 32_767 * 24, 32_768 * 24, 65_536 * 24] {
        for second in [-1, 0, 1, 3599] {
            same(hours * 3600 + second);
            same(-(hours * 3600 + second));
        }
    }
    let any = gens::int(i32::MIN..=i32::MAX);
    reaches(&[], 5_000, any, |seconds| same(seconds.into()));
}

/// One random number, whatever is asked for.
struct Drawn(i64);

impl Random for Drawn {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        (self.0 % i64::from(to - from + 1)) as i32 + from
    }

    fn number_range(&mut self, _: i32, _: i32) -> i32 {
        unreachable!("no disaster draws from the other generator")
    }
}

/// For each disaster, every number that decides whether it strikes the first character. The C++
/// server tells a player of a low level who has been struck that somebody spared them.
#[test]
fn a_disaster_strikes_the_same_in_rust() {
    const SPARED: [&str; 2] = ["Someone ", "God pulls the heavy debris"];
    let mut clock = cpp();
    for disaster in Disaster::ALL {
        let mut struck = Vec::new();
        let (stroke, begins) = DISASTERS[match disaster {
            Disaster::DarkCloud => 0,
            Disaster::Volcano => 1,
            Disaster::Earthquake => 2,
            Disaster::LightningStorm => 3,
            Disaster::Tornado => 4,
        }];
        for drawn in 0..1000 {
            clock.start(at_hour(stroke - 1), 1);
            clock.hour(&[begins, drawn]);
            let spared = SPARED.iter().any(|words| clock.told.contains(words));
            let strikes = disaster.strikes(&mut Drawn(drawn));
            assert_eq!(strikes, spared, "{disaster:?}, {drawn}: {}", clock.told);
            struck.extend(spared.then_some(drawn));
        }
        assert_eq!(struck.len(), 1, "{disaster:?}: {struck:?}");
        crate::recovery::when_struck(disaster, stroke, struck[0]);
    }
}

/// What gods, spells and restarts do between the hours, near the end of a day, a month, a year
/// and the last year. A step is a pair of numbers, so that a failure becomes a short one.
#[test]
fn any_history_is_the_same_in_rust() {
    let starts = [0, DAY, MONTH, YEAR, YEAR_1770, 32_768 * YEAR];
    let start = (
        gens::int(0usize..=5),
        gens::int(0i64..=30),
        gens::int(0u64..=u64::MAX),
    );
    let steps = gens::vec((gens::int(0u8..=19), gens::int(0u8..=5))).len(1..=90);
    let mut both = Both::new();
    reaches(
        &OUTCOMES,
        1000,
        (start, steps),
        |((boundary, before, seed), steps)| {
            let mut happened = BTreeSet::new();
            let start = (starts[boundary] - before).max(0);
            both.each(|clock| clock.set_pier(true));
            let mut state = both.start(at_hour(start), seed);
            let mut pier = true;
            for (step, value) in steps {
                let number = i32::from(value);
                match step {
                    0 => both.each(|clock| clock.order_disaster(number)),
                    1 => both.each(|clock| clock.order_pirates(number)),
                    2 => both.each(|clock| clock.set_sky(number % 4)),
                    3 => {
                        pier = value > 1;
                        both.each(|clock| clock.set_pier(pier));
                    }
                    4 if value < 2 => {
                        let down = 23 * i64::from(value);
                        state = both.start(state.unix + down * HOUR, seed);
                        happened.insert("a restart");
                    }
                    _ => {
                        let first = first_number(state.date[0] + 1, step < 12, value);
                        let before = state;
                        state = both.hour(&first).state;
                        happened.extend(what_happened(&before, &state, !first.is_empty(), pier));
                    }
                }
            }
            for outcome in OUTCOMES {
                cover(happened.contains(outcome), outcome);
            }
        },
    );
}

/// The first random number of an hour that brings a disaster by chance: at 1, 2, 11, 23 and
/// 24 o'clock. And those that bring pirates at 4.
const DISASTERS: [(i64, i64); 5] = [(1, 358), (2, 49), (11, 923), (23, 216), (24, 513)];
const SHIPS: [i64; 3] = [4, 24, 49];

fn first_number(stroke: i64, lucky: bool, value: u8) -> Vec<i64> {
    let number = match stroke {
        4 => SHIPS.get(usize::from(value)).copied(),
        _ => DISASTERS.iter().find(|d| d.0 == stroke).map(|d| d.1),
    };
    number.filter(|_| lucky).into_iter().collect()
}

const OUTCOMES: [&str; 10] = [
    "a month begins",
    "a year begins",
    "a disaster by chance",
    "a disaster by order",
    "pirates come by chance",
    "pirates come by order",
    "pirates find no pier",
    "pirates leave",
    "pirates leave a pier that is gone",
    "a restart",
];

/// What an hour brought. `by_chance` is whether its first random number was given to bring it.
fn what_happened(before: &State, after: &State, by_chance: bool, pier: bool) -> Vec<&'static str> {
    let begins = |part: usize| after.date[part] != before.date[part];
    let [
        ordered,
        disasters_before,
        pirates,
        here_before,
        visits_before,
    ] = before.town;
    let [_, disasters, _, here, visits] = after.town;
    let struck = disasters > disasters_before;
    let came = here > here_before;
    let left = visits > visits_before;
    let could_come = before.date[0] == 3 && here_before == 0 && (by_chance || pirates > 0);
    let outcomes = [
        begins(2),
        begins(3),
        struck && by_chance,
        struck && !by_chance && ordered > 0,
        came && by_chance,
        came && !by_chance && pirates > 0,
        could_come && !pier,
        left && pier,
        left && !pier,
        false,
    ];
    let happened = OUTCOMES.into_iter().zip(outcomes);
    happened
        .filter(|(_, it)| *it)
        .map(|(name, _)| name)
        .collect()
}

/// A game around the Rust calendar that puts the hour into 0 to 23 before it calls the programs
/// of monsters. All that players see is right, every hour, and no random number is another one.
/// Only what the programs were given tells, at midnight and at no other hour.
#[test]
fn a_lost_hour_24_is_noticed_although_the_date_is_right() {
    let mut cpp = cpp();
    let mut wrong = Rust::new(Mistake::MidnightIsHour0);
    let start = at_hour(YEAR_1770 - 2 * DAY);
    assert_eq!(wrong.start(start, 1), cpp.start(start, 1));
    let mut midnights = 0;
    for _ in 0..4 * DAY {
        let [right, wrong] = [cpp.hour(&[]), wrong.hour(&[])];
        assert_eq!(wrong.state, right.state);
        let midnight = right.state.date[0] == 0;
        assert_eq!(wrong.notes != right.notes, midnight, "{:?}", right.state);
        if midnight {
            midnights += 1;
            assert_eq!(hours_given(&right), [24; 4]);
            assert_eq!(hours_given(&wrong), [0; 4]);
        }
    }
    assert_eq!(midnights, 4);
}

fn hours_given(answer: &Answer) -> Vec<i64> {
    let programs = answer.notes.iter().filter_map(Note::program);
    programs.map(|(_, hour)| hour).collect()
}

// ---- The models ---------------------------------------------------------------------------------

/// spec/calendar.spock picks the hours and the restarts, and each clock must be where the model
/// is after every one. One that gives the programs hour 0 is noticed.
#[test]
fn both_clocks_follow_the_model() {
    let pulse = driver("pulse", Build::Normal);
    spock_test("spec/calendar.spock")
        .driver("calendar-driver", env!("CARGO_BIN_EXE_calendar-driver"))
        .env("CALENDAR", program())
        .env("PULSE", pulse)
        .gives(&[
            agrees("calendar_cpp"),
            agrees("calendar_rust"),
            differs("calendar_midnight_is_0", "State::run", &["called"]),
        ]);
}

/// The hours that a clock had, in the steps of spec/midnight/Midnight.tla.
fn recording(clock: &mut dyn Clock, start: i64, hours: i64) -> Vec<Value> {
    let looks = |[hour, day, month, _]: [i64; 4]| json!({"hour": hour, "day": day, "month": month});
    let with = |mut state: Value, name: &str, value: Value| {
        state[name] = value;
        state
    };
    let nobody = json!({
        "player_1": "None", "player_2": "None", "monster_1": "None", "monster_2": "None",
    });
    let state = clock.start(at_hour(start), 1);
    let mut trace = vec![json!({"state": with(looks(state.date), "striking", json!(false))})];
    for _ in 0..hours {
        let answer = clock.hour(&[]);
        trace.push(json!({"action": "Strike"}));
        let mut weather_changes = false;
        // Which programs have run is in every line, so that none can be missing.
        let mut given = nobody.clone();
        for note in &answer.notes {
            let state = note.shown.map_or(json!({}), looks);
            let state = with(state, "given", given.clone());
            let month = MONTHS
                .iter()
                .position(|(_, says)| note.with == format!(r"{says}\n\r"));
            trace.push(if let Some((program, hour)) = note.program() {
                let program = program.replace(' ', "_");
                given[program.as_str()] = json!({"hour": hour, "day": state["day"]});
                let state = with(state, "given", given.clone());
                json!({"action": "RunProgram", "params": [program], "state": state})
            } else if let Some(first) = month {
                // Some months begin with the same words.
                let now = note.shown.unwrap()[2] as usize;
                let same = MONTHS[now].1 == MONTHS[first].1;
                let told = if same { now } else { first };
                json!({"action": "TellMonth", "state": with(state, "told", json!(told))})
            } else if weather_changes {
                // Its other dice, and what players are told of it.
                json!({"state": state})
            } else if note.what == "dice" {
                weather_changes = true;
                json!({"action": "ChangeWeather", "state": state})
            } else {
                json!({"action": "HourHappens", "state": state})
            });
        }
        let state = with(looks(answer.state.date), "striking", json!(false));
        trace.push(json!({"action": "Over", "state": state}));
    }
    trace
}

/// The line of a recording that the model does not allow. Only one step may be missing in a row,
/// which is that of the date: nobody sees it move.
fn refused(trace: &[Value]) -> Option<usize> {
    not_in_the_model("midnight/Midnight", &["-hidden", "1", "-stutter"], trace)
}

/// Days that end within a month, with a month and with a year.
#[test]
fn midnights_conform() {
    for start in [10 * DAY - 3, 4 * MONTH - 3, YEAR_1770 - 3] {
        let recorded = recording(&mut cpp(), start, DAY + 3);
        assert_eq!(refused(&recorded), None, "the C++ clock from hour {start}");
        let rust = recording(&mut Rust::new(Mistake::None), start, DAY + 3);
        assert_eq!(rust, recorded);
    }
}

/// The model refuses each of these at the first step that is wrong.
#[test]
fn wrong_midnights_are_rejected() {
    let start = YEAR_1770 - 2;
    let recorded = recording(&mut cpp(), start, 3);
    let step = |action: &str, from: usize| {
        let found = recorded[from..]
            .iter()
            .position(|line| line["action"] == action);
        from + found.unwrap_or_else(|| panic!("no {action} after {from}: {recorded:#?}"))
    };
    let midnight = step("Strike", step("Strike", 0) + 1);
    let first_program = step("RunProgram", midnight);
    let month = step("TellMonth", midnight);
    let weather = step("ChangeWeather", midnight);

    let hour_0 = recording(&mut Rust::new(Mistake::MidnightIsHour0), start, 3);
    assert_eq!(refused(&hour_0), Some(first_program + 1), "given hour 0");

    let mut lost = recorded.clone();
    let program = lost.remove(first_program)["params"][0].clone();
    for line in &mut lost[first_program..weather] {
        line["state"]["given"][program.as_str().unwrap()] = json!("None");
    }
    assert_eq!(refused(&lost), Some(month), "a program that never ran");

    let mut untold = recorded.clone();
    untold.remove(month);
    assert_eq!(refused(&untold), Some(weather), "a month without a word");

    let mut thirteenth = recorded.clone();
    thirteenth[month]["state"]["told"] = json!(12);
    assert_eq!(refused(&thirteenth), Some(month + 1), "the 13th month");

    let mut early = recorded.clone();
    let step = early.remove(weather);
    early.insert(first_program, step);
    assert_eq!(
        refused(&early),
        Some(first_program + 1),
        "weather by the old month"
    );
}
