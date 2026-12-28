//! Where a recorded game can resume. Each event advances by one,
//! including a command that the game took without writing anything.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    NotStarted,
    Between,
    Waiting,
    Playing,
    Ending,
    Saving,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    BeforeWait,
    Begin,
    Host,
    Command,
    Settled,
    Last,
    Stop,
    Ended,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Order {
    phase: Phase,
    next: u64,
    pulses: u64,
}

/// All commands, timers, output and file operations for this pulse are over.
/// The initial position is also a boundary, before the first wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boundary(Order);

impl Boundary {
    pub fn resume(self) -> Order {
        self.0
    }

    pub fn pulses(self) -> u64 {
        self.0.pulses
    }
}

impl Order {
    /// The ordinal expected on both recording and replay.
    pub fn next_event(self) -> u64 {
        self.next
    }

    pub fn after(self, ordinal: u64, event: Event) -> Option<Self> {
        if ordinal != self.next {
            return None;
        }
        let phase = match (self.phase, event) {
            (Phase::NotStarted, Event::Start) => Phase::Between,
            (Phase::Between, Event::BeforeWait) => Phase::Waiting,
            (Phase::Waiting, Event::Begin) => Phase::Playing,
            (Phase::Playing, Event::Command) => Phase::Playing,
            (Phase::Waiting | Phase::Playing | Phase::Saving, Event::Host) => self.phase,
            (Phase::Playing, Event::Settled) => Phase::Between,
            (Phase::Playing, Event::Last) => Phase::Ending,
            (Phase::Between | Phase::Ending, Event::Stop) => Phase::Saving,
            (Phase::Saving, Event::Ended) => Phase::Finished,
            _ => return None,
        };
        Some(Self {
            phase,
            next: self.next.checked_add(1)?,
            pulses: self
                .pulses
                .checked_add(u64::from(event == Event::Settled))?,
        })
    }

    pub fn boundary(self) -> Option<Boundary> {
        (self.phase == Phase::Between).then_some(Boundary(self))
    }

    pub fn finished(self) -> bool {
        self.phase == Phase::Finished
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// A step of any pulse. Removing or repeating an action can never
    /// turn the rest of that pulse into an accepted continuation.
    #[kani::proof]
    fn only_a_complete_pulse_can_be_kept() {
        let n: u64 = kani::any();
        let pulses: u64 = kani::any();
        let order = Order {
            phase: Phase::Playing,
            next: n,
            pulses,
        };
        let observed: u64 = kani::any();
        // An alarm, a lookup or a write takes one place in the log.
        // None of them opens a pulse, finishes it or makes a new cut.
        let (phase, open) = match kani::any::<u8>() {
            0 => (Phase::Waiting, true),
            1 => (Phase::Playing, true),
            2 => (Phase::Saving, true),
            3 => (Phase::NotStarted, false),
            4 => (Phase::Between, false),
            5 => (Phase::Ending, false),
            _ => (Phase::Finished, false),
        };
        let host = Order { phase, ..order };
        // Independently ask when a turn can start, settle or end.
        // In particular a wait alone can never commit another turn.
        let fresh = observed == n && n < u64::MAX;
        let permits = |event| host.after(observed, event).is_some();
        let playing = phase == Phase::Playing;
        assert_eq!(host.boundary().is_some(), phase == Phase::Between);
        assert_eq!(host.finished(), phase == Phase::Finished);
        assert_eq!(permits(Event::Start), fresh && phase == Phase::NotStarted);
        assert_eq!(permits(Event::BeforeWait), fresh && phase == Phase::Between);
        assert_eq!(permits(Event::Begin), fresh && phase == Phase::Waiting);
        assert_eq!(permits(Event::Command), fresh && playing);
        assert_eq!(
            permits(Event::Settled),
            fresh && playing && pulses < u64::MAX
        );
        assert_eq!(permits(Event::Last), fresh && playing);
        assert_eq!(
            permits(Event::Stop),
            fresh && matches!(phase, Phase::Ending | Phase::Between)
        );
        assert_eq!(permits(Event::Ended), fresh && phase == Phase::Saving);
        let accepted = host.after(observed, Event::Host);
        assert_eq!(accepted.is_some(), open && observed == n && n < u64::MAX);
        if let Some(after) = accepted {
            assert_eq!(
                after,
                Order {
                    next: n + 1,
                    ..host
                }
            );
            assert!(after.boundary().is_none());
        }
        assert_eq!(
            order.after(observed, Event::Command).is_some(),
            observed == n && n < u64::MAX
        );
        assert!(order.boundary().is_none());
        assert!(order.after(n, Event::Stop).is_none());
        let Some(done) = order.after(n, Event::Command) else {
            assert_eq!(n, u64::MAX);
            return;
        };
        assert!(done.boundary().is_none());
        assert!(done.after(n, Event::Command).is_none());
        assert!(order.after(done.next_event(), Event::Settled).is_none());
        if let Some(last) = done.after(done.next_event(), Event::Last) {
            assert!(last.boundary().is_none());
            assert!(last.after(last.next_event(), Event::BeforeWait).is_none());
            if let Some(saving) = last.after(last.next_event(), Event::Stop) {
                assert!(saving.boundary().is_none());
                kani::cover!(true, "a partial final pulse permits shutdown only");
            }
        }
        let sealed = done.after(done.next_event(), Event::Settled);
        assert_eq!(sealed.is_some(), n < u64::MAX - 1 && pulses < u64::MAX);
        if let Some(sealed) = sealed {
            let at = sealed.boundary().unwrap();
            assert_eq!(at.pulses(), pulses + 1);
            let resumed = at.resume();
            assert_eq!(resumed, sealed);
            assert_eq!(resumed.next_event(), n + 2);
            assert!(resumed.after(n + 2, Event::Command).is_none());
            assert!(!resumed.finished());
            if n <= u64::MAX - 4 {
                let saving = resumed.after(n + 2, Event::Stop).unwrap();
                assert!(!saving.finished() && saving.boundary().is_none());
                let closed = saving.after(n + 3, Event::Ended).unwrap();
                assert!(closed.finished() && closed.boundary().is_none());
                kani::cover!(pulses > 0, "one more complete turn and a clean end");
            }
        }
        kani::cover!(n == u64::MAX - 1, "the ordinal must never wrap");
    }
}
