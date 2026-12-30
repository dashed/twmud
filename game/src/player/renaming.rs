//! The order in RenameChar. The command has already checked the target and the god.

use std::cell::Cell;
use std::sync::Arc;

use rules::install::collection::Owner;
use rules::name::FileName as Key;

use super::saving::handover::Outcome;
use super::{NotInstalled, ToWrite, away};

use crate::auction::{self, Auctioning};
use crate::save::{Digest, FileName, InFile};
use crate::session::{Name, NotRenamed, Sessions};
use crate::world::live::{CharacterId, World};

pub struct Request {
    who: CharacterId,
    old: Name,
    new: Name,
}

pub struct AfterPayments(Request);

impl Request {
    /// Only a different, unoccupied name is a reason to try paying outstanding debts.
    pub fn check<E>(
        world: &World,
        sessions: &Sessions,
        who: CharacterId,
        name: &[u8],
        taken: impl FnOnce(&FileName) -> Result<bool, E>,
    ) -> Result<Self, NotRenamed<E>> {
        let Some(login) = world.character(who).and_then(|is| is.login()) else {
            return Err(NotRenamed::NotInTheWorld);
        };
        let old = login.name().clone();
        let new = sessions.proposed_name(&old, name)?;
        if old != new {
            let file = FileName::of(new.as_bytes()).ok_or(NotRenamed::NoFile)?;
            if taken(&file).map_err(NotRenamed::Files)? {
                return Err(NotRenamed::Taken);
            }
        }
        Ok(Self { who, old, new })
    }

    #[must_use]
    pub fn pay(self, game: &mut impl Auctioning) -> AfterPayments {
        if self.old != self.new {
            auction::pay_what_is_owed(game);
        }
        AfterPayments(self)
    }
}

impl AfterPayments {
    /// Move only after the sweep, even when the file action itself may fail.
    pub fn change<E>(
        self,
        world: &mut World,
        sessions: &mut Sessions,
        moves: impl FnOnce(&FileName, &FileName) -> Result<(), NotRenamed<E>>,
    ) -> Result<(), NotRenamed<E>> {
        let Request { who, old, new } = self.0;
        if world.find_player(&old) != Some(who) {
            return Err(NotRenamed::NotInTheWorld);
        }
        world.rename_player(who, new.as_bytes(), sessions, moves)
    }
}

/// A single in-flight operation. Only collection can open a special
/// save, and only once. Failure to settle keeps the name reserved until
/// the launcher has consulted the durable record.
/// The reservation owns the pending save until its receipt is settled.
pub struct HeldNames<S = Box<ToWrite>>(Option<(CharacterId, Operation<S>)>, Cell<Option<CopyHold>>);

/// The first two cases can start with no reservation. Only a
/// failed death or a confirmed pickup can be resumed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CopyWrite {
    Death,
    Pickup,
    Continuing,
}

pub enum CopyResult {
    Settled,
    RetryDeath,
    Cleanup,
}

#[derive(Clone, Copy)]
enum CopyPhase {
    Writing(CopyWrite),
    RetryDeath,
    Cleanup,
}

#[derive(Clone, Copy)]
struct CopyHold {
    owner: CharacterId,
    name: Key,
    phase: CopyPhase,
}

impl<S> Default for HeldNames<S> {
    fn default() -> Self {
        Self(None, Cell::new(None))
    }
}

// A reservation compares the same canonical keys as the recovery
// record. It never needs a second copy of their display text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Collecting {
    Ready,
    Ordinary,
    WritingPickup,
    InstalledPickup,
}

enum Operation<S> {
    Rename([Key; 2]),
    Giving {
        names: [Key; 2],
        recipient: Option<CharacterId>,
    },
    Collect {
        to: Key,
        path: Cell<Collecting>,
        letters: Option<Arc<[u8]>>,
        uncertain: Option<S>,
    },
}

impl<S> HeldNames<S> {
    /// A reported failure during a publication can leave the outcome
    /// unknown. Stop in that case, as for the other two-file transfers.
    /// A confirmed retry keeps its names but lets the game go on.
    pub fn who(&self) -> Option<CharacterId> {
        if let Some(copy) = self.1.get()
            && matches!(copy.phase, CopyPhase::Writing(_))
        {
            return Some(copy.owner);
        }
        self.0.as_ref().map(|(who, _)| *who)
    }

    pub fn reserved(&self) -> bool {
        self.0.is_some() || self.1.get().is_some()
    }

    #[must_use]
    pub fn starts_corpse_transfer(
        &self,
        owner: CharacterId,
        name: &Key,
        action: CopyWrite,
    ) -> bool {
        if self.0.is_some() {
            return false;
        }
        let allowed = match self.1.get() {
            None => action != CopyWrite::Continuing,
            Some(past) if past.owner == owner && past.name == *name => match past.phase {
                CopyPhase::Cleanup => action == CopyWrite::Continuing,
                CopyPhase::RetryDeath => action == CopyWrite::Death,
                CopyPhase::Writing(_) => false,
            },
            Some(_) => false,
        };
        if allowed {
            self.1.set(Some(CopyHold {
                owner,
                name: *name,
                phase: CopyPhase::Writing(action),
            }));
        }
        allowed
    }

    /// Do not release a reservation merely because the caller has
    /// returned. The result belongs to this actor, file and operation.
    #[must_use]
    pub fn ends_corpse_transfer(&self, owner: CharacterId, name: &Key, result: CopyResult) -> bool {
        let Some(mut past) = self.1.get() else {
            return false;
        };
        if past.owner != owner || past.name != *name {
            return false;
        }
        let CopyPhase::Writing(action) = past.phase else {
            return false;
        };
        past.phase = match result {
            CopyResult::Settled => {
                self.1.set(None);
                return true;
            }
            CopyResult::RetryDeath if action == CopyWrite::Death => CopyPhase::RetryDeath,
            CopyResult::Cleanup if action != CopyWrite::Death => CopyPhase::Cleanup,
            _ => return false,
        };
        self.1.set(Some(past));
        true
    }

    pub fn available(&self, name: &Key) -> bool {
        if self.1.get().is_some_and(|copy| &copy.name == name) {
            return false;
        }
        self.0.as_ref().is_none_or(|(_, op)| match op {
            Operation::Rename(names) | Operation::Giving { names, .. } => {
                let [from, to] = names;
                name != from && name != to
            }
            Operation::Collect { to, .. } => to != name,
        })
    }

    /// A mailbox in a transfer does not own its reader's player save.
    pub fn may_save(&self, name: &Key) -> bool {
        self.available(name)
            || matches!(&self.0, Some((_, Operation::Giving { names, recipient: None }))
                if &names[1] == name)
    }

    pub fn skips(&self, who: CharacterId) -> bool {
        self.who() == Some(who)
            || self.1.get().is_some_and(|copy| copy.owner == who)
            || matches!(&self.0, Some((_, Operation::Giving { recipient: Some(to), .. }))
                if *to == who)
    }

    #[must_use]
    pub fn giving(
        &mut self,
        who: CharacterId,
        from: &Key,
        to: &Key,
        recipient: Option<CharacterId>,
    ) -> bool {
        from != to
            && self.reserve(
                who,
                Operation::Giving {
                    names: [*from, *to],
                    recipient,
                },
            )
    }

    /// The reservation knows whether the item has already changed hands.
    /// After a refused post the sender still has it, and there is no
    /// separate write of the letter. Only a completed pair changes the world.
    #[must_use]
    pub fn delivery_settled(
        &mut self,
        from: &Key,
        to: &Key,
        owner: Owner,
        commit: impl FnOnce(&Self),
    ) -> Option<Outcome> {
        let Some((_, Operation::Giving { names, recipient })) = &self.0 else {
            return Some(Outcome::Recovering);
        };
        if &names[0] != from || &names[1] != to {
            return Some(Outcome::Recovering);
        }
        let answer = match (owner, recipient) {
            (Owner::Transferred, _) => {
                commit(self);
                Some(Outcome::Written)
            }
            (Owner::Previous, None) => Some(Outcome::Refused),
            (Owner::Previous, Some(_)) => None,
        };
        self.0 = None;
        answer
    }

    fn reserve(&mut self, who: CharacterId, op: Operation<S>) -> bool {
        if self.reserved() {
            return false;
        }
        self.0 = Some((who, op));
        true
    }

    #[must_use]
    pub fn hold(&mut self, who: CharacterId, old: &Key, new: &Key) -> bool {
        self.reserve(who, Operation::Rename([*old, *new]))
    }

    pub fn answered<E>(&mut self, result: &Result<(), NotRenamed<E>>) {
        if matches!(self.0, Some((_, Operation::Rename(_))))
            && !matches!(result, Err(NotRenamed::Unsettled(_)))
        {
            self.0 = None;
        }
    }

    #[must_use]
    pub fn collecting(&mut self, who: CharacterId, to: &Key) -> bool {
        self.reserve_mail(who, to, None)
    }

    #[must_use]
    pub fn collecting_mail(
        &mut self,
        who: CharacterId,
        request: &crate::mail::Collection<'_>,
    ) -> bool {
        self.reserve_mail(who, request.to(), Some(request.original()))
    }

    fn reserve_mail(&mut self, who: CharacterId, to: &Key, letters: Option<Arc<[u8]>>) -> bool {
        self.reserve(
            who,
            Operation::Collect {
                to: *to,
                path: Cell::new(Collecting::Ready),
                letters,
                uncertain: None,
            },
        )
    }

    #[must_use]
    pub fn takes_receipt(&self, player: &Key) -> bool {
        let Some((_, Operation::Collect { to, path, .. })) = &self.0 else {
            return false;
        };
        if player != to || path.get() != Collecting::Ready {
            return false;
        }
        path.set(Collecting::Ordinary);
        true
    }

    /// Either the ordinary writer or this pickup may spend the grant.
    /// The latter needs the exact player instance and the letters read.
    pub fn collecting_pickup(&self, who: CharacterId, name: &Key) -> Option<&[u8]> {
        let (
            owner,
            Operation::Collect {
                to,
                path,
                letters: Some(file),
                ..
            },
        ) = self.0.as_ref()?
        else {
            return None;
        };
        if *owner != who || to != name || path.get() != Collecting::Ready {
            return None;
        }
        path.set(Collecting::WritingPickup);
        Some(file)
    }

    #[must_use]
    pub fn pickup_answer(&self, who: CharacterId, name: &Key, answer: Owner) -> bool {
        let Some((owner, Operation::Collect { to, path, .. })) = &self.0 else {
            return false;
        };
        if *owner != who || to != name || path.get() != Collecting::WritingPickup {
            return false;
        }
        path.set(match answer {
            Owner::Transferred => Collecting::InstalledPickup,
            Owner::Previous => Collecting::Ordinary,
        });
        true
    }

    pub fn has_pickup_receipt(&self) -> bool {
        matches!(&self.0, Some((_, Operation::Collect { path, .. }))
            if path.get() == Collecting::InstalledPickup)
    }

    /// The save may have failed before it even reached the disk.
    pub fn awaiting_collection(&mut self) -> Option<Key> {
        let (_, Operation::Collect { to, path, .. }) = self.0.as_mut()? else {
            return None;
        };
        match path.get() {
            Collecting::WritingPickup => return None,
            Collecting::Ready => path.set(Collecting::Ordinary),
            Collecting::Ordinary | Collecting::InstalledPickup => {}
        }
        Some(*to)
    }

    fn remember(&mut self, file: InFile, save: S, spelling: impl FnOnce(&S) -> &[u8]) {
        if file == InFile::Unknown
            && let Some((
                _,
                Operation::Collect {
                    to,
                    path,
                    uncertain,
                    ..
                },
            )) = &mut self.0
            && path.get() == Collecting::Ordinary
            && Key::of(spelling(&save)).as_ref() == Some(to)
        {
            *uncertain = Some(save);
        }
    }

    fn resolve(&mut self, name: &Key, owner: Owner, settle: impl FnOnce(&Self, Option<S>)) {
        let Some((
            _,
            Operation::Collect {
                to,
                path,
                uncertain,
                ..
            },
        )) = self.0.as_mut()
        else {
            return;
        };
        let settled = match path.get() {
            Collecting::Ready | Collecting::WritingPickup => false,
            Collecting::Ordinary => true,
            Collecting::InstalledPickup => owner == Owner::Transferred,
        };
        if &*to != name || !settled {
            return;
        }
        let report = if let Some(save) = uncertain.take()
            && owner == Owner::Transferred
        {
            Some(save)
        } else {
            None
        };
        settle(self, report);
        self.0 = None;
    }
}

/// Only the list can still be written. The player save cannot be installed again.
#[must_use]
pub struct ReceivedList(Box<ToWrite>);

impl ReceivedList {
    pub fn report(self, files: &mut impl away::Saves) {
        if let Some(name) = FileName::of(self.0.save().character.names.name.as_bytes()) {
            files.saved_equipment(&name, &self.0);
        }
    }
}

// Only the owner of the file can supply the actual save or update the world.
impl HeldNames {
    /// The save owner could not tell which file won. Only the receipt
    /// for this particular save can settle that question now.
    pub fn unconfirmed_save<E>(&mut self, failed: NotInstalled<E>) {
        self.remember(failed.file, failed.save, |save| {
            save.save().character.names.name.as_bytes()
        });
    }

    pub fn resolve_collection(
        &mut self,
        name: &Key,
        owner: Owner,
        world: &mut World,
        take_back: impl FnOnce(&mut World),
    ) -> Option<ReceivedList> {
        let mut list = None;
        self.resolve(name, owner, |_, save| {
            if owner == Owner::Previous {
                take_back(world);
            } else if let Some(save) = save {
                let digest = save.to_bytes().ok().as_deref().map(Digest::of);
                away::found(world, save.save(), digest);
                list = Some(ReceivedList(save));
            }
        });
        list
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Compare the actual file spellings, including changes of capitals.
    fn spellings() -> [Key; 5] {
        let old = Key::of(b"Ann").unwrap();
        let new = Key::of(b"Bea").unwrap();
        let other = Key::of(b"Val").unwrap();
        let ann = Key::of(b"ANN").unwrap();
        let bea = Key::of(b"bea").unwrap();
        [old, new, other, ann, bea]
    }

    /// A refusal before a death publication is distinct from a
    /// confirmed pickup that needs only the outstanding cleanup.
    #[kani::proof]
    #[kani::unwind(18)]
    fn a_corpse_reservation_belongs_to_one_player() {
        let [first, _, other, same, _] = spellings();
        let (owner, stranger) = CharacterId::two_for_proof();
        let mut held = HeldNames::<u8>::default();
        let death = kani::any::<bool>();
        let (start, retry, wrong, remains, inverse) = if death {
            (
                CopyWrite::Death,
                CopyWrite::Death,
                CopyWrite::Continuing,
                CopyResult::RetryDeath,
                CopyResult::Cleanup,
            )
        } else {
            (
                CopyWrite::Pickup,
                CopyWrite::Continuing,
                CopyWrite::Death,
                CopyResult::Cleanup,
                CopyResult::RetryDeath,
            )
        };
        assert!(!held.starts_corpse_transfer(owner, &first, CopyWrite::Continuing));
        assert!(held.starts_corpse_transfer(owner, &first, start));
        assert!(held.who() == Some(owner) && held.reserved());
        assert!(!held.starts_corpse_transfer(owner, &same, start));
        assert!(!held.ends_corpse_transfer(owner, &same, inverse));
        assert!(!held.ends_corpse_transfer(stranger, &same, CopyResult::Settled));
        assert!(!held.ends_corpse_transfer(owner, &other, CopyResult::Settled));
        assert!(held.who() == Some(owner));
        assert!(held.ends_corpse_transfer(owner, &same, remains));
        assert!(held.who().is_none() && held.reserved());
        assert!(held.skips(owner) && !held.skips(stranger));
        assert!(!held.available(&first) && !held.may_save(&same));
        assert!(held.available(&other) && held.may_save(&other));
        assert!(!held.hold(owner, &first, &other));
        assert!(!held.collecting(owner, &first));
        assert!(!held.giving(owner, &first, &other, Some(stranger)));
        assert!(!held.ends_corpse_transfer(owner, &same, CopyResult::Settled));
        assert!(!held.starts_corpse_transfer(owner, &same, wrong));
        assert!(!held.starts_corpse_transfer(owner, &same, CopyWrite::Pickup));
        assert!(!held.starts_corpse_transfer(stranger, &other, CopyWrite::Death));
        assert!(!held.starts_corpse_transfer(stranger, &same, retry));
        assert!(!held.starts_corpse_transfer(owner, &other, retry));
        assert!(held.starts_corpse_transfer(owner, &same, retry));
        assert!(held.who() == Some(owner));
        // The victim of another death cannot take a reservation even
        // when the first retry has finished and the game can go on.
        let again = kani::any::<bool>();
        if again {
            let due = if death {
                CopyResult::RetryDeath
            } else {
                CopyResult::Cleanup
            };
            assert!(held.ends_corpse_transfer(owner, &first, due));
            assert!(held.reserved() && held.who().is_none());
            assert!(!held.starts_corpse_transfer(stranger, &other, CopyWrite::Death));
            assert!(!held.may_save(&first) && held.may_save(&other));
            assert!(held.starts_corpse_transfer(owner, &first, retry));
            assert!(held.who() == Some(owner));
        }
        assert!(held.ends_corpse_transfer(owner, &first, CopyResult::Settled));
        assert!(!held.reserved() && held.available(&first) && held.may_save(&same));
        assert!(held.collecting(stranger, &same));
        assert!(!held.starts_corpse_transfer(owner, &first, start));
        kani::cover!(death);
        kani::cover!(!death);
        kani::cover!(death && again);
        kani::cover!(!death && again);
        kani::cover!(death && !again);
        kani::cover!(!death && !again);
    }

    /// A rename holds both spellings. Equality includes all sixteen bytes.
    #[kani::proof]
    #[kani::unwind(18)]
    fn neither_name_can_be_used_while_in_doubt() {
        let (who, _) = CharacterId::two_for_proof();
        let [old, new, other, ann, bea] = spellings();
        let mut held = HeldNames::<u8>::default();
        assert!(held.hold(who, &old, &new));
        assert!(!held.hold(who, &new, &other));
        assert!(!held.takes_receipt(&old));
        assert!(held.awaiting_collection().is_none());
        held.resolve(&ann, Owner::Previous, |_, _| unreachable!());
        assert!(held.who() == Some(who));
        assert!(held.skips(who));
        assert!(!held.may_save(&ann) && !held.may_save(&bea));
        assert!(!held.available(&ann) && !held.available(&bea));
        assert!(held.available(&other));

        let answer: u8 = kani::any();
        let result = match answer {
            0 => Ok(()),
            1 => Err(NotRenamed::Taken),
            2 => Err(NotRenamed::Files(())),
            3 => Err(NotRenamed::NotAName),
            4 => Err(NotRenamed::NotInTheWorld),
            5 => Err(NotRenamed::NoFile),
            6 => Err(NotRenamed::AwaitingPayment),
            _ => Err(NotRenamed::Unsettled(())),
        };
        held.answered(&result);
        let free = answer < 7;
        assert!(held.available(&ann) == free && held.available(&bea) == free);
        assert!(held.available(&other));
        assert!(held.who() == (!free).then_some(who));
        assert!(held.skips(who) != free);
        assert!(held.may_save(&ann) == free && held.may_save(&bea) == free);
        assert!(held.hold(who, &new, &other) == free);
        kani::cover!(answer == 0);
        kani::cover!(answer == 1);
        kani::cover!(answer == 2);
        kani::cover!(answer == 3);
        kani::cover!(answer == 4);
        kani::cover!(answer == 5);
        kani::cover!(answer == 6);
        kani::cover!(!free);
    }

    /// One save grant, whether or not a pickup shares the collection.
    #[kani::proof]
    #[kani::unwind(18)]
    fn only_the_same_pickup_can_answer_a_collection() {
        let (who, other) = CharacterId::two_for_proof();
        let [name, wrong, _, same, _] = spellings();
        let mut held = HeldNames::<u8>::default();
        let mail = || Some(Arc::<[u8]>::from(&[7_u8][..]));

        assert!(held.collecting(who, &name));
        assert!(held.collecting_pickup(who, &name).is_none());
        assert!(held.takes_receipt(&same));
        held.resolve(&name, Owner::Previous, |_, _| {});

        assert!(held.reserve_mail(who, &name, mail()));
        assert!(held.takes_receipt(&name));
        assert!(held.collecting_pickup(who, &same).is_none());
        held.resolve(&name, Owner::Previous, |_, _| {});

        assert!(held.reserve_mail(who, &name, mail()));
        assert!(!held.pickup_answer(who, &same, Owner::Transferred));
        assert!(held.collecting_pickup(other, &same).is_none());
        assert!(held.collecting_pickup(who, &wrong).is_none());
        assert!(held.collecting_pickup(who, &same) == Some(&[7_u8][..]));
        assert!(held.collecting_pickup(who, &name).is_none());
        assert!(!held.takes_receipt(&same));
        assert!(held.awaiting_collection().is_none());
        held.resolve(&name, Owner::Previous, |_, _| unreachable!());
        assert!(!held.pickup_answer(other, &same, Owner::Transferred));
        assert!(!held.pickup_answer(who, &wrong, Owner::Transferred));

        let sent = kani::any::<bool>();
        let answer = if sent {
            Owner::Transferred
        } else {
            Owner::Previous
        };
        assert!(held.pickup_answer(who, &same, answer));
        assert!(!held.pickup_answer(who, &same, answer));
        assert!(held.has_pickup_receipt() == sent);
        if sent {
            held.resolve(&name, Owner::Previous, |_, _| unreachable!());
        }
        assert!(held.awaiting_collection().as_ref() == Some(&same));
        assert!(!held.takes_receipt(&name));
        assert!(held.collecting_pickup(who, &same).is_none());
        held.resolve(&same, answer, |_, save| assert!(save.is_none()));
        assert!(!held.reserved());
        kani::cover!(sent);
        kani::cover!(!sent);
    }

    /// Settlement releases exactly the reader. Equality includes all sixteen bytes.
    #[kani::proof]
    #[kani::unwind(18)]
    fn the_reader_gets_only_one_receipt() {
        let (who, partner) = CharacterId::two_for_proof();
        let [old, new, other, ann, bea] = spellings();
        let mut delivery = HeldNames::<u8>::default();
        assert!(delivery.collecting(who, &old));
        assert!(delivery.skips(who) && !delivery.skips(partner));
        assert!(!delivery.hold(who, &new, &other));
        delivery.answered(&Ok::<(), NotRenamed<()>>(()));
        delivery.resolve(&ann, Owner::Previous, |_, _| unreachable!());
        assert!(delivery.who() == Some(who));
        assert!(!delivery.takes_receipt(&other));
        let writes = kani::any::<bool>();
        if writes {
            assert!(delivery.takes_receipt(&ann));
            assert!(!delivery.takes_receipt(&old));
        }
        assert!(delivery.awaiting_collection().as_ref() == Some(&old));
        assert!(!delivery.takes_receipt(&ann));
        delivery.resolve(&other, Owner::Previous, |_, _| unreachable!());
        assert!(delivery.who() == Some(who));
        assert!(!delivery.available(&ann) && delivery.available(&bea));
        assert!(delivery.skips(who) && !delivery.skips(partner));
        delivery.resolve(&ann, Owner::Previous, |held, save| {
            assert!(held.who() == Some(who) && !held.available(&old));
            assert!(save.is_none());
        });
        assert!(!delivery.skips(who) && !delivery.skips(partner));
        assert!(delivery.who().is_none() && delivery.available(&old));
        assert!(delivery.0.is_none());
        kani::cover!(writes);
        kani::cover!(!writes);
    }

    /// The actual decision to update the world. The token stands for the
    /// saved bytes, which pass through the reservation without inspection.
    #[kani::proof]
    #[kani::unwind(18)]
    fn only_the_winning_receipt_reports_a_change() {
        let who = CharacterId::for_proof();
        let old = Key::of(b"Ann").unwrap();
        let ann = Key::of(b"ANN").unwrap();
        let other = Key::of(b"Val").unwrap();
        let mut held = HeldNames::<u8>::default();
        assert!(held.collecting(who, &old));

        let writes = kani::any::<bool>();
        if writes {
            assert!(held.takes_receipt(&ann));
        }
        let file = match kani::any::<u8>() {
            0 => InFile::This,
            1 => InFile::Last,
            _ => InFile::Unknown,
        };
        let spelling: u8 = kani::any();
        let token: u8 = kani::any();
        held.remember(file, token, |_| match spelling {
            0 => b"ANN",
            1 => b"Val",
            _ => b"1nn",
        });
        // A report for someone else must not replace the first save.
        held.remember(InFile::Unknown, !token, |_| b"Val");
        assert!(held.awaiting_collection().as_ref() == Some(&old));
        let mut reported = None;
        held.resolve(&other, Owner::Transferred, |_, _| unreachable!());
        assert!(reported.is_none());
        assert!(held.who() == Some(who) && !held.available(&old));
        // Retrying the same receipt keeps the pending bytes without
        // reopening the one chance to write them.
        assert!(held.awaiting_collection() == Some(ann));
        assert!(!held.takes_receipt(&old));

        let transferred = kani::any::<bool>();
        let owner = if transferred {
            Owner::Transferred
        } else {
            Owner::Previous
        };
        let mut answered = false;
        held.resolve(&ann, owner, |held, value| {
            assert!(held.who() == Some(who));
            assert!(!held.available(&old));
            reported = value;
            answered = true;
        });
        assert!(answered);
        let pending = writes && file == InFile::Unknown && spelling == 0;
        assert!(reported == (pending && transferred).then_some(token));
        assert!(held.who().is_none() && held.available(&old));
        held.resolve(&old, Owner::Transferred, |_, _| unreachable!());

        kani::cover!(reported.is_some());
        kani::cover!(pending && !transferred);
        kani::cover!(!writes && transferred && file == InFile::Unknown && spelling == 0);
        kani::cover!(writes && transferred && file == InFile::Unknown && spelling == 1);
        kani::cover!(writes && transferred && file == InFile::Unknown && spelling > 1);
        kani::cover!(writes && transferred && file == InFile::This && spelling == 0);
        kani::cover!(writes && transferred && file == InFile::Last && spelling == 0);
    }

    // Both ways of sending see the same sequence of attempts. Observe
    // whose save is held on the way and whether the receipt releases it.
    fn sending(hand: bool) {
        let (who, partner, bystander) = CharacterId::three_for_proof();
        let [old, new, other, ann, bea] = spellings();
        let mut delivery = HeldNames::<u8>::default();
        let recipient = hand.then_some(partner);
        assert!(who != partner && who != bystander && partner != bystander);
        assert!(!delivery.giving(who, &ann, &old, recipient));
        assert!(delivery.giving(who, &ann, &bea, recipient));
        assert!(!delivery.giving(who, &old, &other, None));
        assert!(!delivery.collecting(partner, &new));
        assert!(!delivery.hold(who, &new, &other));
        delivery.answered(&Ok::<(), NotRenamed<()>>(()));
        delivery.resolve(&old, Owner::Previous, |_, _| unreachable!());
        let sent: bool = kani::any();
        let owner = if sent {
            Owner::Transferred
        } else {
            Owner::Previous
        };
        let held = Some(Outcome::Recovering);
        assert!(delivery.delivery_settled(&bea, &ann, owner, |_| unreachable!()) == held);
        assert!(delivery.delivery_settled(&ann, &other, owner, |_| unreachable!()) == held);
        assert!(delivery.delivery_settled(&other, &bea, owner, |_| unreachable!()) == held);
        assert!(delivery.skips(who) && delivery.skips(partner) == hand);
        assert!(!delivery.skips(bystander));

        // Choose any one of the three observers. Every proof checks each
        // role before and after the same settlement, including case changes.
        let role: u8 = kani::any();
        let (before, after, available, may_save) = match role {
            0 => (old, ann, false, false),
            1 => (new, bea, false, !hand),
            _ => (other, other, true, true),
        };
        assert!(delivery.available(&before) == available);
        assert!(delivery.may_save(&before) == may_save);
        assert!(!delivery.takes_receipt(&old) && !delivery.takes_receipt(&new));
        let mut recorded = false;
        let pair = delivery.delivery_settled(&old, &new, owner, |held| {
            assert!(held.skips(who) && held.skips(partner) == hand);
            assert!(!held.skips(bystander));
            recorded = true;
        });
        assert!(recorded == sent);
        assert!(delivery.delivery_settled(&old, &new, owner, |_| unreachable!()) == held);

        // A writable mailbox must not turn a refused pair into a post.
        // Observe the actual fallback used by write_both, even when it fails.
        let writable: bool = kani::any();
        let mut separate = false;
        let result = crate::player::saving::decided(pair, || {
            separate = true;
            writable
        });
        assert!(separate == (hand && !sent));
        assert!((result == Outcome::Written) == (sent || (hand && writable)));
        assert!((result == Outcome::Refused) == (!sent && (!hand || !writable)));
        kani::cover!(sent && recorded && !separate);
        kani::cover!(!sent && writable && separate == hand);
        kani::cover!(!sent && !writable && result == Outcome::Refused);
        assert!(!delivery.skips(who) && !delivery.skips(partner));
        assert!(!delivery.skips(bystander));
        assert!(delivery.available(&after) && delivery.may_save(&after));
        assert!(delivery.0.is_none());
        kani::cover!(role == 0);
        kani::cover!(role == 1);
        kani::cover!(role > 1);
    }

    /// Handing an item to another player holds both saves.
    #[kani::proof]
    #[kani::unwind(18)]
    fn a_delivery_keeps_both_names_until_it_settles() {
        sending(true);
    }

    /// Posting a letter holds the recipient's mailbox but leaves their save free.
    #[kani::proof]
    #[kani::unwind(18)]
    fn a_letter_only_reserves_the_senders_save() {
        sending(false);
    }
}
