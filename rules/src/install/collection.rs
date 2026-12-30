//! One delivery at a time. Before changing ownership, the evidence
//! needed to finish the delivery must survive a restart. Only a
//! durably retired receipt allows the next change of either file.

use super::RemovalError;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Owner {
    Previous,
    Transferred,
}

#[derive(Debug)]
pub enum Unfinished<E, A = RemovalError<E>> {
    Checking(E),
    MissingReceipt,
    Action(A),
    Receipt(Owner, E),
}

/// Under the library lock and for the same recipient throughout.
pub trait Transfer {
    type Error;
    type ActionError;

    /// The private name for the candidate is durable before publication.
    fn keep_receipt(&mut self) -> Result<(), Self::Error>;
    fn publish(&mut self) -> Result<(), Self::Error>;
    /// Flush the folder before deciding if publication took effect.
    fn saved(&mut self) -> Result<bool, Self::Error>;
    fn complete(&mut self) -> Result<(), Self::ActionError>;
    /// Remove any private alias first, then the receipt, durably.
    fn retire(&mut self) -> Result<(), Self::Error>;
}

pub type ErrorOf<T> = Unfinished<<T as Transfer>::Error, <T as Transfer>::ActionError>;

/// Only the normal save path may take this step. Recovery never does.
pub fn publish<T: Transfer>(disk: &mut T) -> Result<(), T::Error> {
    disk.keep_receipt()?;
    disk.publish()
}

/// A failed swap can still have taken effect. The durable save decides
/// the outcome on every attempt, including a retry after power loss.
pub fn finish<T: Transfer>(disk: &mut T, installed: bool) -> Result<Owner, ErrorOf<T>> {
    let published = disk.saved().map_err(Unfinished::Checking)?;
    if installed && !published {
        return Err(Unfinished::MissingReceipt);
    }
    if published {
        disk.complete().map_err(Unfinished::Action)?;
    }
    let owner = if published {
        Owner::Transferred
    } else {
        Owner::Previous
    };
    disk.retire()
        .map_err(|why| Unfinished::Receipt(owner, why))?;
    Ok(owner)
}

/// A failed retirement may have already removed the receipt. Ownership
/// was decided before that step and must not be inferred a second time.
pub fn retry<T: Transfer>(
    disk: &mut T,
    installed: bool,
    failed: &ErrorOf<T>,
) -> Result<Owner, ErrorOf<T>> {
    if let Unfinished::Receipt(owner, _) = failed {
        disk.retire()
            .map_err(|why| Unfinished::Receipt(*owner, why))?;
        return Ok(*owner);
    }
    finish(disk, installed)
}

/// Only a failed retry can supply both causes. They stay in order
/// until the caller has decided whether a pickup can continue.
#[derive(Debug)]
pub struct Failures<E, A> {
    first: Unfinished<E, A>,
    pub(super) again: Unfinished<E, A>,
}

impl<E, A> Failures<E, A> {
    pub fn into_causes(self) -> (Unfinished<E, A>, Unfinished<E, A>) {
        (self.first, self.again)
    }
}

pub type Settlement<T> = Result<
    (Owner, Option<ErrorOf<T>>),
    Failures<<T as Transfer>::Error, <T as Transfer>::ActionError>,
>;

/// Retry at most once on the very same disk, with the original
/// publication status and the cause of the failed attempt.
pub fn settle<T: Transfer>(disk: &mut T, installed: bool) -> Settlement<T> {
    let first = match finish(disk, installed) {
        Ok(owner) => return Ok((owner, None)),
        Err(why) => why,
    };
    match retry(disk, installed, &first) {
        Ok(owner) => Ok((owner, Some(first))),
        Err(again) => Err(Failures { first, again }),
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::install::{Removal, remove};

    // One item. A visible change to a directory may or may not have
    // survived a cut until the owner of the change has flushed it.
    #[derive(Clone, Copy)]
    struct Files {
        save: bool,
        mail: bool,
        receipt: bool,
    }

    impl Files {
        fn safe(self) -> bool {
            (self.save || self.mail) && (!(self.save && self.mail) || self.receipt)
        }

        fn settled(self, in_save: bool) {
            assert!(self.save == in_save && self.mail != in_save && !self.receipt);
        }
    }

    struct Store {
        now: Files,
        disk: Files,
        cut: u8,
        step: u8,
        unlinked: bool,
    }

    impl Store {
        fn next(&mut self) -> Result<(), u8> {
            self.step += 1;
            if self.cut == self.step {
                Err(self.step)
            } else {
                Ok(())
            }
        }
    }

    impl Removal for Store {
        type Error = u8;
        fn unlink(&mut self) -> Result<(), u8> {
            self.next()?;
            self.now.mail = false;
            self.disk.mail &= kani::any::<bool>();
            self.next()?;
            self.unlinked = true;
            Ok(())
        }
        fn flush_unlinked(&mut self) -> Result<(), u8> {
            self.next()?;
            self.disk.mail = false;
            self.next()
        }
    }

    impl Transfer for Store {
        type Error = u8;
        type ActionError = RemovalError<u8>;
        fn keep_receipt(&mut self) -> Result<(), u8> {
            self.next()?;
            self.disk.receipt = true;
            self.next()
        }
        fn publish(&mut self) -> Result<(), u8> {
            self.next()?;
            self.now.save = true;
            self.disk.save = kani::any();
            self.next()
        }
        fn saved(&mut self) -> Result<bool, u8> {
            self.next()?;
            self.disk.save = self.now.save;
            self.next()?;
            Ok(self.now.save && self.now.receipt)
        }
        fn complete(&mut self) -> Result<(), RemovalError<u8>> {
            remove(self)
        }
        fn retire(&mut self) -> Result<(), u8> {
            self.next()?;
            self.now.receipt = false;
            self.disk.receipt &= kani::any::<bool>();
            self.next()?;
            self.disk.receipt = false;
            self.next()
        }
    }

    /// The actual publication, settlement and unlink. Start a delivery or
    /// take any interrupted state as the induction hypothesis. At every
    /// failure both an immediate retry and a fresh boot must be safe.
    #[kani::proof]
    fn one_letter_or_one_delivery() {
        let start = kani::any::<bool>();
        let now = Files {
            save: !start && kani::any(),
            mail: start || kani::any(),
            receipt: true,
        };
        kani::assume(now.safe());
        let mut io = Store {
            now,
            disk: Files {
                receipt: !start || kani::any(),
                ..now
            },
            cut: kani::any(),
            step: 0,
            unlinked: false,
        };
        // A separate save-folder flush can fail even after the swap.
        let installed = start && publish(&mut io).is_ok() && kani::any();
        // An interruption before settlement must be safe as well.
        assert!(io.disk.safe() && io.now.safe());
        let result = finish(&mut io, installed);
        assert!(io.now.safe() && io.disk.safe());
        if let Err(Unfinished::Action(error)) = &result {
            assert!(matches!(error, RemovalError::AfterUnlink(_)) == io.unlinked);
            let why = match *error {
                RemovalError::AfterUnlink(why) | RemovalError::Unconfirmed(why) => why,
            };
            assert!(why == io.cut);
        }
        let saved = io.now.save;
        let restart = io.disk;
        kani::cover!(
            matches!(
                result,
                Err(Unfinished::Action(RemovalError::Unconfirmed(_)))
            ) && io.now.mail
        );
        kani::cover!(
            matches!(
                result,
                Err(Unfinished::Action(RemovalError::AfterUnlink(_)))
            ) && !io.now.mail
                && restart.mail
        );
        kani::cover!(
            matches!(result, Err(Unfinished::Receipt(_, _)))
                && !io.now.receipt
                && !installed
                && saved
        );
        kani::cover!(start && installed && matches!(result, Ok(Owner::Transferred)));
        kani::cover!(start && !installed && !saved);

        // A quiet retry retains the decision even when it was the receipt
        // that had already gone. The first failure's cause is still known.
        let cut = io.cut;
        io.cut = 0;
        let settled = match &result {
            Ok(owner) => *owner,
            Err(error) => retry(&mut io, installed, error).unwrap(),
        };
        if let Err(Unfinished::Action(error)) = result {
            assert!(error.cause() == cut);
        }
        assert!((settled == Owner::Transferred) == saved);
        io.now.settled(saved);
        io.disk.settled(saved);

        // On startup only what survived counts. A durable receipt admits
        // another recovery step, not another publication.
        io.now = restart;
        io.disk = restart;
        if restart.receipt {
            let owner = finish(&mut io, false).unwrap();
            assert!((owner == Owner::Transferred) == restart.save);
        }
        io.now.settled(restart.save);
        io.disk.settled(restart.save);
    }
}
