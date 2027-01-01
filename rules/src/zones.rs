//! Pure zone reset clock, sweep/wake transitions, and spawn-limit decisions (B7).
//!
//! Kept in `rules` so Lean proves multi-turn timer accounting, player protection, and spawn-limit
//! enforcement for arbitrary histories and counts.

/// What the file of a zone says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Rules {
    /// It gets older than so many hours.
    pub lifespan: i32,
    /// `reset_mode`. 0 is never, 2 is also while somebody plays there, and any other number is
    /// only while nobody does.
    pub mode: i32,
    pub can_be_swept: bool,
}

/// The clock state of one zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum State {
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
pub enum Due {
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

    /// Immediately after a reset completes.
    pub fn after_reset(rules: Rules) -> State {
        if rules.mode == 0 {
            State::Never
        } else {
            State::Grows(0)
        }
    }

    /// An hour later. Returns the next state and whether a new timer must be posted.
    pub fn after_an_hour(self, rules: Rules) -> (State, bool) {
        match self {
            State::Grows(age) => {
                if rules.mode != 0 {
                    if age > rules.lifespan {
                        (State::Waits, true)
                    } else {
                        (State::Grows(age.saturating_add(1)), false)
                    }
                } else {
                    (State::Grows(age), false)
                }
            }
            State::Waits => (State::Waits, false),
            State::Sleeps => (State::Sleeps, false),
            State::Never => (State::Never, false),
        }
    }

    pub fn age(self) -> Option<i32> {
        match self {
            State::Grows(age) => Some(age),
            State::Waits | State::Sleeps | State::Never => None,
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

/// Whether one more monster comes, when there are `count` of its kind.
pub fn is_monster_wanted(limit: i32, count: i32) -> bool {
    count < limit
}

/// Whether `limit` marks a once-per-boot / unique item (`UNIQUE_LOAD` or `ONCE_PER_REBOOT`).
pub fn is_unique(limit: i32) -> bool {
    limit == 0 || limit == 1
}

/// Whether `limit` allows an unlimited number of items.
pub fn is_any_number(limit: i32) -> bool {
    limit == -1 || limit == -2
}

/// Pure item-limit decision (`UnderLimit` in `db.object.c`) given whether this is the initial boot
/// reset (`first`), whether the item kind is always decided strictly by count (`always_by_count`),
/// the item's `level`, and the percentage `roll` (in `0..100`).
pub fn item_wanted(
    limit: i32,
    count: i32,
    first: bool,
    always_by_count: bool,
    level: i32,
    roll: i32,
) -> bool {
    if first && is_unique(limit) {
        return true;
    }
    if always_by_count {
        return count < limit;
    }
    if is_any_number(limit) {
        return true;
    }
    let chance = if level < 100 {
        95
    } else if level < 120 {
        85
    } else {
        65
    };
    roll < chance && count <= limit
}
