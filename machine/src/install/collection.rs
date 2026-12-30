//! A save made while collecting letters. Its private name outside the
//! player folders is the receipt. Before the swap it cannot be promoted
//! by ordinary recovery. After the swap the two links identify the exact
//! save that has the items, even if removing the letters was interrupted.
//! The caller holds the library lock from the start until settlement.

use std::io;
use std::path::{Path, PathBuf};

use rules::install::collection::{self, Owner, Transfer, Unfinished};
use rules::install::{Disk, RemovalError};
use rules::name::FileName;

use super::link::{self, Candidate, unexpected};
use super::{OnDisk, Place, remove_step};

const PREFIX: &str = ".receiving-";

/// This private file has no authority by itself, even if writing it
/// finished. Only a link to the installed save authorizes collection.
pub struct Receipt {
    player: Candidate,
    mail: PathBuf,
}

impl Receipt {
    pub fn for_player(lib: &Path, name: &FileName) -> Self {
        let place = Place::player(lib, name.leaf());
        let mut leaf = std::ffi::OsString::from(PREFIX);
        leaf.push(name.leaf());
        let private = lib.join("players.d").join(leaf);
        let player = Candidate::new(place, private, "receiving");
        Self {
            player,
            mail: lib.join(name.mail()),
        }
    }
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
        self.player.saved()
    }

    fn complete(&mut self) -> Result<(), RemovalError<io::Error>> {
        remove_step(&self.mail).map(drop)
    }

    fn retire(&mut self) -> io::Result<()> {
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

pub(super) fn pending(lib: &Path) -> io::Result<Option<FileName>> {
    link::marker(lib, PREFIX, link::name)
}

/// Under the lock, before normal save recovery and any admission.
pub fn resume(
    lib: &Path,
    check: impl FnOnce(&FileName, &Path) -> io::Result<()>,
    check_mail: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Option<Owner>> {
    let Some(name) = pending(lib)? else {
        return Ok(None);
    };
    super::rename::no_pending_move(lib)?;
    // A competing save could replace the one proving collection
    // after the mailbox has gone. Preserve both until review.
    super::rename::no_other_saves(lib, &name, None)?;
    let mut disk = Receipt::for_player(lib, &name);
    // A receipt still being written may contain only a prefix. It never
    // authorizes removal. Check the installed image under the same lock.
    let installed = disk.player.saved()?;
    if installed {
        check(&name, &disk.player.place.name)?;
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
