//! When a zone is due, and what then becomes of it. This is all of `spec/zones.spock` that is about
//! a single zone, and it is plain enough to be proved as it is.

use super::ZoneNumber;
use crate::pulse::PULSES_IN_AN_HOUR;
use crate::random::Random;
use crate::world::live::World;

/// The timer of a zone that is due. Nobody else can make one:
///
/// ```compile_fail,E0423
/// use game::{world::number::ZoneNumber, zones::Waiting};
/// let mine = Waiting(ZoneNumber(1));
/// ```
///
/// and it is spent when the zone gets its turn, so a zone cannot have two for one timer:
///
/// ```compile_fail,E0382
/// use game::zones::Waiting;
/// fn twice(waiting: Waiting) -> [Waiting; 2] {
///     [waiting, waiting]
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Waiting(ZoneNumber);

impl Waiting {
    pub fn zone(&self) -> ZoneNumber {
        self.0
    }
}

/// The two places that can ask for a timer use the same queue.
pub(super) trait Queue {
    fn post(&mut self, pulses: i32, waiting: Waiting);
}

impl Queue for World {
    fn post(&mut self, pulses: i32, waiting: Waiting) {
        self.waits(pulses, waiting);
    }
}

/// What the file of a zone says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Rules {
    /// It gets older than so many hours.
    pub lifespan: i32,
    /// `reset_mode`. 0 is never, 2 is also while somebody plays there, and any other number is
    /// only while nobody does.
    pub mode: i32,
    pub can_be_swept: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum State {
    /// Its age in hours, since the last reset.
    Grows(i32),
    /// Its own turn has been requested. A god can still reset it before that turn.
    Waits,
    /// It wakes at the next visit.
    Sleeps,
    /// It does not reset itself.
    Never,
}

/// What becomes of a zone that is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub(super) enum Due {
    Reset(State),
    Sweep,
    Later,
}

impl State {
    /// As the server starts.
    pub fn first(rules: Rules) -> State {
        if rules.can_be_swept {
            State::Sleeps
        } else {
            State::after_reset(rules)
        }
    }

    pub fn after_reset(rules: Rules) -> State {
        if rules.mode == 0 {
            State::Never
        } else {
            State::Grows(0)
        }
    }

    /// An hour later. Whether it is due now, and needs a timer.
    fn after_an_hour(self, rules: Rules) -> (State, bool) {
        match self {
            State::Grows(age) if rules.mode != 0 => {
                if age > rules.lifespan {
                    (State::Waits, true)
                } else {
                    (State::Grows(age.saturating_add(1)), false)
                }
            }
            state => (state, false),
        }
    }

    pub fn age(self) -> Option<i32> {
        match self {
            State::Grows(age) => Some(age),
            State::Waits | State::Sleeps | State::Never => None,
        }
    }

    /// The server draws a pulse of the hour. Nobody else needs to remember to post it.
    pub fn hour(
        &mut self,
        zone: ZoneNumber,
        rules: Rules,
        random: &mut impl Random,
        queue: &mut impl Queue,
    ) {
        let (next, is_due) = self.after_an_hour(rules);
        *self = next;
        if is_due {
            queue.post(
                random.number(0, i32::from(PULSES_IN_AN_HOUR)),
                Waiting(zone),
            );
        }
    }

    /// A timer went off or a god asked for a sweep. A closing zone counts as asleep.
    pub fn when_due(rules: Rules, asleep: bool, empty: bool, has_void: bool) -> Due {
        if empty && rules.can_be_swept && !asleep && has_void {
            Due::Sweep
        } else if empty || rules.mode == 2 {
            Due::Reset(State::after_reset(rules))
        } else {
            Due::Later
        }
    }
}

impl Due {
    /// A reset by hand leaves earlier timers in place. If one must wait for a player,
    /// keep the new age. Asking for the current pulse makes the timer go off
    /// one pulse before it comes round again. See [`Heart::in_pulses`](crate::pulse::Heart::in_pulses).
    pub fn fire(self, waiting: Waiting, state: &mut State, queue: &mut impl Queue) -> Self {
        match self {
            Due::Reset(next) => *state = next,
            Due::Sweep => *state = State::Sleeps,
            Due::Later => queue.post(0, waiting),
        }
        self
    }

    /// A sweep by hand keeps all earlier timers, too.
    pub fn sweep(self, state: &mut State) -> bool {
        if self != Due::Sweep {
            return false;
        }
        *state = State::Sleeps;
        true
    }
}

/// For every age, every lifespan and every mode that a file can have.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// A zone does not come before its time, and not later, and a number of hours is never a mark for
    /// something else: it was 999 for a zone that rests.
    #[kani::proof]
    fn a_zone_grows_until_it_is_too_old() {
        let (rules, age): (Rules, i32) = (kani::any(), kani::any());
        kani::assume(rules.mode != 0 && age >= 0);
        let (next, is_due) = State::Grows(age).after_an_hour(rules);
        assert!(is_due == (age > rules.lifespan));
        if is_due {
            assert!(next == State::Waits);
        } else if age < i32::MAX {
            assert!(next == State::Grows(age + 1));
        }
        kani::cover!(age == 999 && !is_due, "999 hours, and not due");
        kani::cover!(rules.lifespan < 0 && is_due, "a life of less than nothing");
    }

    /// What rests does not get a second timer, and one that never comes by itself gets none.
    #[kani::proof]
    fn only_a_zone_that_grows_gets_a_timer() {
        let (rules, state): (Rules, State) = (kani::any(), kani::any());
        let (next, is_due) = state.after_an_hour(rules);
        if is_due {
            assert!(rules.mode != 0 && matches!(state, State::Grows(_)));
        }
        if !matches!(state, State::Grows(_)) {
            assert!(next == state);
        }
        kani::cover!(is_due, "due");
        kani::cover!(
            rules.mode == 0 && state == State::Grows(7),
            "never by itself"
        );
    }

    /// One projection of spec/zones.spock. A manual reset sets the age back but leaves timers
    /// alone. Until then a growing zone has none, and a waiting zone has exactly one.
    fn accounted(state: State, rules: Rules, timers: u128, by_hand: bool) -> bool {
        if rules.mode == 0 && timers != 0 {
            return false;
        }
        if !by_hand && timers != u128::from(state == State::Waits) {
            return false;
        }
        match state {
            State::Grows(age) => age >= 0 && rules.mode != 0,
            State::Waits => timers > 0,
            State::Sleeps => rules.can_be_swept,
            State::Never => rules.mode == 0,
        }
    }

    #[kani::proof]
    fn every_zone_starts_accounted_for() {
        let rules: Rules = kani::any();
        let state = State::first(rules);
        kani::cover!(state == State::Sleeps, "starts asleep");
        kani::cover!(state == State::Never, "never by itself");
        kani::cover!(state == State::Grows(0), "starts awake");
        assert!(accounted(state, rules, 0, false));
        assert!((state == State::Sleeps) == rules.can_be_swept);
        let ages = rules.mode != 0;
        assert_eq!(state.age(), (ages && !rules.can_be_swept).then_some(0));
        let fresh = State::after_reset(rules);
        assert_eq!(fresh.age(), ages.then_some(0));
        assert_eq!(fresh == State::Never, !ages);
    }

    struct Roll {
        pulse: i32,
        draws: u8,
    }

    impl Random for Roll {
        fn number(&mut self, from: i32, to: i32) -> i32 {
            assert!(from == 0 && to == 300);
            self.draws += 1;
            self.pulse
        }

        fn number_range(&mut self, _: i32, _: i32) -> i32 {
            panic!("the other generator")
        }
    }

    #[derive(Default)]
    struct Posted {
        zone: Option<ZoneNumber>,
        at: i32,
        count: u8,
    }

    impl Queue for Posted {
        fn post(&mut self, pulses: i32, waiting: Waiting) {
            self.zone = Some(waiting.zone());
            self.at = pulses;
            self.count += 1;
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq, kani::Arbitrary)]
    enum Turn {
        Hour,
        Fires,
        ByHand,
        Sweeps,
        Wakes,
    }

    /// The induction step takes any represented queue length. Widen it before adding a new
    /// request. Later delivery of a timer is the promise of the heart, checked separately.
    fn one_turn(change: impl FnOnce(Turn, &mut Posted)) {
        let zone = ZoneNumber(kani::any());
        let rules: Rules = kani::any();
        let before: State = kani::any();
        let mut state = before;
        let mut by_hand: bool = kani::any();
        let mut timers = kani::any::<usize>() as u128;
        kani::assume(accounted(state, rules, timers, by_hand));
        let turn: Turn = kani::any();
        let mut posted = Posted::default();
        let mut roll = Roll {
            pulse: kani::any_where(|p| (0..=300).contains(p)),
            draws: 0,
        };
        let mut expected = None;
        match turn {
            Turn::Hour => {
                if matches!(state, State::Grows(age) if age > rules.lifespan) {
                    expected = Some(roll.pulse);
                }
                state.hour(zone, rules, &mut roll, &mut posted);
            }
            Turn::Fires => {
                kani::assume(timers > 0);
                timers -= 1;
                let empty = kani::any();
                let asleep = kani::any();
                let has_void = kani::any();
                let ready = State::when_due(rules, asleep, empty, has_void);
                let due = ready.fire(Waiting(zone), &mut state, &mut posted);
                match due {
                    Due::Later => {
                        expected = Some(0);
                        assert!(state == before);
                    }
                    Due::Reset(_) => assert!(state == State::Grows(0)),
                    Due::Sweep => assert!(state == State::Sleeps),
                }
                assert!((due == Due::Later) == (!empty && rules.mode != 2));
            }
            Turn::Sweeps => {
                let (closed, empty, has_void) = (kani::any(), kani::any(), kani::any());
                let ready = State::when_due(rules, closed, empty, has_void);
                let swept = ready.sweep(&mut state);
                assert!(swept == (rules.can_be_swept && !closed && empty && has_void));
                if swept {
                    by_hand = true;
                    assert!(state == State::Sleeps);
                } else {
                    assert!(state == before);
                }
            }
            Turn::ByHand | Turn::Wakes => {
                kani::assume(turn == Turn::ByHand || state == State::Sleeps);
                by_hand |= turn == Turn::ByHand;
                state = State::after_reset(rules);
            }
        }

        kani::cover!(
            turn == Turn::Hour && posted.at == 300 && !by_hand,
            "last pulse"
        );
        kani::cover!(
            turn == Turn::Fires && expected.is_some() && !by_hand,
            "next hour"
        );
        kani::cover!(turn == Turn::Fires && state == State::Sleeps, "swept");
        kani::cover!(turn == Turn::Wakes && state == State::Grows(0), "visited");
        kani::cover!(
            turn == Turn::Sweeps && before == State::Waits && state == State::Sleeps,
            "swept with a timer"
        );
        kani::cover!(turn == Turn::ByHand && timers > 0, "timer still runs");
        kani::cover!(
            turn == Turn::Hour && timers > 0 && posted.count == 1,
            "two after a god"
        );
        kani::cover!(
            turn == Turn::Fires && expected.is_some() && state == State::Grows(1),
            "still ages after a god"
        );

        if !by_hand {
            change(turn, &mut posted);
        }
        timers += u128::from(posted.count);
        assert!(accounted(state, rules, timers, by_hand));
        assert!(roll.draws == u8::from(turn == Turn::Hour && expected.is_some()));
        assert!(posted.count == u8::from(expected.is_some()));
        if let Some(at) = expected {
            assert!(posted.zone == Some(zone) && posted.at == at);
        }
    }

    #[kani::proof]
    fn any_turn_keeps_the_zone_accounted_for() {
        one_turn(|_, _| {});
    }

    #[kani::proof]
    #[kani::should_panic]
    fn dropping_the_next_hour_is_noticed() {
        one_turn(|turn, posted| {
            if turn == Turn::Fires {
                posted.count = 0;
            }
        });
    }

    #[kani::proof]
    #[kani::should_panic]
    fn asking_twice_in_one_hour_is_noticed() {
        one_turn(|turn, posted| {
            if turn == Turn::Hour && posted.count == 1 {
                posted.count = 2;
            }
        });
    }

    /// Whoever plays in a zone is not swept away, and is there at a reset only where the file allows
    /// it. Where it does, and where nobody plays, a zone never waits; and it does not come back without
    /// being swept first, if it can be.
    #[kani::proof]
    fn players_are_left_alone() {
        use crate::world::number::{RoomNumber, ZoneNumber};

        let (rules, asleep, empty): (Rules, bool, bool) = (kani::any(), kani::any(), kani::any());
        let has_void = kani::any();
        let due = State::when_due(rules, asleep, empty, has_void);
        assert!((due == Due::Later) == (!empty && rules.mode != 2));
        assert!((due == Due::Sweep) == (empty && rules.can_be_swept && !asleep && has_void));
        if empty && !has_void {
            assert!(due == Due::Reset(State::after_reset(rules)));
        }
        kani::cover!(
            empty && rules.can_be_swept && !asleep && !has_void,
            "a reset instead"
        );
        kani::cover!(due == Due::Sweep, "swept");
        kani::cover!(due == Due::Sweep && rules.mode == 0, "only by hand");
        kani::cover!(due != Due::Sweep && empty && asleep, "already swept");
        kani::cover!(
            due != Due::Sweep && !empty && rules.can_be_swept,
            "somebody plays there"
        );
        kani::cover!(due == Due::Later, "waits");

        // The same rooms are selected for clearing and checked when a sweep ends.
        let room = kani::any();
        let here = kani::any();
        let zone = kani::any();
        let last = kani::any();
        let cleared = crate::world::live::sweep_clears(
            RoomNumber(room),
            ZoneNumber(here),
            ZoneNumber(zone),
            RoomNumber(last),
        );
        assert_eq!(cleared, room != 0 && here == zone && room <= last);
        kani::cover!(
            here == zone && room == 30 && last == 29 && !cleared,
            "beyond the boundary"
        );
        kani::cover!(here == zone && room == 0 && !cleared, "the Void stays");
        kani::cover!(cleared, "a room that must be empty");
    }
}
