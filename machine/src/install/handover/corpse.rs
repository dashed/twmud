//! The new destination is the decision. Its receipt and the previous
//! source remain linked to the exact files until ownership is settled.

use std::io;
use std::path::{Path, PathBuf};

use rules::install::Disk;
use rules::install::handover::{Files, Pair};
use rules::name::FileName;

use super::{Candidate, OnDisk, PREFIX, Place, link, regular, remove, unexpected};
use crate::install::{inode, rename};

/// The copy shared with the original game.
pub const CORPSE: &str = "corpsedata.dat";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Death,
    Taking,
    Empty,
}

pub(in crate::install) struct Receipt {
    player: FileName,
    change: Change,
    retiring: bool,
}

impl Receipt {
    pub(super) fn parse(bytes: &[u8]) -> io::Result<Self> {
        let retired = bytes.strip_prefix(b"done-");
        let mut words = retired.unwrap_or(bytes).splitn(2, |&b| b == b'-');
        let change = match words.next() {
            Some(b"death") => Change::Death,
            Some(b"taking") => Change::Taking,
            Some(b"empty") => Change::Empty,
            _ => return Err(unexpected()),
        };
        let player = link::name(words.next().ok_or_else(unexpected)?)?;
        Ok(Self {
            player,
            change,
            retiring: retired.is_some(),
        })
    }

    pub(super) fn resume(
        self,
        lib: &Path,
        check: impl FnOnce(&FileName, &Path, Option<&Path>) -> io::Result<()>,
    ) -> io::Result<()> {
        rename::no_other_saves(lib, &self.player, None)?;
        let mut files = Exchange::new(lib, &self);
        let installed = self.retiring || files.committed()?;
        if installed {
            // The final receipt can outlive the private source link.
            // Check the two public names in that case, the staged pair otherwise.
            let (from, to) = if self.retiring {
                (&files.source.place.name, &files.target.place.name)
            } else {
                (&files.source.place.new, &files.target.place.new)
            };
            match self.change {
                Change::Death => check(&self.player, from, Some(to))?,
                Change::Taking => check(&self.player, to, Some(from))?,
                Change::Empty => check(&self.player, to, None)?,
            }
        }
        if self.retiring {
            files.target.keep()?;
            return files.forget_decision();
        }
        link::settle(&mut Pair(files), installed)
            .map(drop)
            .map_err(|(a, b)| io::Error::other(format!("{a:?}, then {b:?}")))
    }
}

struct Exchange {
    change: Change,
    source: Candidate,
    target: Candidate,
    previous: PathBuf,
    retired: PathBuf,
}

impl Exchange {
    fn new(lib: &Path, receipt: &Receipt) -> Self {
        let players = lib.join("players.d");
        let tag = match receipt.change {
            Change::Death => "death",
            Change::Taking => "taking",
            Change::Empty => "empty",
        };
        let mark = |state: &str| {
            let mut leaf = std::ffi::OsString::from(format!("{PREFIX}{state}{tag}-"));
            leaf.push(receipt.player.leaf());
            players.join(leaf)
        };
        let retired = mark("done-");
        let active = if receipt.retiring {
            retired.clone()
        } else {
            mark("")
        };
        let player = Place::player(lib, receipt.player.leaf());
        let corpse = Place::ordinary(lib.join(CORPSE));
        let (source, target) = if receipt.change == Change::Death {
            (player, corpse)
        } else {
            (corpse, player)
        };
        Self {
            change: receipt.change,
            source: Candidate::new(source, players.join(".residual"), "leaving"),
            target: Candidate::new(target, active, "taking"),
            previous: players.join(".owner"),
            retired,
        }
    }

    fn same_source(&self) -> io::Result<()> {
        let previous = regular(&self.previous)?.ok_or_else(unexpected)?;
        let current = regular(&self.source.place.name)?.ok_or_else(unexpected)?;
        if inode(&current) != inode(&previous) {
            return Err(unexpected());
        }
        Ok(())
    }
}

impl Files for Exchange {
    type Error = io::Error;

    fn stage(&mut self) -> io::Result<()> {
        Err(unexpected())
    }

    fn commit(&mut self) -> io::Result<()> {
        Err(unexpected())
    }

    fn committed(&mut self) -> io::Result<bool> {
        // The link to the original source comes after the target alias.
        // Its presence rules out an unlinked, partly prepared target.
        self.target.keep()?;
        let anchored = regular(&self.previous)?.is_some();
        let published = if anchored {
            self.target.linked_or_saved()?
        } else {
            self.target.saved()?
        };
        if published {
            if !anchored {
                return Err(unexpected());
            }
            // No later step can invent a lost source candidate.
            self.giver_saved()?;
        } else {
            if self.source.saved()? {
                return Err(unexpected());
            }
            if anchored {
                self.same_source()?;
            }
        }
        Ok(published)
    }

    fn giver_saved(&mut self) -> io::Result<bool> {
        let saved = self.source.linked_or_saved()?;
        if self.change == Change::Empty {
            let tombstone = regular(&self.source.place.new)?.ok_or_else(unexpected)?;
            if saved || tombstone.len() != 0 {
                return Err(unexpected());
            }
            // linked_or_saved flushed the source directory even when
            // a previous unlink stopped before its own directory flush.
            if regular(&self.source.place.name)?.is_none() {
                return Ok(true);
            }
        } else if saved {
            return Ok(true);
        }
        self.same_source()?;
        Ok(false)
    }

    fn recipient(&mut self) -> io::Result<()> {
        if !self.target.linked_or_saved()? {
            return Err(unexpected());
        }
        Ok(())
    }

    fn giver(&mut self) -> io::Result<()> {
        self.same_source()?;
        if self.change == Change::Empty {
            return remove(&self.source.place.name).map(drop);
        }
        self.source.publish()?;
        self.source.place.flush_folder()
    }

    fn forget_recipient(&mut self) -> io::Result<()> {
        // Move to a cleanup-only receipt before dropping either proof of
        // identity. A failed rename may have happened. Check again on retry.
        if self.target.place.new != self.retired {
            if regular(&self.target.place.new)?.is_some() {
                if !self.target.saved()? {
                    // An abandoned attempt keeps its active receipt
                    // until the very last unlink. Recovery can still
                    // observe the old owner at every intermediate cut.
                    return self.target.keep();
                }
                let active = &self.target.place.new;
                if regular(&self.retired)?.is_some() {
                    return Err(unexpected());
                }
                Place {
                    name: self.retired.clone(),
                    new: active.clone(),
                    from: None,
                }
                .swap()?;
            }
            self.target.place.new = self.retired.clone();
        }
        self.target.keep()
    }

    fn forget_decision(&mut self) -> io::Result<()> {
        // Reject unrelated aliases before taking any private link away.
        let sent = self.source.saved()?;
        let received = self.target.saved()?;
        if self.target.place.new == self.retired && regular(&self.retired)?.is_some() {
            // The final receipt still identifies the new destination.
            // Source links go first, so their absence can be legitimate.
            let previous = regular(&self.previous)?;
            let staged = regular(&self.source.place.new)?;
            let source = regular(&self.source.place.name)?;
            if !received || (previous.is_some() && staged.is_none()) {
                return Err(unexpected());
            }
            match self.change {
                Change::Empty => {
                    if source.is_some() || sent || staged.is_some_and(|file| file.len() != 0) {
                        return Err(unexpected());
                    }
                }
                Change::Death | Change::Taking => {
                    let current = source.ok_or_else(unexpected)?;
                    if sent != staged.is_some()
                        || previous.is_some_and(|old| inode(&old) == inode(&current))
                    {
                        return Err(unexpected());
                    }
                }
            }
        } else if sent || received {
            return Err(unexpected());
        }
        remove(&self.previous)?;
        self.source.retire()?;
        self.target.retire()
    }
}
