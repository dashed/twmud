//! The in-memory disk keeps receipts through a simulated restart.
//! mark is part of the one atomic replacement in New::swap. It is not
//! inferred from a byte comparison with an older save.

use game::last_corpse::transfer::{Movement, Request, ResultOf};
use rules::install::collection::{Owner, Unfinished, finish, publish, retry};
use rules::install::handover::{Files as Exchange, Pair};
use rules::install::install;

use super::{BROKEN, Files};
use crate::corpse::COPY;
use crate::mail::save_of;

type Reason = &'static str;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Receipt {
    target: String,
    next: Vec<u8>,
    source: String,
    before: Vec<u8>,
    after: Option<Vec<u8>>,
    published: bool,
    completed: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Mark {
    Target,
    Source,
}

impl Receipt {
    pub(super) fn replaced(&mut self, mark: Mark, name: &str, bytes: &[u8]) {
        match mark {
            Mark::Target => {
                assert_eq!(name, self.target);
                self.next = bytes.to_vec();
                self.published = true;
            }
            Mark::Source => {
                assert_eq!(name, self.source);
                self.completed = true;
            }
        }
    }

    fn consistent(&self, files: &Files) -> Result<(), Reason> {
        if files.is_killed
            || files.unreadable.contains(&self.target)
            || files.unreadable.contains(&self.source)
            || self.published && files.all.get(&self.target) != Some(&self.next)
        {
            return Err(BROKEN);
        }
        let source = if self.completed {
            self.after.as_ref()
        } else {
            Some(&self.before)
        };
        if files.all.get(&self.source) != source {
            return Err(BROKEN);
        }
        Ok(())
    }
}

struct Pending<'a>(&'a mut Files);

impl Pending<'_> {
    fn write(&mut self, mark: Mark, name: String, bytes: &[u8]) -> Result<(), Reason> {
        let mut disk = self.0.new_file(name);
        disk.mark = Some(mark);
        let _ = install(&mut disk, bytes).map_err(|failed| failed.why)?;
        Ok(())
    }

    fn receipt(&self) -> Result<&Receipt, Reason> {
        self.0.copy_receipt.as_ref().ok_or(BROKEN)
    }

    fn settle(&mut self, installed: bool) -> Result<Owner, Unfinished<Reason, Reason>> {
        let mut pair = Pair(Pending(&mut *self.0));
        finish(&mut pair, installed).or_else(|first| retry(&mut pair, installed, &first))
    }
}

impl Exchange for Pending<'_> {
    type Error = Reason;

    fn stage(&mut self) -> Result<(), Reason> {
        self.receipt()?.consistent(self.0)
    }

    fn commit(&mut self) -> Result<(), Reason> {
        let order = self.receipt()?;
        let (target, bytes) = (order.target.clone(), order.next.clone());
        self.write(Mark::Target, target, &bytes)
    }

    fn committed(&mut self) -> Result<bool, Reason> {
        let order = self.receipt()?;
        order.consistent(self.0)?;
        Ok(order.published)
    }

    fn giver_saved(&mut self) -> Result<bool, Reason> {
        let order = self.receipt()?;
        order.consistent(self.0)?;
        Ok(order.completed)
    }

    fn recipient(&mut self) -> Result<(), Reason> {
        self.committed()?.then_some(()).ok_or(BROKEN)
    }

    fn giver(&mut self) -> Result<(), Reason> {
        let order = self.receipt()?;
        order.consistent(self.0)?;
        let (source, after) = (order.source.clone(), order.after.clone());
        if let Some(bytes) = after {
            self.write(Mark::Source, source, &bytes)?;
        } else {
            let removed = self.0.delete(&source);
            if !self.0.all.contains_key(&source) {
                self.0.copy_receipt.as_mut().ok_or(BROKEN)?.completed = true;
            }
            removed?;
        }
        self.giver_saved()?.then_some(()).ok_or(BROKEN)
    }

    fn forget_recipient(&mut self) -> Result<(), Reason> {
        let order = self.receipt()?;
        order.consistent(self.0)?;
        (order.published == order.completed)
            .then_some(())
            .ok_or(BROKEN)
    }

    fn forget_decision(&mut self) -> Result<(), Reason> {
        self.0.copy_receipt = None;
        Ok(())
    }
}

impl Files {
    pub(crate) fn free_name(&self, key: &str) -> Result<(), Reason> {
        let Some(pending) = &self.copy_receipt else {
            return Ok(());
        };
        let save = crate::mail::save_for_mailbox(key);
        let key = save.as_deref().unwrap_or(key);
        if pending.target == key || pending.source == key {
            return Err(BROKEN);
        }
        Ok(())
    }

    pub(crate) fn finish_owed(
        &mut self,
        due: game::last_corpse::transfer::Cleanup,
    ) -> game::last_corpse::transfer::Readiness<Reason> {
        use game::last_corpse::transfer::Readiness;

        let Some(order) = self.copy_receipt.as_ref() else {
            return Readiness::Changed;
        };
        let Some(name) = order.target.strip_prefix("save/") else {
            return Readiness::Changed;
        };
        if !order.published
            || order.source != COPY
            || name != due.name().as_str()
            || order.consistent(self).is_err()
        {
            return Readiness::Changed;
        }
        match Pending(self).settle(true) {
            Ok(Owner::Transferred) => Readiness::Clear,
            Err(Unfinished::Action(_)) => Readiness::Due,
            _ => Readiness::Failed(BROKEN),
        }
    }

    pub(crate) fn resume_corpse(&mut self) -> Result<(), Reason> {
        if self.copy_receipt.is_some() {
            Pending(self).settle(false).map_err(|_| BROKEN)?;
        }
        Ok(())
    }

    pub(crate) fn copy_transfer(&mut self, order: Request<'_>) -> ResultOf<Reason> {
        let (name, bytes) = order.image();
        let player = save_of(name.as_str());
        let installed = match order.movement() {
            Movement::Continue => {
                let Some(owed) = self.copy_receipt.as_ref() else {
                    return ResultOf::Interrupted(BROKEN);
                };
                if !owed.published
                    || owed.completed
                    || owed.target != player
                    || owed.source != COPY
                    || owed.consistent(self).is_err()
                {
                    return ResultOf::Interrupted(BROKEN);
                }
                if let Err(why) = Pending(self).write(Mark::Target, player, bytes) {
                    return ResultOf::Interrupted(why);
                }
                true
            }
            start => {
                if self.copy_receipt.is_some() {
                    return ResultOf::Interrupted(BROKEN);
                }
                let (target, next, source, after) = match start {
                    Movement::Death(image) => (COPY.to_owned(), *image, player, Some(bytes)),
                    Movement::Pickup {
                        previous,
                        remaining,
                    } => {
                        if self.all.get(COPY).map(Vec::as_slice) != Some(*previous) {
                            return ResultOf::Previous(BROKEN);
                        }
                        (player, bytes, COPY.to_owned(), *remaining)
                    }
                    Movement::Continue => unreachable!(),
                };
                let Some(before) = self.all.get(&source).cloned() else {
                    return ResultOf::Previous(BROKEN);
                };
                self.copy_receipt = Some(Receipt {
                    target,
                    next: next.to_vec(),
                    source,
                    before,
                    after: after.map(<[u8]>::to_vec),
                    published: false,
                    completed: false,
                });
                publish(&mut Pair(Pending(&mut *self))).is_ok()
            }
        };
        match Pending(&mut *self).settle(installed) {
            Ok(Owner::Transferred) => ResultOf::Settled,
            Ok(Owner::Previous) => ResultOf::Previous(BROKEN),
            Err(Unfinished::Action(_))
                if self.copy_receipt.as_ref().is_some_and(|owed| {
                    owed.source == COPY
                        && owed.published
                        && !owed.completed
                        && owed.consistent(self).is_ok()
                }) =>
            {
                ResultOf::Owed
            }
            Err(_) => ResultOf::Interrupted(BROKEN),
        }
    }
}
