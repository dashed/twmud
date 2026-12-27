//! The game's calendar: 24 hours to a day, 30 days to a month, 12 months to a year, and 75 real
//! seconds to an hour.
//!
//! This file is the arithmetic alone. [`hour`] says what happens in the game as an hour begins,
//! and in which order, and [`weather`] what becomes of the weather then.
//!
//! The C++ server keeps an hour, a day, a month and a year, and works them out in two ways: from
//! the time when it starts (`mud_time_passed` in utility.c), and hour by hour while it runs
//! (`another_hour` in weather.c). They did not always agree. Here a [`Date`] is one number, the
//! hours since the calendar began, and all else follows from it, the sun and the moon too.
//! `spec/calendar.spock` proves that the two ways come to the same.
//!
//! # Which times there are
//!
//! The game has a date from [`EPOCH`] on, in August 1990. A C++ server that starts before that
//! has negative hours, days and months, and `time` then reads outside the names of the months, so
//! [`Date::at`] refuses. The year is a number of 16 bits in both: after 32767, in the year 2663 of
//! the real world, comes -32768, and the rest goes on as before. How long something has lasted
//! ([`Span`]) may also be negative.

use std::fmt;

pub mod hour;
pub mod weather;

/// Real seconds since 1970, as the system's clock counts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnixTime(pub i64);

/// Whoever knows what time it is.
pub trait Clock {
    fn now(&self) -> UnixTime;
}

/// The hour shown in the game. It changes when a pulse turns the
/// calendar, not each time somebody asks for the wall clock.
pub trait Daytime {
    /// From midnight, 0 to 23.
    fn hour(&self) -> u8;
}

/// Whoever knows where the server is as well, and so what a time is called there.
pub trait Dates: Clock {
    /// As `ctime` writes it, without the end of the line.
    fn ctime(&self, time: UnixTime) -> Vec<u8>;
}

/// When the first hour of the year 0 began: `beginning_of_time` in db.c.
pub const EPOCH: UnixTime = UnixTime(650_336_715);

const SECONDS_IN_AN_HOUR: u8 = 75;

impl UnixTime {
    /// How many real seconds of the game's hour are over, from 0 to 74.
    pub fn into_the_hour(self) -> u8 {
        let (_, left) = split(self.0.wrapping_sub(EPOCH.0), SECONDS_IN_AN_HOUR);
        left.rem_euclid(SECONDS_IN_AN_HOUR as i8) as u8
    }
}

const HOURS_IN_A_DAY: u8 = 24;
const DAYS_IN_A_MONTH: u8 = 30;
const MONTHS_IN_A_YEAR: u8 = 12;
/// Real seconds.
pub const SECONDS_IN_A_YEAR: i64 = SECONDS_IN_AN_HOUR as i64
    * HOURS_IN_A_DAY as i64
    * DAYS_IN_A_MONTH as i64
    * MONTHS_IN_A_YEAR as i64;

/// Whole hours of the game, negative if time went back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GameHours(pub i64);

impl GameHours {
    /// Those that passed from one time to another. An hour that has not ended does not count.
    pub fn between(from: UnixTime, to: UnixTime) -> GameHours {
        let (hours, _) = split(to.0.wrapping_sub(from.0), SECONDS_IN_AN_HOUR);
        GameHours(hours)
    }
}

/// How long something has lasted, in years, months, days and hours of the game: how old a
/// character is, above all (`age` in utility.c). Before a birth, no part is above 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub hours: i8,
    pub days: i8,
    pub months: i8,
    /// The C++ server has 16 bits for it too, and leaves out what does not fit.
    pub years: i16,
}

impl Span {
    pub fn between(from: UnixTime, to: UnixTime) -> Span {
        GameHours::between(from, to).into()
    }

    /// Whether a character of this age is told that it is their birthday, which is so for the
    /// whole first day of each of their years.
    pub fn is_birthday(self) -> bool {
        self.months == 0 && self.days == 0
    }
}

impl From<GameHours> for Span {
    fn from(hours: GameHours) -> Span {
        let (days, hours) = split(hours.0, HOURS_IN_A_DAY);
        let (months, days) = split(days, DAYS_IN_A_MONTH);
        let (years, months) = split(months, MONTHS_IN_A_YEAR);
        Span {
            hours,
            days,
            months,
            years: years as i16,
        }
    }
}

/// How often `by` goes into the whole, and what is left. Both have the sign of the whole.
fn split(whole: i64, by: u8) -> (i64, i8) {
    let times = whole / i64::from(by);
    (times, (whole - times * i64::from(by)) as i8)
}

/// How long somebody has played, in days and hours of the real world: `real_time_passed` in
/// utility.c.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Played {
    pub hours: i8,
    /// 16 bits, as in the C++ server: enough for 89 years.
    pub days: i16,
}

impl Played {
    pub fn seconds(seconds: i64) -> Played {
        let hours = seconds / 3600;
        Played {
            hours: (hours % 24) as i8,
            days: (hours / 24) as i16,
        }
    }
}

/// The game's months. Their numbers start at 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Month {
    Breen,
    Andaria,
    Moruthus,
    Drellan,
    Eseris,
    Sperraz,
    Hespar,
    Languel,
    Produr,
    Gethur,
    Escharia,
    Volanr,
}

impl Month {
    pub const ALL: [Month; MONTHS_IN_A_YEAR as usize] = [
        Month::Breen,
        Month::Andaria,
        Month::Moruthus,
        Month::Drellan,
        Month::Eseris,
        Month::Sperraz,
        Month::Hespar,
        Month::Languel,
        Month::Produr,
        Month::Gethur,
        Month::Escharia,
        Month::Volanr,
    ];

    pub fn number(self) -> u8 {
        self as u8
    }
}

/// As `time` says it: `month_name` in constants.c.
impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// `weekdays` in constants.c. The first day of a year is an Orulsday.
const WEEKDAYS: [&str; 7] = [
    "Ilsday",
    "Orulsday",
    "Thurfirday",
    "Eshisday",
    "Falanday",
    "Anensday",
    "Shiprisday",
];

/// An hour of the game's life, from the first one of the year 0 on. It comes from the clock, or from
/// the hour before it, and nobody can write one:
///
/// ```compile_fail,E0451
/// use game::calendar::{Date, GameHours};
/// let never = Date { hours: GameHours(-1) };
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    /// Since [`EPOCH`], and never negative.
    hours: GameHours,
}

/// The clock stands before [`EPOCH`], when the game has no date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeforeTheCalendar(pub UnixTime);

impl fmt::Display for BeforeTheCalendar {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (now, first) = (self.0.0, EPOCH.0);
        write!(
            f,
            "the clock says {now}, and the game's calendar begins at {first}"
        )
    }
}

impl std::error::Error for BeforeTheCalendar {}

impl Date {
    /// The date at this time.
    pub fn at(now: UnixTime) -> Result<Date, BeforeTheCalendar> {
        if now < EPOCH {
            return Err(BeforeTheCalendar(now));
        }
        let hours = GameHours::between(EPOCH, now);
        Ok(Date { hours })
    }

    /// The date an hour later.
    pub fn next(self) -> Date {
        let hours = GameHours(self.hours.0 + 1);
        Date { hours }
    }

    /// From 0 to 23.
    pub fn hour(self) -> u8 {
        Span::from(self.hours).hours as u8
    }

    /// From 0 to 29. Players read a number that is one higher.
    pub fn day(self) -> u8 {
        Span::from(self.hours).days as u8
    }

    pub fn month(self) -> Month {
        Month::ALL[Span::from(self.hours).months as usize]
    }

    pub fn year(self) -> i16 {
        Span::from(self.hours).years
    }

    pub fn moon(self) -> Moon {
        let (days, _) = split(self.hours.0, HOURS_IN_A_DAY);
        let (_, stage) = split(days, Moon::STAGES);
        Moon(stage as u8 + 1)
    }
}

/// The stage that the moon is in, from 1 to 28, whatever the month. It moves on at midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Moon(u8);

impl Moon {
    pub const STAGES: u8 = 28;

    pub fn stage(self) -> u8 {
        self.0
    }

    pub fn phase(self) -> Phase {
        match self.0 {
            4..12 => Phase::Waxing,
            12..20 => Phase::Full,
            20..28 => Phase::Waning,
            _ => Phase::New,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    New,
    Waxing,
    Full,
    Waning,
}

/// How much sun there is, which some spells need.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sunlight {
    Dark,
    Rise,
    Light,
    Set,
}

impl Sunlight {
    /// At this hour of the day, 0 to 24.
    fn at(hour: u8) -> Sunlight {
        match hour {
            5..7 => Sunlight::Rise,
            7..18 => Sunlight::Light,
            18..20 => Sunlight::Set,
            _ => Sunlight::Dark,
        }
    }
}

/// The stroke of an hour, from 1 to 24. Midnight is the 24th of the day that ends with it, and
/// not hour 0 of the next: a monster with a program for midnight waits for 24, and one that waits
/// for 0 is never called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stroke(u8);

impl Stroke {
    /// The one that ends the hour of this date.
    fn after(date: Date) -> Stroke {
        Stroke(date.hour() + 1)
    }

    pub fn number(self) -> u8 {
        self.0
    }

    pub fn is_midnight(self) -> bool {
        self.0 == HOURS_IN_A_DAY
    }
}

/// What the game's clock shows. That is a [`Date`], but for a short while in each hour, when the
/// hour has struck and the date has not moved on: at midnight, the clock then shows 24 on the old
/// day. Only [`hour::Calendar::shows`] makes these, so nobody else has to know when that is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shown {
    date: Date,
    stroke: Option<Stroke>,
}

impl Shown {
    /// From 0 to 24.
    pub fn hour(self) -> u8 {
        self.stroke.map_or(self.date.hour(), Stroke::number)
    }

    pub fn day(self) -> u8 {
        self.date.day()
    }

    pub fn month(self) -> Month {
        self.date.month()
    }

    pub fn year(self) -> i16 {
        self.date.year()
    }

    pub fn moon(self) -> Moon {
        self.date.moon()
    }

    pub fn sunlight(self) -> Sunlight {
        Sunlight::at(self.hour())
    }
}

/// What a player reads who types `time`: `do_time` in act.info.c. It does not say the year.
impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let hour = match self.hour() % 12 {
            0 => 12,
            hour => hour,
        };
        let half = if self.hour() < 12 { "am" } else { "pm" };
        let day_of_the_year =
            u16::from(self.month().number()) * u16::from(DAYS_IN_A_MONTH) + u16::from(self.day());
        let weekday = WEEKDAYS[usize::from(day_of_the_year + 1) % WEEKDAYS.len()];
        let day = self.day() + 1;
        let suffix = match day {
            1 | 21 => "st",
            2 | 22 => "nd",
            3 | 23 => "rd",
            _ => "th",
        };
        write!(f, "It is {hour} o'clock {half}, on {weekday}\n\r")?;
        let month = self.month();
        write!(f, "The {day}{suffix} day of the month of {month}.\n\r")
    }
}

/// What must be true of the arithmetic, for any number: see conformance/prove.sh.
///
/// All of it is [`split`], which is proved for whatever 64 bits can hold. A date is three splits
/// after each other, which takes Kani some minutes for so many numbers. So that proof stops where the
/// 16 bits of the year do; that it goes on so for ever is proved in spec/calendar.spock.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// There is only one way to do this right: what is left is less than the divisor and has the
    /// sign of the whole.
    fn splits(rule: impl Fn(i64) -> (i64, i8), by: i64) {
        let whole: i64 = kani::any();
        let (times, left) = rule(whole);
        let left = i64::from(left);
        assert!(times * by + left == whole);
        assert!(if whole < 0 {
            -by < left && left <= 0
        } else {
            0 <= left && left < by
        });
        kani::cover!(whole == i64::MIN, "the lowest number");
        kani::cover!(whole == i64::MAX, "the highest number");
        kani::cover!(whole > by && left == 0, "nothing left");
        kani::cover!(
            whole < -by && left == 1 - by,
            "as much left as can be, below 0"
        );
    }

    #[kani::proof]
    fn an_hour_is_75_seconds() {
        splits(|whole| split(whole, SECONDS_IN_AN_HOUR), 75);
    }

    #[kani::proof]
    fn a_day_is_24_hours() {
        splits(|whole| split(whole, HOURS_IN_A_DAY), 24);
    }

    #[kani::proof]
    fn a_month_is_30_days() {
        splits(|whole| split(whole, DAYS_IN_A_MONTH), 30);
    }

    #[kani::proof]
    fn a_year_is_12_months() {
        splits(|whole| split(whole, MONTHS_IN_A_YEAR), 12);
    }

    #[kani::proof]
    fn the_moon_has_28_stages() {
        splits(|whole| split(whole, Moon::STAGES), 28);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn one_wrong_number_is_noticed() {
        let wrong = |whole| match whole {
            8640 => split(8641, HOURS_IN_A_DAY),
            _ => split(whole, HOURS_IN_A_DAY),
        };
        splits(wrong, 24);
    }

    /// `adds_up` in spec/calendar.spock, for time that went back too. That each part is less than
    /// one of the next is in the proofs above.
    #[kani::proof]
    fn a_date_adds_up() {
        let passed: i64 = kani::any();
        let end = 32_768 * 12 * 30 * 24;
        kani::assume(-end <= passed && passed < end);
        let Span {
            hours,
            days,
            months,
            years,
        } = GameHours(passed).into();
        let all_months = i64::from(years) * 12 + i64::from(months);
        let all_days = all_months * 30 + i64::from(days);
        assert!(all_days * 24 + i64::from(hours) == passed);
        kani::cover!(
            passed == end - 1 && years == i16::MAX,
            "the last hour of the last year"
        );
        kani::cover!(passed == -end && years == i16::MIN, "as long before");
        kani::cover!(
            passed > 0 && hours == 0 && days == 0 && months == 0,
            "a new year"
        );
    }

    #[kani::proof]
    fn dates_begin_with_the_epoch() {
        let now = UnixTime(kani::any());
        match Date::at(now) {
            Ok(date) => assert!(now >= EPOCH && date.hours.0 >= 0 && date.next() > date),
            Err(before) => assert!(now < EPOCH && before.0 == now),
        }
        kani::cover!(now == EPOCH, "the first second");
        kani::cover!(now.0 == EPOCH.0 - 1, "the second before it");
        kani::cover!(now.0 == i64::MIN, "the first time");
        kani::cover!(now.0 == i64::MAX, "the last time");
    }

    /// So the date to which the server goes on by the hour is the one that it has after a start.
    #[kani::proof]
    fn an_hour_later_is_the_next_date() {
        let now = UnixTime(kani::any());
        let hour = i64::from(SECONDS_IN_AN_HOUR);
        kani::assume(now >= EPOCH && now.0 <= i64::MAX - hour);
        let later = UnixTime(now.0 + hour);
        let next = Date::at(now).map(Date::next);
        assert!(next.is_ok() && next == Date::at(later));
        kani::cover!(now == EPOCH, "the first second");
        kani::cover!(
            now.0 == EPOCH.0 + hour - 1,
            "the last second of the first hour"
        );
    }
}
