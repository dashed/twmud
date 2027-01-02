//! One admitted game outlives a browser refresh. The next writer takes a
//! higher turn, even if the old response has not finished closing. Compare
//! and claim under the same lock as the command handoff.

use std::time::Instant;

const GRACE_NANOS: u64 = 60 * 1_000_000_000;

#[derive(Debug)]
pub(super) struct Lease {
    origin: Option<Instant>,
    state: rules::web::Lease,
}

impl Lease {
    pub(super) fn new() -> Self {
        Self {
            origin: None,
            state: rules::web::Lease::new(),
        }
    }

    fn tick(&mut self, now: Instant) -> u64 {
        let origin = *self.origin.get_or_insert(now);
        u64::try_from(now.saturating_duration_since(origin).as_nanos()).unwrap_or(u64::MAX)
    }

    // Used by stream.rs; lease.rs is also compiled standalone by stream-driver.
    #[allow(dead_code)]
    pub(super) fn state(&self) -> rules::web::Lease {
        self.state
    }

    /// A reconnect can race the timeout check. Enforce the deadline here too.
    pub(super) fn attach(&mut self, turn: u64, now: Instant) -> bool {
        let tick = self.tick(now);
        self.state.attach(turn, tick, GRACE_NANOS)
    }

    /// Late closes cannot detach a successor or extend a grace period.
    pub(super) fn detach(&mut self, turn: u64, now: Instant) {
        let tick = self.tick(now);
        self.state.detach(turn, tick);
    }

    /// True for every terminal game, including one explicitly finished.
    pub(super) fn expire(&mut self, now: Instant) -> bool {
        let tick = self.tick(now);
        self.state.expire(tick, GRACE_NANOS)
    }

    pub(super) fn owns(&self, turn: u64) -> bool {
        self.state.owns(turn)
    }

    /// A missed or repeated ordinal leaves the next command available.
    pub(super) fn claim(&mut self, turn: u64, ordinal: u64) -> bool {
        self.state.claim(turn, ordinal)
    }

    pub(super) fn finish(&mut self) {
        self.state = self.state.finish();
    }
}
