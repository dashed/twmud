//! What the whole server has read and written, and who plays and fights now.
//! The counters count bytes actually transferred as in comm.c. Echo control
//! and GMCP send their own replies outside write_to_descriptor.

use std::num::NonZeroU32;

use crate::calendar::UnixTime;
use crate::commands::{begins, first_that_counts, number};
use crate::session::Sessions;
use crate::world::live::World;

#[derive(Default)]
pub struct Stats {
    input: u64,
    output: u64,
    collector: Collector,
}

/// Linux still starts a timer for a positive interval. Its alarm logs a message.
/// Nothing is sampled. A negative interval leaves the collector marked as running
/// even though setitimer rejects it.
#[derive(Default)]
enum Collector {
    #[default]
    Stopped,
    NoAlarm,
    Running {
        last: UnixTime,
        every: NonZeroU32,
    },
}

impl Collector {
    fn start(now: UnixTime, interval: i32) -> Self {
        let seconds = if interval == 0 { 300 } else { interval };
        match u32::try_from(seconds).ok().and_then(NonZeroU32::new) {
            Some(every) => Self::Running { last: now, every },
            None => Self::NoAlarm,
        }
    }

    fn running(&self) -> bool {
        !matches!(self, Self::Stopped)
    }

    /// Keep the cadence. Multiple alarms during a single pause become one notice.
    fn alarm(&mut self, now: UnixTime) -> bool {
        let Self::Running { last, every } = self else {
            return false;
        };
        let elapsed = now.0.saturating_sub(last.0);
        let interval = i64::from(every.get());
        if elapsed < interval {
            return false;
        }
        last.0 = now.0 - elapsed % interval;
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    Show,
    Tell(&'static str),
    Start,
    Stop,
    Reset,
}

impl Stats {
    /// All input before any protocol bytes have been taken out.
    pub fn received(&mut self, bytes: usize) {
        self.input = self.input.saturating_add(bytes as u64);
    }

    /// The text the client has taken, including any part of a prompt.
    pub fn sent(&mut self, bytes: usize) {
        self.output = self.output.saturating_add(bytes as u64);
    }

    /// The shorter names common to stop and start always mean stop.
    /// On Linux start opens the file and marks the collector as running.
    /// The server there installs no periodic writer for any frequency.
    pub fn request(&mut self, argument: &[u8], now: UnixTime) -> Work {
        let (word, rest) = first_that_counts(argument);
        if word.is_empty() {
            Work::Show
        } else if begins(&word, "stop") {
            if std::mem::take(&mut self.collector).running() {
                Work::Stop
            } else {
                Work::Tell("Collector is already stopped\n\r")
            }
        } else if begins(&word, "start") {
            if self.collector.running() {
                Work::Tell("Collector is already running.\n\r")
            } else {
                let (seconds, _) = first_that_counts(rest);
                self.collector = Collector::start(now, number(&seconds).unwrap_or_default());
                Work::Start
            }
        } else if begins(&word, "reset") {
            if self.collector.running() {
                Work::Tell("You must stop the collector first.\n\r")
            } else {
                Work::Reset
            }
        } else {
            Work::Tell("Stats [stop|start [freq]|reset]\n\r")
        }
    }

    /// One pulse may report at most one alarm.
    pub fn alarm(&mut self, now: UnixTime, heard: bool) -> bool {
        // Always advance the collector, even when the host heard an alarm.
        self.collector.alarm(now) || heard
    }

    pub fn report(
        &self,
        world: &World,
        sessions: &Sessions,
        started: UnixTime,
        now: UnixTime,
    ) -> String {
        let elapsed = now.0.saturating_sub(started.0);
        let seconds = elapsed.max(1) as u64;
        let running = if self.collector.running() {
            "running"
        } else {
            "stopped"
        };
        format!(
            "Time up:    {}:{:02}\n\r\
             Input:      {:<8}  {}/second\n\r\
             Output:     {:<8}  {}/second\n\r\
             Connected:  {}\n\r\
             Combatants: {}\n\r\
             Collector:  {running}\n\r",
            elapsed / 3600,
            elapsed / 60 % 60,
            self.input,
            self.input / seconds,
            self.output,
            self.output / seconds,
            sessions.attendance().1,
            world.fights().count(),
        )
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(9)]
    fn alarms_only_when_due() {
        let start = UnixTime(i64::from(kani::any::<i32>()));
        let typed: i32 = kani::any();
        let mut clock = Collector::start(start, typed);
        assert!(clock.running());
        assert!(!clock.alarm(start));
        let seconds = if typed == 0 { 300 } else { i64::from(typed) };
        kani::cover!(typed == 0, "the default interval");
        kani::cover!(typed == i32::MAX, "the longest wait");
        kani::cover!(typed < 0, "a rejected timer");
        if seconds < 0 {
            assert!(!clock.alarm(UnixTime(i64::MAX)));
        } else {
            let at = start.0 + seconds;
            assert!(!clock.alarm(UnixTime(at - 1)));
            assert!(clock.alarm(UnixTime(at)));
            assert!(!clock.alarm(UnixTime(at)));
            assert!(clock.alarm(UnixTime(at + seconds)));
        }

        // Every start follows the old stop. An extra stop does nothing.
        let mut stats = Stats {
            collector: clock,
            ..Stats::default()
        };
        assert_eq!(stats.request(b"st", start), Work::Stop);
        assert!(stats.alarm(UnixTime(i64::MAX), true));
        assert!(!stats.alarm(UnixTime(i64::MAX), false));
        assert!(matches!(stats.request(b"s", start), Work::Tell(_)));
    }

    #[kani::proof]
    #[kani::unwind(9)]
    fn a_late_alarm_keeps_its_time() {
        let mut stats = Stats::default();
        let start = UnixTime(0);
        assert_eq!(stats.request(b"sta 4", start), Work::Start);
        let after = i64::from(kani::any::<u16>());
        let now = UnixTime(after);
        let heard: bool = kani::any();
        assert_eq!(stats.alarm(now, heard), heard || after >= 4);
        kani::cover!(heard && after < 4, "only the host heard an alarm");
        kani::cover!(heard && after == 4, "both heard one");
        kani::cover!(after == 11, "two beats pass before the pulse");
        assert!(!stats.alarm(now, false));
        assert!(matches!(stats.request(b"star", now), Work::Tell(_)));
        assert!(matches!(stats.request(b"r", now), Work::Tell(_)));
        let due = (after / 4 + 1) * 4;
        assert!(!stats.alarm(UnixTime(due - 1), false));
        assert!(stats.alarm(UnixTime(due), false));
        assert_eq!(stats.request(b"s", UnixTime(due)), Work::Stop);
        assert_eq!(stats.request(b"r", UnixTime(due)), Work::Reset);
    }
}
