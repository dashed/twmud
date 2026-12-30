//! Two complete, ordinary files and one decision. Without a decision,
//! neither file changes. Once committed, finish the recipient before the
//! giver, also on a retry. The giver's publication proves we reached both.

use super::collection::Transfer;

pub trait Files {
    type Error;

    /// Leave both candidates durable under private names. Neither new
    /// file is visible to the game under its final name.
    fn stage(&mut self) -> Result<(), Self::Error>;
    /// One rename. It may have happened even after a reported error.
    fn commit(&mut self) -> Result<(), Self::Error>;
    /// Flush the folder before answering.
    fn committed(&mut self) -> Result<bool, Self::Error>;
    /// These are about the exact files from stage, never their contents.
    fn giver_saved(&mut self) -> Result<bool, Self::Error>;
    fn recipient(&mut self) -> Result<(), Self::Error>;
    fn giver(&mut self) -> Result<(), Self::Error>;
    /// Only after both saves or neither. Both steps are repeatable.
    fn forget_recipient(&mut self) -> Result<(), Self::Error>;
    fn forget_decision(&mut self) -> Result<(), Self::Error>;
}

pub struct Pair<T>(pub T);

impl<T: Files> Transfer for Pair<T> {
    type Error = T::Error;
    type ActionError = T::Error;

    fn keep_receipt(&mut self) -> Result<(), Self::Error> {
        self.0.stage()
    }

    fn publish(&mut self) -> Result<(), Self::Error> {
        self.0.commit()
    }

    fn saved(&mut self) -> Result<bool, Self::Error> {
        self.0.committed()
    }

    fn complete(&mut self) -> Result<(), Self::Error> {
        if !self.0.giver_saved()? {
            self.0.recipient()?;
            self.0.giver()?;
        }
        Ok(())
    }

    fn retire(&mut self) -> Result<(), Self::Error> {
        self.0.forget_recipient()?;
        self.0.forget_decision()
    }
}

/// Recheck the exact two images under the same library lock. A refused
/// cleanup may have changed the source even when it returned an error.
pub trait Cleanup {
    type Error;
    type Handles;

    fn player_is_published(&mut self) -> Result<bool, Self::Error>;
    fn source_is_released(&mut self) -> Result<bool, Self::Error>;
    /// Flush the receipt and pin the files for the lifetime of the grant.
    fn pin_cleanup(&mut self) -> Result<Self::Handles, Self::Error>;
}

/// Evidence that the pickup still needs cleanup. The player name stays
/// reserved. This grants no new transfer and does not certify cleanup.
pub struct Retained<H>(H);

impl<H> Retained<H> {
    pub fn handles(&self) -> &H {
        &self.0
    }
}

/// Use the last failure, after retry. Only a published pickup with its
/// old source still present can retain the right to continue this save.
pub fn retain_pickup<C: Cleanup, A>(
    disk: &mut C,
    failed: &super::collection::Failures<C::Error, A>,
    owed: bool,
) -> Result<Option<Retained<C::Handles>>, C::Error> {
    let again = &failed.again;
    if !owed || !matches!(again, super::collection::Unfinished::Action(_)) {
        return Ok(None);
    }
    if !disk.player_is_published()? || disk.source_is_released()? {
        return Ok(None);
    }
    Ok(Some(Retained(disk.pin_cleanup()?)))
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::install::collection::{Owner, finish, publish, retry};

    // Each bool refers to this exact operation. In particular a visible
    // recipient is the new file with one more item, never a repeated add.
    #[derive(Clone, Copy, Default)]
    struct State {
        target: bool,
        decision: bool,
        delivered: bool,
        given: bool,
    }

    impl State {
        fn safe(self) -> bool {
            (!self.given || self.delivered)
                && (self.decision || self.delivered == self.given)
                && (!self.decision || self.given || self.target)
        }

        fn settled(self, happened: bool) {
            assert!(!self.decision && !self.target);
            assert!(self.delivered == happened && self.given == happened);
        }
    }

    struct Two {
        visible: State,
        durable: State,
        cut: u8,
        step: u8,
    }

    impl Two {
        fn new(state: State, cut: u8) -> Self {
            Self {
                visible: state,
                durable: state,
                cut,
                step: 0,
            }
        }

        // A failure before a directory flush permits either view on a
        // restart. A failure immediately after it permits only the new one.
        fn point(&mut self) -> Result<(), ()> {
            assert!(self.visible.safe() && self.durable.safe());
            assert!(!self.visible.given || self.durable.delivered);
            assert!(!self.visible.delivered || self.visible.given || self.durable.decision);
            self.step += 1;
            if self.cut == self.step {
                Err(())
            } else {
                Ok(())
            }
        }

        fn flushed(&mut self) -> Result<(), ()> {
            self.point()?;
            self.durable = self.visible;
            self.point()
        }

        fn settled(&self, happened: bool) {
            self.visible.settled(happened);
            self.durable.settled(happened);
        }
    }

    impl Files for Two {
        type Error = ();

        fn stage(&mut self) -> Result<(), ()> {
            self.point()?;
            self.visible.target = true;
            self.flushed()
        }

        fn commit(&mut self) -> Result<(), ()> {
            assert!(self.durable.target);
            self.visible.decision = true;
            self.point()
        }

        fn committed(&mut self) -> Result<bool, ()> {
            self.flushed()?;
            Ok(self.visible.decision)
        }

        fn giver_saved(&mut self) -> Result<bool, ()> {
            self.flushed()?;
            Ok(self.visible.given)
        }

        fn recipient(&mut self) -> Result<(), ()> {
            assert!(self.durable.decision && self.visible.target);
            self.visible.delivered = true;
            self.flushed()
        }

        fn giver(&mut self) -> Result<(), ()> {
            assert!(self.durable.delivered);
            self.visible.given = true;
            self.flushed()
        }

        fn forget_recipient(&mut self) -> Result<(), ()> {
            assert!(!self.durable.decision || self.durable.given);
            self.visible.target = false;
            self.flushed()
        }

        fn forget_decision(&mut self) -> Result<(), ()> {
            assert!(!self.durable.target);
            self.visible.decision = false;
            self.flushed()
        }
    }

    fn restart(state: State) {
        assert!(state.safe());
        let happened = state.decision || state.given;
        // An erased decision and a complete delivery need no replay.
        if state.given && !state.decision {
            return state.settled(true);
        }
        let mut disk = Pair(Two::new(state, 0));
        let answer = finish(&mut disk, state.decision).unwrap();
        assert_eq!(answer == Owner::Transferred, happened);
        disk.0.settled(happened);
    }

    // One interrupted start or recovery preserves the induction
    // hypothesis. A later quiet recovery needs no original command.
    #[kani::proof]
    fn both_files_after_a_delivery() {
        let start = State {
            target: kani::any(),
            decision: kani::any(),
            delivered: kani::any(),
            given: kani::any(),
        };
        kani::assume(start.safe() && (start.decision || !start.given));
        let mut disk = Pair(Two::new(start, kani::any()));
        let fresh = !start.decision && !start.target;
        let installed = if fresh {
            let committed = publish(&mut disk).is_ok();
            restart(if kani::any() {
                disk.0.visible
            } else {
                disk.0.durable
            });
            committed
        } else {
            start.decision
        };
        let decided = disk.0.visible.decision;
        let answer = match finish(&mut disk, installed) {
            Ok(owner) => {
                kani::cover!(fresh && installed && owner == Owner::Transferred);
                kani::cover!(fresh && !installed && owner == Owner::Previous);
                owner
            }
            Err(why) => {
                let left = if kani::any() {
                    disk.0.visible
                } else {
                    disk.0.durable
                };
                kani::cover!(left.decision && left.delivered && !left.given);
                kani::cover!(left.decision && left.given && !left.target);
                kani::cover!(!left.decision && left.given);
                restart(left);
                disk.0.cut = 0;
                retry(&mut disk, installed, &why).unwrap()
            }
        };
        assert_eq!(answer == Owner::Transferred, decided);
        disk.0.settled(decided);
    }
}
