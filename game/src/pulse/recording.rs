//! Where a recorded game can resume. Each event advances by one,
//! including a command that the game took without writing anything.

/// A recorded event must fit the largest queue of input for one client.
/// A longer event ends the recording instead of dropping part of the turn.
pub const MOST_EVENT_BYTES: usize = 1 << 16;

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
    Parked,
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
            (Phase::Saving, Event::Ended) | (Phase::Between, Event::Parked) => Phase::Finished,
            _ => return None,
        };
        Some(Self {
            phase,
            next: self.next.checked_add(1)?,
            pulses: match event {
                // A continuation needs a distinct turn. The final turn
                // only reports the number already shown during play.
                Event::Settled => self.pulses.checked_add(1)?,
                Event::Last => self.pulse(),
                _ => self.pulses,
            },
        })
    }

    /// The pulse the operator is inspecting, including an incomplete
    /// turn. Only a settled turn can be used as a continuation.
    pub fn pulse(self) -> u64 {
        match self.phase {
            Phase::Waiting | Phase::Playing => self.pulses.saturating_add(1),
            _ => self.pulses,
        }
    }

    pub fn boundary(self) -> Option<Boundary> {
        (self.phase == Phase::Between).then_some(Boundary(self))
    }

    pub fn finished(self) -> bool {
        self.phase == Phase::Finished
    }
}

/// Ordinary player saves in order within this turn. A turn in which
/// every replacement was confirmed keeps its old recording. Otherwise
/// each attempt contributes one byte, without a name or any save data.
#[derive(Default)]
pub struct SaveOutcomes(Vec<u8>);

impl SaveOutcomes {
    pub fn record_save_outcome(&mut self, failed: Option<crate::save::InFile>) {
        use crate::save::InFile;
        // An oversized host event stops recording. Preserve the first
        // excess byte so it cannot pass for a shorter successful turn.
        if self.0.len() <= MOST_EVENT_BYTES {
            self.0.push(match failed {
                None => 0,
                Some(InFile::Last) => 1,
                Some(InFile::This) => 2,
                Some(InFile::Unknown) => 3,
            });
        }
    }

    #[must_use]
    pub fn settled_saves(&mut self) -> Vec<u8> {
        if self.0.len() <= MOST_EVENT_BYTES && self.0.iter().all(|n| *n == 0) {
            self.0.clear();
            Vec::new()
        } else {
            std::mem::take(&mut self.0)
        }
    }
}

/// Every game on a timeline shares one bound on retained input and events.
/// Keep the claim inside the shared block, so its last reader releases it.
#[derive(Clone)]
pub struct Budget(std::rc::Rc<std::cell::Cell<usize>>);

#[must_use]
pub struct Claim {
    budget: Budget,
    bytes: usize,
}

impl Budget {
    pub fn new(bytes: usize) -> Self {
        Self(std::rc::Rc::new(std::cell::Cell::new(bytes)))
    }

    pub fn left(&self) -> usize {
        self.0.get()
    }

    /// Dropping shared records may free only part of their byte count.
    /// Report just the storage returned to this budget.
    pub fn release<T>(&self, held: T) -> usize {
        let before = self.left();
        drop(held);
        self.left().saturating_sub(before)
    }

    pub fn claim(&self, bytes: usize) -> Option<Claim> {
        self.0.set(self.left().checked_sub(bytes)?);
        Some(Claim {
            budget: self.clone(),
            bytes,
        })
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.budget.0.set(self.budget.left() + self.bytes);
    }
}

/// One running game. A rewind keeps the present as its one undo.
/// An undo exchanges the two. A new rewind replaces the old undo.
pub struct Present<T> {
    now: T,
    before: Option<T>,
}

impl<T> Present<T> {
    pub fn first(now: T) -> Self {
        Self { now, before: None }
    }

    pub fn now(&self) -> &T {
        &self.now
    }

    pub fn play(&mut self) -> &mut T {
        &mut self.now
    }

    pub fn before(&self) -> Option<&T> {
        self.before.as_ref()
    }

    /// Release a parked game only after the older moments are gone.
    pub fn discard_undo(&mut self) -> bool {
        self.before.take().is_some()
    }

    /// The callback owns publication of both directories. A rejection
    /// leaves them alone. A completed exchange may report that a later
    /// flush failed. The running game must follow that exchange either way.
    pub fn rewind<A, E>(
        &mut self,
        mut next: T,
        publish: impl FnOnce(&mut T, &mut T) -> Result<A, E>,
    ) -> Result<A, E> {
        let acknowledgement = publish(&mut self.now, &mut next)?;
        self.before = Some(std::mem::replace(&mut self.now, next));
        Ok(acknowledgement)
    }

    pub fn undo<A, E>(
        &mut self,
        publish: impl FnOnce(&mut T, &mut T) -> Result<A, E>,
    ) -> Result<Option<A>, E> {
        let Some(before) = &mut self.before else {
            return Ok(None);
        };
        let acknowledgement = publish(&mut self.now, before)?;
        std::mem::swap(&mut self.now, before);
        Ok(Some(acknowledgement))
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Two attempts can fail independently, including an uncertain installation.
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_failed_save_identifies_the_turn_and_the_attempt() {
        use crate::save::InFile;
        let outcome = |n| match n {
            0 => None,
            1 => Some(InFile::Last),
            2 => Some(InFile::This),
            _ => Some(InFile::Unknown),
        };
        let a = kani::any::<u8>() & 3;
        let b = kani::any::<u8>() & 3;
        let mut saves = SaveOutcomes::default();
        saves.record_save_outcome(outcome(a));
        saves.record_save_outcome(outcome(b));
        let turn = saves.settled_saves();
        if a == 0 && b == 0 {
            assert!(turn.is_empty());
        } else {
            assert_eq!(turn.len(), 2);
            assert_eq!(turn[0], a);
            assert_eq!(turn[1], b);
        }
        saves.record_save_outcome(None);
        assert!(saves.settled_saves().is_empty());
        kani::cover!(a == 0 && b == 0, "ordinary recording");
        kani::cover!(a == 1 && b == 0, "only the first save failed");
        kani::cover!(a == 2 && b == 3, "new file then uncertain file");
    }

    /// Arbitrary byte counts. Two branches share a prefix and only the
    /// last reader gives it back. A refused write cannot spend anything.
    #[kani::proof]
    fn shared_turns_count_once() {
        let cap: usize = kani::any();
        let prefix: usize = kani::any();
        let tail: usize = kani::any();
        let available = Budget::new(cap);
        let first = available.claim(prefix).map(std::rc::Rc::new);
        let second = first.clone();
        let charged = if prefix <= cap { prefix } else { 0 };
        assert_eq!(first.is_some(), prefix <= cap);
        assert_eq!(available.left(), cap - charged);
        let more = available.claim(tail);
        assert_eq!(more.is_some(), tail <= cap - charged);
        let used = if more.is_some() { tail } else { 0 };
        assert_eq!(available.release(first), 0);
        assert_eq!(available.left(), cap - charged - used);
        kani::cover!(
            charged > 0 && tail > 0 && more.is_some() && available.left() == 0,
            "two branches use the whole allowance"
        );
        kani::cover!(
            charged > 0 && more.is_none() && available.left() > 0,
            "the last write does not fit"
        );
        if kani::any() {
            assert_eq!(available.release(second), charged);
            assert_eq!(available.left(), cap - used);
            assert_eq!(available.release(more), used);
        } else {
            assert_eq!(available.release(more), used);
            assert_eq!(available.left(), cap - charged);
            assert_eq!(available.release(second), charged);
        }
        assert_eq!(available.left(), cap);
    }

    #[kani::proof]
    fn the_present_changes_only_with_its_files() {
        let now: u16 = kani::any();
        let before: Option<u16> = kani::any();
        let next: u16 = kani::any();
        let mut game = Present { now, before };
        let mut visible = now;
        let switched: bool = kani::any();
        let synced: bool = kani::any();
        let change = game.rewind(next, |old, new| {
            assert_eq!((*old, *new), (visible, next));
            if switched {
                visible = *new;
                Ok(synced)
            } else {
                Err(())
            }
        });
        assert_eq!(change, if switched { Ok(synced) } else { Err(()) });
        assert_eq!(*game.now(), visible);
        let back = if switched { Some(now) } else { before };
        assert_eq!(game.before, back);

        let previous = visible;
        let can_swap: bool = kani::any();
        let durable: bool = kani::any();
        let mut asked = false;
        let result = game.undo(|old, new| {
            asked = true;
            assert_eq!((*old, Some(*new)), (visible, back));
            if can_swap {
                visible = *new;
                Ok(durable)
            } else {
                Err(())
            }
        });
        assert_eq!(asked, back.is_some());
        assert_eq!(*game.now(), visible);
        match back {
            None => assert_eq!(result, Ok(None)),
            Some(_) if !can_swap => {
                assert_eq!(result, Err(()));
                assert_eq!(game.before, back);
                kani::cover!(!switched, "both operations fail and the old undo survives");
            }
            Some(returned) => {
                assert_eq!(result, Ok(Some(durable)));
                assert_eq!(visible, returned);
                assert_eq!(game.before, Some(previous));
                assert_eq!(game.undo(|_, _| Ok::<_, ()>(())), Ok(Some(())));
                assert_eq!(*game.now(), previous);
                assert!(game.discard_undo());
                assert!(!game.discard_undo());
                assert_eq!(game.undo(|_, _| Err::<(), _>(())), Ok(None));
                assert_eq!(*game.now(), previous);
                kani::cover!(switched && previous != returned, "a rewind and two undos");
                kani::cover!(
                    switched && !synced && !durable,
                    "a failed flush follows each exchange"
                );
            }
        }
    }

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
        assert_eq!(permits(Event::Parked), fresh && phase == Phase::Between);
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
        assert_eq!(order.pulse(), pulses.saturating_add(1));
        assert!(order.after(n, Event::Stop).is_none());
        assert!(order.after(n, Event::Parked).is_none());
        let Some(done) = order.after(n, Event::Command) else {
            assert_eq!(n, u64::MAX);
            return;
        };
        assert!(done.boundary().is_none());
        assert_eq!(done.pulse(), order.pulse());
        assert!(done.after(n, Event::Command).is_none());
        assert!(order.after(done.next_event(), Event::Settled).is_none());
        let last = done.after(done.next_event(), Event::Last);
        assert_eq!(last.is_some(), n < u64::MAX - 1);
        if let Some(last) = last {
            assert!(last.boundary().is_none());
            assert_eq!(last.pulse(), done.pulse());
            assert!(last.after(last.next_event(), Event::BeforeWait).is_none());
            assert!(last.after(last.next_event(), Event::Parked).is_none());
            if let Some(saving) = last.after(last.next_event(), Event::Stop) {
                assert!(saving.boundary().is_none());
                assert_eq!(saving.pulse(), done.pulse());
                kani::cover!(true, "a partial final pulse permits shutdown only");
                kani::cover!(pulses == u64::MAX, "shutdown with a full turn count");
            }
        }
        let sealed = done.after(done.next_event(), Event::Settled);
        assert_eq!(sealed.is_some(), n < u64::MAX - 1 && pulses < u64::MAX);
        if let Some(sealed) = sealed {
            let at = sealed.boundary().unwrap();
            assert_eq!(at.pulses(), pulses + 1);
            let resumed = at.resume();
            assert_eq!(resumed, sealed);
            assert_eq!(resumed.pulse(), at.pulses());
            assert_eq!(resumed.next_event(), n + 2);
            assert!(resumed.after(n + 2, Event::Command).is_none());
            assert!(!resumed.finished());
            if n < u64::MAX - 2 {
                let waiting = resumed.after(n + 2, Event::BeforeWait).unwrap();
                assert_eq!(waiting.pulse(), at.pulses().saturating_add(1));
                let parked = resumed.after(n + 2, Event::Parked).unwrap();
                assert_eq!(parked.pulse(), resumed.pulse());
                assert!(parked.finished() && parked.boundary().is_none());
                assert!(parked.after(n + 3, Event::Stop).is_none());
                kani::cover!(pulses > 0, "a branch ends without a shutdown save");
            }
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
