//! The game's date. While the server runs, each hour must be the one that a server starting
//! at that time works out, so that a restart does not move the date.
//!
//! `drive/calendar.c` lets the hours of the real server pass without the rest of the game.
//! What a date should be is worked out here, from the time alone.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use crate::game::{GOD, enter, god, shown};
use crate::sweep::quiet_world;
use conformance::compile::{Build, driver};
use conformance::server::{Client, Server, World};

/// When the game's year 0 began, in Unix time: `beginning_of_time` in db.c.
const EPOCH: i64 = 650_336_715;
/// Seconds in a game hour.
const HOUR: i64 = 75;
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

    fn parse(text: &str) -> Date {
        let numbers: Vec<i64> = text.split(' ').map(|n| n.parse().unwrap()).collect();
        let [hour, day, month, year] = numbers[..] else {
            panic!("not a date: {text:?}");
        };
        Date {
            hour,
            day,
            month,
            year,
        }
    }

    /// What `time` answers, with a | at the end of each line.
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
            "It is {hour} o'clock {half}, on {weekday}|The {day}{suffix} day of the month of {month}.|"
        )
    }
}

/// One line of `drive/calendar.c`.
struct Hour {
    /// Game hours since the epoch.
    at: i64,
    running: Date,
    started: Date,
    moon: i64,
    told: String,
    time: String,
}

impl Hour {
    fn parse(line: &str) -> Hour {
        let parts: Vec<&str> = line.split('\t').collect();
        let [unix, running, started, moon, told, time] = parts[..] else {
            panic!("not an hour: {line:?}");
        };
        Hour {
            at: (unix.parse::<i64>().unwrap() - EPOCH) / HOUR,
            running: Date::parse(running),
            started: Date::parse(started),
            moon: moon.parse().unwrap(),
            told: told.into(),
            time: time.into(),
        }
    }
}

/// Let `hours` pass in a server that started `start` hours after the epoch, for each start.
/// Each of these runs begins with the hour of its start, so it is one longer than `hours`.
fn run(hours: usize, starts: &[i64]) -> Vec<Vec<Hour>> {
    static DRIVER: OnceLock<PathBuf> = OnceLock::new();
    let output = Command::new(DRIVER.get_or_init(|| driver("calendar", Build::Normal)))
        .arg(hours.to_string())
        .args(starts.iter().map(|h| (EPOCH + h * HOUR).to_string()))
        .stderr(Stdio::null()) // the server's log
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{} after {:?}",
        output.status,
        text.lines().last()
    );
    let mut lines = text.lines().map(Hour::parse);
    let runs: Vec<Vec<Hour>> = starts
        .iter()
        .map(|&start| {
            let run: Vec<Hour> = lines.by_ref().take(hours + 1).collect();
            let at: Vec<i64> = run.iter().map(|hour| hour.at).collect();
            assert_eq!(at, (start..=start + hours as i64).collect::<Vec<_>>());
            run
        })
        .collect();
    assert!(lines.next().is_none());
    runs
}

/// What is wrong with an hour that passed.
fn problems(before: &Hour, hour: &Hour) -> Vec<String> {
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
        .split('|')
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
    // Its 28 stages have nothing to do with the months.
    let moon = match (date.hour, before.moon) {
        (0, 28..) => 1,
        (0, stage) => stage + 1,
        (_, stage) => stage,
    };
    check("the moon is at", hour.moon.to_string(), moon.to_string());
    problems
}

/// Let `hours` pass after each start, and check every one.
fn check(hours: usize, starts: &[i64]) {
    let problems: Vec<String> = run(hours, starts)
        .iter()
        .flat_map(|run| run.windows(2))
        .flat_map(|pair| problems(&pair[0], &pair[1]))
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
    check(hours as usize, &[0, YEAR_1770 - 5 * MONTH + 100]);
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

/// The turn of a year as a player outdoors sees it, and then a restart. A monster's program
/// for midnight runs before the date changes.
#[test]
fn a_player_sees_the_new_year_and_a_restart_keeps_it() {
    const VAMPIRE: i32 = 5408; // Ischade, whose own program for midnight brings a fighter
    const MIDNIGHT: &str = "It is midnight.";
    let world = quiet_world("newyear");
    fs::write(
        world.lib().join("mobprogs/prophecy/ischade.prg"),
        format!(">weather_prog midnight\n  say {MIDNIGHT}\n~\n@\n"),
    )
    .unwrap();
    god(&world);
    let server = start_at(&world, YEAR_1770 - 1);
    let mut player = enter(&server, GOD);
    shown(&mut player, &format!("load mob {VAMPIRE}"));
    assert_eq!(day(&mut player), "The 30th day of the month of Volanr.");
    let midnight = player.wait_for(&[MIDNIGHT], Duration::from_secs(120));
    assert!(midnight.is_some(), "no midnight; closed: {}", player.closed);
    let after = shown(&mut player, "time"); // with all that came since those words
    assert!(after.contains(MONTHS[0].1), "{after}");
    assert!(
        after.contains("The 1st day of the month of Breen."),
        "{after}"
    );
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
