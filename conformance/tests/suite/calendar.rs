//! The game's date. While the server runs, each hour must be the one that a server starting
//! at that time works out, so that a restart does not move the date.
//!
//! `drive/calendar.c` lets the hours of the real server pass without the rest of the game.
//! What a date should be is worked out here, from the time alone.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use crate::game::{GOD, enter, god, shown};
use crate::sweep::quiet_world;
use conformance::calendar::{Answer, Clock, Cpp, EPOCH, HOUR, Note, State, at_hour};
use conformance::compile::{Build, driver};
use conformance::server::{Client, Server, World};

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
        // Half an hour later, so that a slow start does not come into the next one.
        command.env("PACE_TIME", (EPOCH + hour * HOUR + HOUR / 2).to_string());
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

    let server = start_at(&world, YEAR_1770);
    let mut player = enter(&server, GOD);
    assert_eq!(day(&mut player), "The 1st day of the month of Breen.");
    player.leave();
    server.stop();
    world.shows_commands("calendar::a_player_sees_the_new_year_and_a_restart_keeps_it");
    world.delete();
}

// ---- What patches 0081 to 0083 mended ----------------------------------------------------------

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

/// Pirates come at four in the morning, a god purges their pier, and at nine in the evening
/// there is no way to close.
#[test]
fn pirates_leave_a_pier_that_is_gone() {
    let mut clock = cpp();
    clock.start(at_hour(3), 1);
    clock.set_pier(true);
    clock.order_pirates(1);
    assert!(clock.hour(&[]).state.way_to_the_ship);
    clock.set_pier(false);
    let last = (5..=21).map(|_| clock.hour(&[]).state).last().unwrap();
    let [.., here, visits] = last.town;
    assert_eq!((last.date[0], here, visits), (21, 0, 1));
}
