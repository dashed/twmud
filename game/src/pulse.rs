//! The pulse of the game, four times in a second, and what is done in each: `game_loop` in main.c.
//!
//! [`Heart::advance`] hands out one [`Event`] after the other. The game does what the event asks
//! for, all of it, and then asks for the next. While it does so it may ask for timers and take
//! them back. The order is always the same ([`PULSE`]):
//!
//! 1. The players: new connections, what was typed, one command of each player, and then what
//!    each of them reads. What happens later in the pulse they read in the next one.
//! 2. The pulse is counted. Every 300th begins an hour of the game (`crate::calendar::hour`).
//! 3. The world: what is due at this pulse of the hour, and the [timers](timers) in the middle of
//!    it.
//!
//! There are three kinds of time here, and each has a type. A [`Tick`] is a pulse of this run of the
//! server, and never comes twice. A [`PulseOfTheHour`], from 0 to 299, does: it is what the C++
//! server counts, and says what is due. [`UnixTime`] is the clock of the machine, which somebody
//! can set back.
//!
//! A server that starts takes the date from the clock ([`Date::at`](crate::calendar::Date::at)),
//! and begins as far in the hour as the clock is. From there on the pulses alone count, four for
//! each second. So as long as none is late, each hour begins when a restart would find it.

use std::num::NonZeroU32;

use crate::calendar::UnixTime;

pub mod recording;
pub mod timers;

use timers::{Due, Timer, Timers};

/// A pulse, counted from the start of the hour in which the server started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tick(pub u64);

/// How many pulses a round of a fight has: `PULSE_VIOLENCE`. What somebody does often costs them one or
/// two.
pub const ROUND: u32 = 12;

const PULSES_IN_A_SECOND: u64 = 4;

/// How many pulses an hour of the game has: 75 seconds of 4 pulses.
pub const PULSES_IN_AN_HOUR: u16 = 300;

/// A pulse of the hour, from 0 to 299.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PulseOfTheHour(u16);

impl PulseOfTheHour {
    pub fn number(self) -> u16 {
        self.0
    }

    /// Whether something is due that comes every so many pulses. It is counted from the start of
    /// the hour, so what comes every 11th pulse also comes 3 pulses after the 297th.
    fn is_every(self, pulses: u16) -> bool {
        self.0.is_multiple_of(pulses)
    }
}

impl Tick {
    /// That of a server which starts at this time, before its first pulse.
    fn at(start: UnixTime) -> Tick {
        Tick(u64::from(start.into_the_hour()) * PULSES_IN_A_SECOND)
    }

    pub fn of_the_hour(self) -> PulseOfTheHour {
        PulseOfTheHour((self.0 % u64::from(PULSES_IN_AN_HOUR)) as u16)
    }

    /// The pulse in which something is due that was asked for so many pulses ahead. See
    /// [`Heart::in_pulses`].
    fn ahead(self, pulses: i32) -> Tick {
        Tick(self.0 + u64::from(ahead(pulses)))
    }
}

/// How many pulses it really takes: from 1 to 299.
fn ahead(pulses: i32) -> u16 {
    match hours(pulses) {
        (_, 0) => PULSES_IN_AN_HOUR - 1,
        (_, less @ ..0) => PULSES_IN_AN_HOUR - less.unsigned_abs(),
        (_, more) => more.unsigned_abs(),
    }
}

/// How many whole hours these pulses are, and what is left. Both have the sign of the pulses.
fn hours(pulses: i32) -> (i32, i16) {
    let hour = i32::from(PULSES_IN_AN_HOUR);
    let hours = pulses / hour;
    (hours, (pulses - hours * hour) as i16)
}

/// A part of a pulse, for all players or for the whole world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    /// Somebody new is let in, one in a pulse, and those whose connection is gone leave.
    Connections,
    /// What the players typed is taken in.
    Input,
    /// Each player who may has one line carried out, the newest connection first.
    Commands,
    /// Each player is sent the text for them.
    Output,
    /// Each client that shows a map and health is sent what has changed (GMCP).
    Changes,
    /// Each player who has read something new gets a prompt.
    Prompts,
    /// An hour begins: `crate::calendar::hour::Calendar::advance`, until it is over.
    Hour,
    /// Hit points, mana and movement come back: `give_regens`.
    Regeneration,
    /// Monsters that wait before they fight on wait one pulse less.
    MonstersRecover,
    /// Lightning may strike whoever is outdoors in a storm: `beware_lightning`.
    Lightning,
    /// Monsters do what they do by themselves: `check_mobile_activity`.
    Monsters,
    /// Zones that are due get their monsters and items back: `zone_update`.
    Zones,
    /// Life runs out of those from whom it is drained: `drain_life_pulse`.
    DrainedLife,
    /// Programs of items that run at random: `oprog_random_trigger`.
    ItemPrograms,
    /// The same for rooms: `rprog_random_trigger`.
    RoomPrograms,
    /// All who fight strike: `perform_violence`.
    Fights,
    /// `auction_update`.
    Auction,
    /// `vote_update`.
    Vote,
}

/// What the game has to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event<T> {
    Phase(Phase),
    /// Something that was asked for is due. It was waiting until now, and waits no more.
    Timer {
        due: Due,
        what: T,
    },
}

/// A step of a pulse.
enum Step {
    /// In each pulse.
    Always(Phase),
    /// The pulse is counted.
    Count,
    /// At each pulse of the hour that is a multiple of this one.
    Every(u16, Phase),
    /// All timers that are due, one after the other.
    Timers,
}

/// All that a pulse consists of, in the order in which it is done.
const PULSE: [Step; 20] = [
    Step::Always(Phase::Connections),
    Step::Always(Phase::Input),
    Step::Always(Phase::Commands),
    Step::Always(Phase::Output),
    Step::Always(Phase::Changes),
    Step::Always(Phase::Prompts),
    Step::Count,
    Step::Every(PULSES_IN_AN_HOUR, Phase::Hour),
    Step::Every(PULSES_IN_AN_HOUR, Phase::Regeneration),
    Step::Always(Phase::MonstersRecover),
    Step::Every(25, Phase::Lightning),
    Step::Timers,
    Step::Every(10, Phase::Monsters),
    Step::Every(300, Phase::Zones),
    Step::Every(11, Phase::DrainedLife),
    Step::Every(10, Phase::ItemPrograms),
    Step::Every(10, Phase::RoomPrograms),
    Step::Every(12, Phase::Fights),
    Step::Every(80, Phase::Auction),
    Step::Every(80, Phase::Vote),
];

/// What keeps the game going. It alone counts the pulses, and it alone has the timers: `T` is what
/// a timer is for, such as an effect on a character.
#[derive(Debug)]
pub struct Heart<T> {
    started: UnixTime,
    tick: Tick,
    /// When this pulse began.
    now: UnixTime,
    /// How many steps of this pulse are done.
    done: usize,
    has_begun: bool,
    timers: Timers<T>,
}

impl<T> Heart<T> {
    /// That of a server that starts at this time. It waits for its first pulse.
    pub fn start(now: UnixTime) -> Heart<T> {
        Heart {
            started: now,
            tick: Tick::at(now),
            now,
            done: PULSE.len(),
            has_begun: false,
            timers: Timers::new(),
        }
    }

    /// The next pulse begins at this time, which may be before the last one if somebody has set
    /// the clock back. Does nothing if the previous pulse is not over.
    pub fn begin(&mut self, now: UnixTime) {
        debug_assert!(self.is_over(), "a pulse begins before the last one is over");
        if !self.is_over() {
            return;
        }
        self.now = now;
        self.done = 0;
        self.has_begun = true;
    }

    /// Whether the first pulse has begun. Before that the server brings what belongs into the world.
    pub fn has_begun(&self) -> bool {
        self.has_begun
    }

    /// Whether all is done in this pulse. The next one may begin.
    pub fn is_over(&self) -> bool {
        self.done == PULSE.len()
    }

    /// The next thing to do in this pulse, or `None` when it is over. For the loop of a game it is
    /// [`Heart::next`], which gives everything that has begun meanwhile its timer.
    ///
    /// `is_there` says whether what a timer is for is still in the game. If not, the timer is
    /// forgotten when it is due, and the game does not hear of it.
    pub fn advance(&mut self, is_there: impl Fn(&T) -> bool) -> Option<Event<T>> {
        loop {
            let step = PULSE.get(self.done)?;
            if let Step::Timers = step
                && let Some((due, what)) = self.timers.next(self.tick, self.now, &is_there)
            {
                return Some(Event::Timer { due, what });
            }
            self.done += 1;
            match *step {
                Step::Count => self.tick.0 += 1,
                Step::Always(phase) => return Some(Event::Phase(phase)),
                Step::Every(pulses, phase) if self.tick.of_the_hour().is_every(pulses) => {
                    return Some(Event::Phase(phase));
                }
                Step::Every(..) | Step::Timers => {}
            }
        }
    }

    /// The pulse that it is. What the players do still belongs to the last one.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    /// When the server started, even if its clock has gone back since.
    pub fn started(&self) -> UnixTime {
        self.started
    }

    /// When this pulse began.
    pub fn now(&self) -> UnixTime {
        self.now
    }

    /// Ask for a timer that goes off so many pulses from now: `event_queue_pulse`, for the pulse
    /// of the hour that `next_pulse` gives.
    ///
    /// Whatever begins in the world is noted there, and comes here by itself: [`Heart::next`].
    ///
    /// None waits for an hour or more. The C++ server keeps only the pulse of the hour, so what is
    /// asked for 301 pulses ahead comes in 1. What is asked for this very pulse, 0 or 300 ahead,
    /// comes just before it is that pulse again, in 299.
    pub fn in_pulses(&mut self, pulses: i32, what: T) -> Timer {
        self.timers.ask(Due::Pulse(self.tick.ahead(pulses)), what)
    }

    /// Ask for a timer that goes off when the clock is so many seconds further than it was when
    /// this pulse began: `event_queue_real`. If somebody sets the clock, it comes sooner or later.
    pub fn in_seconds(&mut self, seconds: NonZeroU32, what: T) -> Timer {
        self.when_it_is(i64::from(seconds.get()), what)
    }

    /// The same for so many minutes.
    pub fn in_minutes(&mut self, minutes: NonZeroU32, what: T) -> Timer {
        self.when_it_is(60 * i64::from(minutes.get()), what)
    }

    fn when_it_is(&mut self, seconds: i64, what: T) -> Timer {
        let due = UnixTime(self.now.0.saturating_add(seconds));
        self.timers.ask(Due::Time(due), what)
    }

    /// Take a timer back, and with it what it was for: `event_cancel`. If it has gone off, or was
    /// taken back before, there is nothing to take back.
    pub fn cancel(&mut self, timer: Timer) -> Option<T> {
        self.timers.cancel(timer)
    }

    /// What timers are for has another name now, as an effect has that went along into another body.
    /// They go off when they would have.
    pub fn rename(&mut self, name: impl FnMut(&mut T)) {
        self.timers.rename(name);
    }

    /// The timers that wait.
    pub fn timers(&self) -> &Timers<T> {
        &self.timers
    }
}

/// How far ahead a timer is, for every pulse of the hour and every number of 32 bits that somebody
/// could ask for.
#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::calendar::{EPOCH, GameHours};

    /// Of the hour in which a server starts, those pulses are over that the clock has gone since the date
    /// changed, so the next hour begins when it changes again: at every time since the calendar began. That
    /// a restart at any pulse then finds the date that was is proved in spec/calendar.spock.
    fn ends_with_the_date(rule: impl Fn(UnixTime) -> Tick) {
        let now = UnixTime(kani::any());
        kani::assume(now >= EPOCH);
        kani::cover!(now == EPOCH, "as an hour begins");
        kani::cover!(now.0 == EPOCH.0 + 74, "in its last second");
        kani::cover!(now.0 == i64::MAX, "the last time that there is");
        let Tick(over) = rule(now);
        assert!(over < u64::from(PULSES_IN_AN_HOUR) && over % PULSES_IN_A_SECOND == 0);
        let since = (over / PULSES_IN_A_SECOND) as i64;
        assert!(GameHours::between(EPOCH, now).0 * 75 + since == now.0 - EPOCH.0);
    }

    #[kani::proof]
    fn the_first_hour_ends_with_the_date() {
        ends_with_the_date(Tick::at);
    }

    /// The C++ server before patch 0318: a whole hour from each start.
    #[kani::proof]
    #[kani::should_panic]
    fn a_whole_hour_from_the_start_is_noticed() {
        ends_with_the_date(|_| Tick(0));
    }

    /// The comparison with main.c covers every pulse of two hours. At
    /// any later tick every periodic step still uses the hour's count.
    fn hour_for_each_step(forget_reset: bool) {
        let now: u64 = kani::any();
        let index: usize = kani::any();
        kani::assume(index < PULSE.len());
        let Step::Every(period, _) = PULSE[index] else {
            return;
        };
        assert!(period > 0);
        let at = Tick(now).of_the_hour();
        let within = (now % 300) as u16;
        assert!(at.number() == within);
        kani::cover!(period == 11 && now == 300, "poison at the next hour");
        kani::cover!(period == 80 && now == u64::MAX, "the last tick");
        let due = if forget_reset && now == 300 {
            300_u16.is_multiple_of(period)
        } else {
            at.is_every(period)
        };
        assert!(due == within.is_multiple_of(period));
    }

    #[kani::proof]
    fn each_period_starts_again_with_the_hour() {
        hour_for_each_step(false);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn counting_through_the_first_hour_is_noticed() {
        hour_for_each_step(true);
    }

    /// There is only one way to do this right.
    #[kani::proof]
    fn an_hour_is_300_pulses() {
        let pulses: i32 = kani::any();
        let (hours, left) = hours(pulses);
        assert!(i64::from(hours) * 300 + i64::from(left) == i64::from(pulses));
        assert!(if pulses < 0 {
            -300 < left && left <= 0
        } else {
            0 <= left && left < 300
        });
        kani::cover!(pulses == i32::MIN, "the lowest number");
        kani::cover!(pulses == i32::MAX, "the highest number");
        kani::cover!(
            pulses < -300 && left == -299,
            "as much left as can be, below 0"
        );
    }

    /// It is never due in this pulse or in an hour or later, and it is due at the pulse of the hour
    /// that the C++ server works out: `event_queue_pulse(next_pulse(pulses))` in events.c. After
    /// the proof above, the pulses within an hour are all that matters.
    fn is_ahead(rule: impl Fn(i32) -> u16) {
        let (pulse, pulses): (u16, i16) = (kani::any(), kani::any());
        kani::assume(pulse < 300 && -300 < pulses && pulses < 300);
        kani::cover!(pulses == 1, "the next pulse");
        kani::cover!(pulses == 0 && pulse == 0, "this one, as an hour begins");
        kani::cover!(pulses == -299, "nearly an hour ago");
        kani::cover!(pulse > 1 && pulses == 299, "in the next hour");

        let ahead = rule(pulses.into());
        assert!(0 < ahead && ahead < 300);
        // next_pulse adds hours until it is not below 0.
        let next = (pulse + (pulses + 300) as u16) % 300;
        let when = if next == pulse {
            (pulse + 299) % 300
        } else {
            next
        };
        assert!((pulse + ahead) % 300 == when);
    }

    #[kani::proof]
    fn a_timer_is_less_than_an_hour_ahead() {
        is_ahead(ahead);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn one_for_this_pulse_is_noticed() {
        is_ahead(|pulses| pulses.rem_euclid(300) as u16);
    }
}
