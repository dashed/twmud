//! When a zone is due, and what then becomes of it. This is all of `spec/zones.spock` that is about
//! a single zone, and it is plain enough to be proved as it is.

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
    /// It has a timer, or sleeps, or is never reset by itself: `ZO_DEAD`.
    Rests,
}

/// What becomes of a zone that is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Due {
    Reset,
    Sweep,
    Later,
}

impl State {
    /// As the server starts.
    pub fn first(rules: Rules) -> State {
        if rules.can_be_swept {
            State::Rests
        } else {
            State::after_reset(rules)
        }
    }

    pub fn after_reset(rules: Rules) -> State {
        if rules.mode == 0 {
            State::Rests
        } else {
            State::Grows(0)
        }
    }

    /// An hour later. Whether it is due now, and needs a timer.
    pub fn after_an_hour(self, rules: Rules) -> (State, bool) {
        match self {
            State::Grows(age) if rules.mode != 0 => {
                if age > rules.lifespan {
                    (State::Rests, true)
                } else {
                    (State::Grows(age.saturating_add(1)), false)
                }
            }
            state => (state, false),
        }
    }

    /// Its timer has gone off. `asleep` is whether it has been swept.
    pub fn when_due(rules: Rules, asleep: bool, empty: bool, has_void: bool) -> Due {
        if empty && rules.can_be_swept && !asleep && has_void {
            Due::Sweep
        } else if empty || rules.mode == 2 {
            Due::Reset
        } else {
            Due::Later
        }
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
            assert!(next == State::Rests);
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
            assert!(due == Due::Reset);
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
