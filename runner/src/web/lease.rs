//! One admitted game outlives a browser refresh. The next writer takes a
//! higher turn, even if the old response has not finished closing. Compare
//! and claim under the same lock as the command handoff.

use std::time::{Duration, Instant};

const GRACE: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub(super) struct Lease(State);

#[derive(Debug)]
enum State {
    Attached { turn: u64, accepted: u64 },
    Detached { turn: u64, since: Instant },
    Finished,
}

impl Lease {
    pub(super) fn new() -> Self {
        Self::writer(1)
    }

    fn writer(turn: u64) -> Self {
        Self(State::Attached { turn, accepted: 0 })
    }

    /// A reconnect can race the timeout check. Enforce the deadline here too.
    pub(super) fn attach(&mut self, turn: u64, now: Instant) -> bool {
        self.expire(now);
        let last = match self.0 {
            State::Attached { turn, .. } | State::Detached { turn, .. } => turn,
            State::Finished => return false,
        };
        if turn <= last {
            return false;
        }
        *self = Self::writer(turn);
        true
    }

    /// Late closes cannot detach a successor or extend a grace period.
    pub(super) fn detach(&mut self, turn: u64, now: Instant) {
        if self.owns(turn) {
            self.0 = State::Detached { turn, since: now };
        }
    }

    /// True for every terminal game, including one explicitly finished.
    pub(super) fn expire(&mut self, now: Instant) -> bool {
        if let State::Detached { since, .. } = self.0
            && now.saturating_duration_since(since) >= GRACE
        {
            self.finish();
        }
        matches!(self.0, State::Finished)
    }

    fn accepted(&self, turn: u64) -> Option<u64> {
        match self.0 {
            State::Attached {
                turn: owner,
                accepted,
            } if owner == turn => Some(accepted),
            _ => None,
        }
    }

    pub(super) fn owns(&self, turn: u64) -> bool {
        self.accepted(turn).is_some()
    }

    /// A missed or repeated ordinal leaves the next command available.
    pub(super) fn claim(&mut self, turn: u64, ordinal: u64) -> bool {
        if self.accepted(turn).and_then(|n| n.checked_add(1)) != Some(ordinal) {
            return false;
        }
        self.0 = State::Attached {
            turn,
            accepted: ordinal,
        };
        true
    }

    pub(super) fn finish(&mut self) {
        self.0 = State::Finished;
    }
}
