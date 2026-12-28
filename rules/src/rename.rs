//! How a player's save and mail change ownership under one lock.
//! The caller reserves the names through either an answer or recovery.

#[cfg(kani)]
mod proofs;

/// The relation of the old and new paths. Same means two hard links to one
/// regular file. Separate means two distinct regular files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Pair {
    Neither,
    Old,
    New,
    Same,
    Separate,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Intent {
    pub letters: bool,
    pub stale: bool,
}

/// The save under the new name has been flushed, including its folder,
/// before any of the four actions in the middle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Next {
    KeepOld,
    RemoveStale,
    LinkLetters,
    RemoveOldLetters,
    RemoveOldSave,
    KeepNew,
    Stop,
}

impl Intent {
    /// Before each destructive action, inspect both pairs afresh. Callers
    /// flush the destination folder before unlinking the original, also
    /// when a previous process created the destination.
    fn next(self, save: Pair, letters: Pair) -> Next {
        use Next::*;
        use Pair::*;
        let initial = match (self.letters, self.stale) {
            (false, false) => Neither,
            (true, false) => Old,
            (false, true) => New,
            (true, true) => Separate,
        };
        let finished = if self.letters { New } else { Neither };
        match save {
            Old if letters == initial => KeepOld,
            New if letters == finished => KeepNew,
            Same if letters == finished => RemoveOldSave,
            Same if self.stale && letters == initial => RemoveStale,
            Same if self.letters && letters == Old => LinkLetters,
            Same if self.letters && letters == Same => RemoveOldLetters,
            _ => Stop,
        }
    }
}

/// Both names remain out of use until the caller has one of these answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[must_use]
pub enum Name {
    Former,
    Latter,
}

/// Inspect the state of both pairs before any change, including the first one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    pub save: Pair,
    pub mail: Pair,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum File {
    Save,
    Mail,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Former,
    Latter,
}

/// All operations are under one exclusive lock, on one fixed pair of validated names.
/// Failures may come after a change took effect. In particular neither an error nor
/// an absent name says that a change cannot come back after power loss.
pub trait Locked {
    type Key: Eq;
    type Error;

    /// The two checked names, in order, for the duration of this operation.
    fn names(&self) -> (&Self::Key, &Self::Key);

    /// A complete record, or none. Check the names and flush the parent before
    /// returning, including in the case of absence.
    fn marked(&mut self) -> Result<Option<Pending<Self::Key>>, Self::Error>;
    /// Use the ordinary durable install. The staging file has no authority.
    fn begin(&mut self, plan: &Pending<Self::Key>) -> Result<(), Self::Error>;
    /// Ordinary durable removal. Also flush the parent on a previous unlink.
    fn end(&mut self) -> Result<(), Self::Error>;

    /// Reject anything other than regular files or absent names.
    fn found(&mut self) -> Result<Found, Self::Error>;
    /// One no-replace hard link from the former to the latter name.
    fn link(&mut self, file: File) -> Result<(), Self::Error>;
    fn flush(&mut self, file: File, side: Side) -> Result<(), Self::Error>;
    /// Ordinary durable removal.
    fn remove(&mut self, file: File, side: Side) -> Result<(), Self::Error>;
}

/// Every error must keep both names out of use until recovery returns an answer.
/// Preserve the first failure if a second attempt ends in doubt too.
#[derive(Debug, PartialEq, Eq)]
pub enum Halt<E> {
    Io(E),
    OtherRecord,
    Unexpected(Found),
}

/// One unfinished change. Its own slot is separate from all player and mail files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pending<K> {
    pub from: K,
    pub to: K,
    pub mail: Intent,
}

impl<K: Eq> Pending<K> {
    /// Only a new request can infer the initial ownership. On restart use the record.
    pub fn for_move(from: K, to: K, initial: Found) -> Option<Self> {
        if from == to || initial.save != Pair::Old || initial.mail == Pair::Same {
            return None;
        }
        Some(Self {
            from,
            to,
            mail: Intent {
                letters: matches!(initial.mail, Pair::Old | Pair::Separate),
                stale: matches!(initial.mail, Pair::New | Pair::Separate),
            },
        })
    }

    /// Neither a different pair nor a change of capitals alone can move anything.
    fn owns<D: Locked<Key = K>>(&self, disk: &D) -> bool {
        self.from != self.to && {
            let (from, to) = disk.names();
            from == &self.from && to == &self.to
        }
    }

    fn choose(&self, found: Found) -> Next {
        self.mail.next(found.save, found.mail)
    }

    /// The caller has just validated a free name, original save, both mailbox
    /// locations, old and new parent folders, and the absence of competing saves.
    /// Only this first call can publish the latter name.
    pub fn change<D: Locked<Key = K>>(&self, disk: &mut D) -> Result<Name, Halt<D::Error>> {
        if !self.owns(disk) || disk.marked().map_err(Halt::Io)?.is_some() {
            return Err(Halt::OtherRecord);
        }
        let found = disk.found().map_err(Halt::Io)?;
        if self.choose(found) != Next::KeepOld {
            return Err(Halt::Unexpected(found));
        }
        disk.begin(self).map_err(Halt::Io)?;
        disk.link(File::Save).map_err(Halt::Io)?;
        self.finish(disk)
    }

    /// Called with the exact plan that was published, or the one the caller
    /// just attempted. Recovery never publishes the latter name.
    pub fn resume<D: Locked<Key = K>>(&self, disk: &mut D) -> Result<Name, Halt<D::Error>> {
        if !self.owns(disk) {
            return Err(Halt::OtherRecord);
        }
        match disk.marked().map_err(Halt::Io)? {
            Some(plan) if &plan == self => self.finish(disk),
            Some(_) => Err(Halt::OtherRecord),
            // Interrupted publication, or interrupted retirement. Never create
            // or remove a name without the record.
            None => {
                let found = disk.found().map_err(Halt::Io)?;
                match self.choose(found) {
                    Next::KeepOld => Ok(Name::Former),
                    Next::KeepNew => Ok(Name::Latter),
                    _ => Err(Halt::Unexpected(found)),
                }
            }
        }
    }

    fn finish<D: Locked<Key = K>>(&self, disk: &mut D) -> Result<Name, Halt<D::Error>> {
        use File::*;
        use Halt::Io;
        use Next::*;
        use Side::*;

        // Only a durable new name allows the mail to move. A durable absence
        // allows cancellation, also after a link failed with an uncertain result.
        disk.flush(Save, Latter).map_err(Io)?;
        // At most four changes, followed by one final inspection.
        let mut left = 4;
        loop {
            let found = disk.found().map_err(Io)?;
            let action = self.choose(found);
            match action {
                KeepOld => {
                    disk.end().map_err(Io)?;
                    return Ok(Name::Former);
                }
                KeepNew => {
                    disk.flush(Save, Former).map_err(Io)?;
                    disk.end().map_err(Io)?;
                    return Ok(Name::Latter);
                }
                _ if left == 0 => return Err(Halt::Unexpected(found)),
                RemoveStale => disk.remove(Mail, Latter).map_err(Io)?,
                LinkLetters => {
                    // A stale unlink may have succeeded but its flush failed.
                    if self.mail.stale {
                        disk.flush(Mail, Latter).map_err(Io)?;
                    }
                    disk.link(Mail).map_err(Io)?;
                }
                RemoveOldLetters => {
                    disk.flush(Mail, Latter).map_err(Io)?;
                    disk.remove(Mail, Former).map_err(Io)?;
                }
                RemoveOldSave => {
                    // On replay, flush even if the previous attempt reached
                    // the unlink but failed to settle that folder.
                    if self.mail.letters {
                        disk.flush(Mail, Former).map_err(Io)?;
                    } else if self.mail.stale {
                        disk.flush(Mail, Latter).map_err(Io)?;
                    }
                    disk.remove(Save, Former).map_err(Io)?;
                }
                Stop => return Err(Halt::Unexpected(found)),
            }
            left -= 1;
        }
    }
}
