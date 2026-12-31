//! What waits for its time: effects that count down, corpses that decay, rooms that move people
//! on, a shutdown. The queues of events.c.
//!
//! The rules are in [`rules::timers`]: when a timer goes off, which of two comes first, and that
//! none goes off twice, after it was taken back, or for what is gone. They are proved there for
//! any number of timers, by the names of `spec/timers.spock`. Here a pulse is a [`Tick`], and a
//! time of the clock a [`UnixTime`].

use rules::timers;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer(timers::Timer);

impl Timer {
    pub fn due(self) -> Due {
        match self.0.due() {
            timers::Due::Pulse(pulse) => Due::Pulse(Tick(pulse)),
            timers::Due::Time(time) => Due::Time(UnixTime(time)),
        }
    }
}

/// All timers of a game. [`super::Heart`] has them.
#[derive(Debug)]
pub struct Timers<T>(timers::Timers<T>);

impl<T> Timers<T> {
    pub(super) fn new() -> Timers<T> {
        Timers(timers::Timers::new())
    }

    pub(super) fn ask(&mut self, due: Due, what: T) -> Timer {
        let due = match due {
            Due::Pulse(Tick(pulse)) => timers::Due::Pulse(pulse),
            Due::Time(UnixTime(time)) => timers::Due::Time(time),
        };
        Timer(self.0.ask(due, what))
    }

    pub(super) fn cancel(&mut self, timer: Timer) -> Option<T> {
        self.0.cancel(timer.0)
    }

    pub(super) fn rename(&mut self, mut name: impl FnMut(&mut T)) {
        for place in 0..self.len() {
            if let Some((timer, _)) = self.0.at(place)
                && let Some(what) = self.0.get_mut(timer)
            {
                name(what);
            }
        }
    }

    /// The next one that goes off in this pulse. It waits no more. Those for what is no longer
    /// there are forgotten on the way.
    pub(super) fn next(
        &mut self,
        tick: Tick,
        now: UnixTime,
        is_there: impl Fn(&T) -> bool,
    ) -> Option<(Due, T)> {
        let (timer, what) = self.0.next(tick.0, now.0, is_there)?;
        Some((Timer(timer).due(), what))
    }

    /// Those that wait, in the order in which they go off if nothing else happens: first those for
    /// a pulse, and then those for a time.
    pub fn waiting(&self) -> impl Iterator<Item = (Timer, &T)> {
        let all = (0..self.len()).map_while(|place| self.0.at(place));
        all.map(|(timer, what)| (Timer(timer), what))
    }

    /// How many wait, with those for what is no longer there. Of these, one for a pulse is
    /// forgotten within an hour.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
