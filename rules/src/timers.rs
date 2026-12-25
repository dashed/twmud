//! What waits for its time, and goes off once.
//!
//! A timer waits for a pulse of the game or for a time of the clock. It goes off, or is taken
//! back, or is forgotten because what it was for is gone; and then it is not there any more. What
//! is to happen again is asked for again.
//!
//! In a pulse the timers of that pulse come first, and then those whose time has come, the oldest
//! time before the others. **Of two that are due together, the one that was asked for last comes
//! first.**

use crate::table::{Entry, Key, Table};

/// When a timer goes off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// In this pulse, counted since the server started.
    Pulse(u64),
    /// In the first pulse that begins at this second of the clock or later.
    Time(i64),
}

/// One request for a timer. There is never another one like it: to take back one that has gone
/// off does nothing, whatever was asked for since. Only [`Timers`] makes one.
///
/// ```compile_fail,E0451
/// use rules::timers::{Due, Timer};
/// let one = Timer { due: Due::Pulse(1), number: 0 };
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    due: Due,
    /// How many were asked for before.
    number: u64,
}

impl Timer {
    pub fn due(self) -> Due {
        self.due
    }
}

/// So many requests can be due together.
const NUMBERS: Key = 1 << 64;

/// Whatever is due first has the highest key, and of what is due together the newest. So the next
/// one is at the end of its table, where it is taken out without moving the others.
fn key(due: u64, number: u64) -> Key {
    (u64::MAX - due) as Key * NUMBERS + number as Key
}

/// The other way round.
fn parts(key: Key) -> (u64, u64) {
    (u64::MAX - (key / NUMBERS) as u64, (key % NUMBERS) as u64)
}

/// The seconds of the clock from the lowest number that there is.
fn seconds(time: i64) -> u64 {
    (time as i128 - i64::MIN as i128) as u64
}

fn time(seconds: u64) -> i64 {
    (seconds as i128 + i64::MIN as i128) as i64
}

/// All timers of a game.
///
/// ```
/// use rules::timers::{Due, Timers};
/// let mut timers = Timers::new();
/// let rain = timers.ask(Due::Pulse(3), "rain");
/// let _ = timers.ask(Due::Pulse(3), "sun");
/// let _ = timers.ask(Due::Pulse(2), "a ghost");
/// let is_there = |what: &&str| *what != "a ghost";
/// assert_eq!(timers.next(2, 0, is_there), None);
/// let (_, what) = timers.next(3, 0, is_there).unwrap();
/// assert_eq!(what, "sun");
/// assert_eq!(timers.cancel(rain), Some("rain"));
/// assert_eq!(timers.cancel(rain), None);
/// ```
///
/// Nobody can copy them, or a timer would go off in both:
///
/// ```compile_fail,E0308
/// # use rules::timers::Timers;
/// fn both(timers: &Timers<u8>) -> Timers<u8> {
///     timers.clone()
/// }
/// ```
#[derive(Debug)]
pub struct Timers<T> {
    pulses: Table<T>,
    times: Table<T>,
    /// How many were ever asked for.
    asked: u64,
}

impl<T> Timers<T> {
    pub const fn new() -> Timers<T> {
        Timers {
            pulses: Table::new(),
            times: Table::new(),
            asked: 0,
        }
    }

    /// Asks for a timer. It waits until it is due, also if that is long ago.
    ///
    /// # Panics
    ///
    /// At the request number 2^64, which nobody lives to see.
    pub fn ask(&mut self, due: Due, what: T) -> Timer {
        let number = self.asked;
        self.asked += 1;
        match due {
            Due::Pulse(pulse) => self.pulses.insert(key(pulse, number), what),
            Due::Time(time) => self.times.insert(key(seconds(time), number), what),
        };
        Timer { due, number }
    }

    /// Takes one back, and gives what it was for if it was still waiting.
    pub fn cancel(&mut self, timer: Timer) -> Option<T> {
        match timer.due {
            Due::Pulse(pulse) => self.pulses.remove(key(pulse, timer.number)),
            Due::Time(time) => self.times.remove(key(seconds(time), timer.number)),
        }
    }

    /// The next one that goes off in this pulse, which began at this time. It waits no more. Those
    /// for what is no longer there are forgotten on the way.
    pub fn next(
        &mut self,
        pulse: u64,
        now: i64,
        is_there: impl Fn(&T) -> bool,
    ) -> Option<(Timer, T)> {
        while let Some((timer, what)) = self.first(pulse, now) {
            if is_there(&what) {
                return Some((timer, what));
            }
        }
        None
    }

    fn first(&mut self, pulse: u64, now: i64) -> Option<(Timer, T)> {
        if let Some((due, number, what)) = first(&mut self.pulses, pulse) {
            let due = Due::Pulse(due);
            return Some((Timer { due, number }, what));
        }
        match first(&mut self.times, seconds(now)) {
            Some((due, number, what)) => {
                let due = Due::Time(time(due));
                Some((Timer { due, number }, what))
            }
            None => None,
        }
    }

    /// What this one is for, if it still waits.
    pub fn get_mut(&mut self, timer: Timer) -> Option<&mut T> {
        match timer.due {
            Due::Pulse(pulse) => self.pulses.get_mut(key(pulse, timer.number)),
            Due::Time(time) => self.times.get_mut(key(seconds(time), timer.number)),
        }
    }

    /// The one that so many go off before, if nothing else happens: those for a pulse are first,
    /// and then those for a time.
    pub fn at(&self, place: usize) -> Option<(Timer, &T)> {
        if let Some(entry) = last(&self.pulses, place) {
            let (due, number) = parts(entry.key);
            let due = Due::Pulse(due);
            return Some((Timer { due, number }, &entry.value));
        }
        match last(&self.times, place - self.pulses.len()) {
            Some(entry) => {
                let (due, number) = parts(entry.key);
                let due = Due::Time(time(due));
                Some((Timer { due, number }, &entry.value))
            }
            None => None,
        }
    }

    pub fn len(&self) -> usize {
        self.pulses.len() + self.times.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pulses.is_empty() && self.times.is_empty()
    }
}

/// The entry that has so many after it.
fn last<T>(waiting: &Table<T>, after: usize) -> Option<&Entry<T>> {
    if after < waiting.len() {
        waiting.at(waiting.len() - 1 - after)
    } else {
        None
    }
}

/// Takes out the first of those that are due by now.
fn first<T>(waiting: &mut Table<T>, now: u64) -> Option<(u64, u64, T)> {
    match last(waiting, 0) {
        Some(entry) => {
            let (due, number) = parts(entry.key);
            if due > now {
                return None;
            }
            match waiting.remove(key(due, number)) {
                Some(what) => Some((due, number, what)),
                None => None,
            }
        }
        None => None,
    }
}

impl<T> Default for Timers<T> {
    fn default() -> Timers<T> {
        Timers::new()
    }
}
