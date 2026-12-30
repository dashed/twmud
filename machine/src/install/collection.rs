//! A save made while collecting letters. Its private name outside the
//! player folders is the receipt. Before the swap it cannot be promoted
//! by ordinary recovery. After the swap the two links identify the exact
//! save that has the items, even if removing the letters was interrupted.
//! The caller holds the library lock from the start until settlement.

use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use rules::install::collection::{self, Owner, Transfer, Unfinished};
use rules::install::{Disk, RemovalError};
use rules::name::FileName;

use super::link::{self, Candidate, unexpected};
use super::{OnDisk, Place, inode, regular, remove, remove_step};

const PREFIX: &str = ".receiving-";

/// This private file has no authority by itself, even if writing it
/// finished. Only a link to the installed save authorizes collection.
pub struct Receipt {
    player: Candidate,
    mail: PathBuf,
    // Collection after a pickup uses the same published player. The
    // link holds the exact mailbox until its own removal is durable.
    pin: Option<PathBuf>,
}

impl Receipt {
    pub fn for_player(lib: &Path, name: &FileName) -> Self {
        Self::at(lib, name, false)
    }

    fn at(lib: &Path, name: &FileName, pickup: bool) -> Self {
        let place = Place::player(lib, name.leaf());
        let mut leaf = std::ffi::OsString::from(PREFIX);
        if pickup {
            leaf.push("pickup-");
        }
        leaf.push(name.leaf());
        let private = lib.join("players.d").join(leaf);
        let player = Candidate::new(place, private, "receiving");
        Self {
            player,
            mail: lib.join(name.mail()),
            pin: pickup.then(|| pin(lib)),
        }
    }

    pub(super) fn after_pickup(lib: &Path, name: &FileName) -> Self {
        Self::at(lib, name, true)
    }

    /// Only a new handoff can pin this mailbox. A partial trailing
    /// envelope is still part of the exact bytes that were read.
    pub(super) fn stage(&mut self, letters: &[u8]) -> io::Result<()> {
        self.player.vacant()?;
        let pin = self.pin.as_ref().ok_or_else(unexpected)?;
        let prior = regular(&self.mail)?.ok_or_else(unexpected)?;
        if letters.is_empty() || prior.nlink() != 1 || prior.len() != letters.len() as u64 {
            return Err(unexpected());
        }
        fs::hard_link(&self.mail, pin)?;
        super::flush_folder_of(pin)?;
        self.pinned(false)?;
        if fs::read(pin)? != letters {
            return Err(unexpected());
        }
        Ok(())
    }

    /// The public name can disappear only after the handoff. A
    /// replacement, even one containing the same letters, is not ours.
    fn pinned(&self, removed: bool) -> io::Result<()> {
        let path = self.pin.as_ref().ok_or_else(unexpected)?;
        match (regular(&self.mail)?, regular(path)?) {
            (Some(current), Some(old)) if inode(&current) == inode(&old) && old.nlink() == 2 => {
                Ok(())
            }
            (None, Some(old)) if removed && old.nlink() == 1 => Ok(()),
            (None, None) if removed => Ok(()),
            _ => Err(unexpected()),
        }
    }

    pub(super) fn before_handoff(&self, installed: bool) -> io::Result<&Path> {
        let pin = self.pin.as_ref().ok_or_else(unexpected)?;
        if installed || regular(pin)?.is_some() {
            self.pinned(false)?;
        }
        Ok(&self.mail)
    }

    /// No published save, so only our private link can go.
    pub(super) fn abandoned(&self) -> io::Result<()> {
        self.before_handoff(false)?;
        remove(self.pin.as_ref().ok_or_else(unexpected)?).map(drop)
    }

    /// Rename the last receipt itself. The player name is never
    /// used to manufacture a link or as proof of publication.
    pub(super) fn inherit(&mut self, from: &mut Candidate) -> io::Result<()> {
        self.pinned(false)?;
        if from.place.name != self.player.place.name {
            return Err(unexpected());
        }
        if regular(&from.place.new)?.is_some() {
            if !from.saved()? || self.offered()? {
                return Err(unexpected());
            }
            Place {
                name: self.player.place.new.clone(),
                new: from.place.new.clone(),
                from: None,
            }
            .swap()?;
        }
        // Also after a rename whose directory flush was interrupted.
        self.player.keep()?;
        if !self.player.saved()? {
            return Err(unexpected());
        }
        Ok(())
    }

    pub(super) fn offered(&self) -> io::Result<bool> {
        Ok(regular(&self.player.place.new)?.is_some())
    }
}

fn pin(lib: &Path) -> PathBuf {
    lib.join("players.d/.collected-mail")
}

pub(super) fn no_pin(lib: &Path) -> io::Result<()> {
    if regular(&pin(lib))?.is_some() {
        return Err(unexpected());
    }
    Ok(())
}

impl Disk for Receipt {
    type Error = io::Error;

    fn create(&mut self) -> io::Result<()> {
        self.player.create()
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.player.place.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.player.place.flush()
    }

    fn swap(&mut self) -> io::Result<()> {
        collection::publish(self)
    }

    fn flush_folder(&mut self) -> io::Result<()> {
        self.player.place.flush_folder()
    }
}

impl Transfer for Receipt {
    type Error = io::Error;
    type ActionError = RemovalError<io::Error>;

    fn keep_receipt(&mut self) -> io::Result<()> {
        self.player.keep()
    }

    fn publish(&mut self) -> io::Result<()> {
        self.player.publish()
    }

    fn saved(&mut self) -> io::Result<bool> {
        let installed = self.player.saved()?;
        if self.pin.is_some() {
            if !installed {
                return Err(unexpected());
            }
            self.pinned(true)?;
        }
        Ok(installed)
    }

    fn complete(&mut self) -> Result<(), RemovalError<io::Error>> {
        if self.pin.is_some() {
            self.pinned(true).map_err(RemovalError::Unconfirmed)?;
        }
        remove_step(&self.mail).map(drop)
    }

    fn retire(&mut self) -> io::Result<()> {
        if let Some(pin) = &self.pin {
            if regular(&self.mail)?.is_some() {
                return Err(unexpected());
            }
            remove(pin)?;
        }
        self.player.retire()
    }
}

pub type Cause = Unfinished<io::Error>;

/// Preserve a first error even when the immediate retry settles it.
/// If any uncertainty remains only startup may finish the operation.
pub fn settle(
    lib: &Path,
    name: &FileName,
    installed: bool,
) -> Result<(Owner, Option<Cause>), (Cause, Cause)> {
    let mut disk = Receipt::for_player(lib, name);
    collection::settle(&mut disk, installed).map_err(collection::Failures::into_causes)
}

/// Only a confirmed transfer of this player's receipt can authorize
/// this route. Neither a missing marker nor a different save can win.
pub fn settle_pickup(
    lib: &Path,
    name: &FileName,
) -> Result<(Owner, Option<Cause>), (Cause, Cause)> {
    let mut disk = Receipt::after_pickup(lib, name);
    collection::settle(&mut disk, true).map_err(collection::Failures::into_causes)
}

pub(super) fn pending(lib: &Path) -> io::Result<Option<(FileName, Receipt)>> {
    link::marker(lib, PREFIX, |bytes| {
        let after = bytes.strip_prefix(b"pickup-");
        let name = link::name(after.unwrap_or(bytes))?;
        Ok((name, Receipt::at(lib, &name, after.is_some())))
    })
}

/// Under the lock, before normal save recovery and any admission.
pub fn resume(
    lib: &Path,
    check: impl FnOnce(&FileName, &Path) -> io::Result<()>,
    check_mail: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Option<Owner>> {
    let Some((name, mut disk)) = pending(lib)? else {
        no_pin(lib)?;
        return Ok(None);
    };
    if disk.pin.is_none() {
        no_pin(lib)?;
    }
    super::rename::no_pending_move(lib)?;
    // A competing save could replace the one proving collection
    // after the mailbox has gone. Preserve both until review.
    super::rename::no_other_saves(lib, &name, None)?;
    // A receipt still being written may contain only a prefix. It never
    // authorizes removal. Check the installed image under the same lock.
    let installed = disk.saved()?;
    if installed {
        check(&name, &disk.player.place.name)?;
        if let Some(pin) = &disk.pin
            && regular(pin)?.is_some()
        {
            check_mail(pin)?;
        }
    } else if super::regular(&disk.mail)?.is_none() {
        // Collection starts with a mailbox and removes it only after
        // publication. A receipt without either proof may be the last save.
        return Err(unexpected());
    } else {
        check_mail(&disk.mail)?;
    }
    collection::finish(&mut disk, installed)
        .map(Some)
        .map_err(|why| match why {
            Unfinished::Checking(e) | Unfinished::Receipt(_, e) => e,
            Unfinished::MissingReceipt => unexpected(),
            Unfinished::Action(error) => error.cause(),
        })
}
