//! What waits for its time: effects that count down, corpses that decay, rooms that move people
//! on, a shutdown. The queues of events.c.
//!
//! A timer waits for a pulse or for a time of the clock. It goes off once, or is taken back, and
//! is then forgotten. What is to happen again is asked for again.
//!
//! In a pulse the timers of that pulse come first, and then those whose time has come, the oldest
//! time before the others. **Of two that are due together, the one that was asked for last comes
//! first**: players see that in the order of what they read, so it is as in the C++ server.
//!
//! `spec/timers.spock` proves for any number of timers that each goes off at most once, that none
//! does after it was taken back or when what it was for is gone, and that all others do when they
//! are due.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::Tick;
use crate::calendar::UnixTime;

/// When a timer goes off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Due {
    Pulse(Tick),
    /// In the first pulse that begins at this time or later.
    Time(UnixTime),
}

/// One request for a timer. There is never another one like it: to take back one that has gone
/// off does nothing, whatever was asked for since.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Timer {
    due: Due,
    number: u64,
}

impl Timer {
    pub fn due(self) -> Due {
        self.due
    }
}

/// Those that wait, by when they are due, and then from the newest to the oldest.
type Queue<D, T> = BTreeMap<(D, Reverse<u64>), T>;

/// All timers of a game. [`super::Heart`] has them.
#[derive(Clone, Debug)]
pub struct Timers<T> {
    pulses: Queue<Tick, T>,
    times: Queue<UnixTime, T>,
    /// How many were ever asked for.
    asked: u64,
}

impl<T> Timers<T> {
    pub(super) fn new() -> Timers<T> {
        Timers {
            pulses: Queue::new(),
            times: Queue::new(),
            asked: 0,
        }
    }

    pub(super) fn ask(&mut self, due: Due, what: T) -> Timer {
        let number = self.asked;
        self.asked += 1;
        match due {
            Due::Pulse(tick) => self.pulses.insert((tick, Reverse(number)), what),
            Due::Time(time) => self.times.insert((time, Reverse(number)), what),
        };
        Timer { due, number }
    }

    pub(super) fn cancel(&mut self, Timer { due, number }: Timer) -> Option<T> {
        match due {
            Due::Pulse(tick) => self.pulses.remove(&(tick, Reverse(number))),
            Due::Time(time) => self.times.remove(&(time, Reverse(number))),
        }
    }

    pub(super) fn rename(&mut self, name: impl FnMut(&mut T)) {
        let all = self.pulses.values_mut().chain(self.times.values_mut());
        all.for_each(name);
    }

    /// The next one that goes off in this pulse. It waits no more. Those for what is no longer
    /// there are forgotten on the way.
    pub(super) fn next(
        &mut self,
        tick: Tick,
        now: UnixTime,
        is_there: impl Fn(&T) -> bool,
    ) -> Option<(Due, T)> {
        loop {
            let pulse = first(&mut self.pulses, tick).map(|(tick, what)| (Due::Pulse(tick), what));
            let next = pulse.or_else(|| {
                first(&mut self.times, now).map(|(time, what)| (Due::Time(time), what))
            })?;
            if is_there(&next.1) {
                return Some(next);
            }
        }
    }

    /// Those that wait, in the order in which they go off if nothing else happens: first those for
    /// a pulse, and then those for a time.
    pub fn waiting(&self) -> impl Iterator<Item = (Timer, &T)> {
        let timer = |due, number| Timer { due, number };
        let pulses = self.pulses.iter();
        let pulses = pulses.map(move |((tick, number), what)| {
            let due = Due::Pulse(*tick);
            (timer(due, number.0), what)
        });
        let times = self.times.iter();
        let times = times.map(move |((time, number), what)| {
            let due = Due::Time(*time);
            (timer(due, number.0), what)
        });
        pulses.chain(times)
    }

    /// How many wait, with those for what is no longer there. Of these, one for a pulse is
    /// forgotten within an hour.
    pub fn len(&self) -> usize {
        self.pulses.len() + self.times.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn first<D: Ord + Copy, T>(queue: &mut Queue<D, T>, now: D) -> Option<(D, T)> {
    let first = queue.first_entry()?;
    let (due, _) = *first.key();
    (due <= now).then(|| (due, first.remove()))
}
