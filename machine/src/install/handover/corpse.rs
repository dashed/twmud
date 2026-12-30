//! The new destination is the decision. Its receipt and the previous
//! source remain linked to the exact files until ownership is settled.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rules::install::Disk;
use rules::install::handover::{self, Files, Pair};
use rules::name::FileName;

use super::{Blocked, attempt, unexpected};
use super::{Body, Candidate, Finished, OnDisk, PREFIX, Pending, Place, link, regular, remove};
use crate::install::collection as receiving;
use crate::install::{flush_folder_of, inode, ready, rename};

/// The copy shared with the original game.
pub const CORPSE: &str = "corpsedata.dat";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Death,
    Taking,
    Empty,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Preparing,
    Owed,
    Retiring,
}

pub(in crate::install) struct Receipt {
    player: FileName,
    change: Change,
    phase: Phase,
    collecting: bool,
}

fn deletion(lib: &Path) -> PathBuf {
    lib.join("players.d/.deleting")
}

// Only a matching receipt can explain a leftover source alias.
pub(super) fn check_aliases(lib: &Path, order: Option<&super::Order>) -> io::Result<()> {
    let change = match order {
        Some(super::Order::Corpse(r)) => Some(r.change),
        _ => None,
    };
    if change != Some(Change::Empty) && regular(&deletion(lib))?.is_some() {
        return Err(unexpected());
    }
    if !matches!(change, Some(Change::Empty | Change::Taking))
        && regular(&lib.join(CORPSE).with_extension("leaving"))?.is_some()
    {
        return Err(unexpected());
    }
    Ok(())
}

impl Receipt {
    pub(super) fn parse(bytes: &[u8]) -> io::Result<Self> {
        let (phase, rest) = if let Some(rest) = bytes.strip_prefix(b"done-") {
            (Phase::Retiring, rest)
        } else if let Some(rest) = bytes.strip_prefix(b"owed-") {
            (Phase::Owed, rest)
        } else {
            (Phase::Preparing, bytes)
        };
        let mail = rest.strip_prefix(b"collect-");
        let mut words = mail.unwrap_or(rest).splitn(2, |&b| b == b'-');
        let change = match words.next() {
            Some(b"death") => Change::Death,
            Some(b"taking") => Change::Taking,
            Some(b"empty") => Change::Empty,
            _ => return Err(unexpected()),
        };
        if (phase == Phase::Owed && change == Change::Death)
            || (mail.is_some() && (phase == Phase::Owed || change == Change::Death))
        {
            return Err(unexpected());
        }
        let player = link::name(words.next().ok_or_else(unexpected)?)?;
        Ok(Self {
            player,
            change,
            phase,
            collecting: mail.is_some(),
        })
    }

    pub(super) fn resume(
        self,
        lib: &Path,
        check: impl FnOnce(&FileName, &Path, Option<&Path>) -> io::Result<()>,
        check_mail: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        rename::no_other_saves(lib, &self.player, None)?;
        let mut files = Exchange::new(lib, &self)?;
        let retiring = self.phase == Phase::Retiring;
        let owed = self.phase == Phase::Owed;
        // Check the whole save before a receipt can become owed.
        let installed = retiring || owed || files.target.saved()?;
        if let Some(mail) = &files.mail {
            check_mail(mail.before_handoff(installed)?)?;
        } else {
            receiving::no_pin(lib)?;
        }
        if !installed
            && self.change == Change::Empty
            && regular(&files.source.place.new)?.is_some_and(|file| file.len() != 0)
        {
            return Err(unexpected());
        }
        if installed {
            // The final receipt can outlive the private source link.
            // Check the two public names in that case, the staged pair otherwise.
            let from = if retiring {
                &files.source.place.name
            } else {
                &files.source.place.new
            };
            let to = if retiring || owed {
                &files.target.place.name
            } else {
                &files.target.place.new
            };
            match self.change {
                Change::Death => check(&self.player, from, Some(to))?,
                Change::Taking => check(&self.player, to, Some(from))?,
                Change::Empty => check(&self.player, to, None)?,
            }
        }
        // Reconciliation can consume a later save. First establish
        // that this receipt still owns the original cleanup.
        if owed {
            regular(&files.previous)?.ok_or_else(unexpected)?;
            files.giver_saved()?;
        }
        if retiring {
            files.target.keep()?;
            return files.forget_decision();
        }
        rules::install::collection::settle(&mut Pair(files), installed)
            .map(drop)
            .map_err(super::explain)
    }
}

pub(super) fn save(
    lib: &Path,
    player: &FileName,
    bytes: &[u8],
    body: Body<'_>,
) -> Result<Completion, Blocked> {
    let letters = match &body {
        Body::Collecting { letters, .. } => Some(*letters),
        _ => None,
    };
    let (change, source, target, previous) = match body {
        Body::Death(corpse) => (Change::Death, bytes, corpse, None),
        Body::Loot {
            previous,
            remaining,
        }
        | Body::Collecting {
            previous,
            remaining,
            ..
        } => {
            let change = if remaining.is_some() {
                Change::Taking
            } else {
                Change::Empty
            };
            (change, remaining.unwrap_or_default(), bytes, Some(previous))
        }
    };
    let receipt = Receipt {
        player: *player,
        change,
        phase: Phase::Preparing,
        collecting: letters.is_some(),
    };
    // A pending receipt still owns the files. A failed check cannot
    // grant permission to continue with the previous owners.
    ready(lib)?;
    let mut files = Exchange::new(lib, &receipt)?;
    let allowed = files.available(lib, player, previous, source, target);
    files.images = Some((source, target));
    files.letters = letters;
    let mut disk = Pair(files);
    let result = attempt(&mut disk, allowed);
    disk.0.completion(lib, player, result)
}

/// Byte checks are limited to the size of the image the caller supplied.
/// The links establish which file won.
fn matches_image(file: &Path, image: &[u8]) -> io::Result<()> {
    let actual = regular(file)?.ok_or_else(unexpected)?;
    if actual.len() == image.len() as u64 && fs::read(file)? == image {
        Ok(())
    } else {
        Err(unexpected())
    }
}

struct Exchange<'a> {
    images: Option<(&'a [u8], &'a [u8])>,
    letters: Option<&'a [u8]>,
    change: Change,
    source: Candidate,
    target: Candidate,
    previous: PathBuf,
    owed: PathBuf,
    retired: PathBuf,
    mail: Option<receiving::Receipt>,
}

impl Exchange<'_> {
    fn new(lib: &Path, receipt: &Receipt) -> io::Result<Self> {
        let players = lib.join("players.d");
        let tag = match receipt.change {
            Change::Death => "death",
            Change::Taking => "taking",
            Change::Empty => "empty",
        };
        let mark = |state: &str| {
            let mail = if receipt.collecting { "collect-" } else { "" };
            let mut leaf = std::ffi::OsString::from(format!("{PREFIX}{state}{mail}{tag}-"));
            leaf.push(receipt.player.leaf());
            players.join(leaf)
        };
        let retired = mark("done-");
        let owed = mark("owed-");
        let active = match receipt.phase {
            Phase::Preparing => mark(""),
            Phase::Owed => owed.clone(),
            Phase::Retiring => retired.clone(),
        };
        let player = Place::player(lib, receipt.player.leaf());
        let corpse = Place::ordinary(lib.join(CORPSE));
        let (source, target) = if receipt.change == Change::Death {
            (player, corpse)
        } else {
            (corpse, player)
        };
        let mut source = Candidate::new(source, players.join(".residual"), "leaving");
        if receipt.change == Change::Empty {
            source.for_removal(deletion(lib))?;
        }
        Ok(Self {
            change: receipt.change,
            images: None,
            letters: None,
            source,
            target: Candidate::new(target, active, "taking"),
            previous: players.join(".owner"),
            owed,
            retired,
            mail: receipt
                .collecting
                .then(|| receiving::Receipt::after_pickup(lib, &receipt.player)),
        })
    }

    fn temporary(&self) -> PathBuf {
        self.previous.with_file_name(".copying")
    }

    fn available(
        &mut self,
        lib: &Path,
        player: &FileName,
        previous: Option<&[u8]>,
        source: &[u8],
        target: &[u8],
    ) -> io::Result<()> {
        rename::no_other_saves(lib, player, None)?;
        if target.is_empty()
            || source.is_empty() != (self.change == Change::Empty)
            || regular(&self.previous)?.is_some()
            || regular(&Place::ordinary(lib.join(CORPSE)).new)?.is_some()
        {
            return Err(unexpected());
        }
        let _ = regular(&self.temporary())?;
        let _ = regular(&self.target.place.name)?;
        if let Some(copy) = previous {
            matches_image(&self.source.place.name, copy)?;
        } else {
            regular(&self.source.place.name)?.ok_or_else(unexpected)?;
        }
        if self.change != Change::Death {
            self.successor().vacant()?;
        }
        self.target.vacant()?;
        self.source.vacant()
    }

    fn stage_image(&self, name: &Path, bytes: &[u8]) -> io::Result<()> {
        let _ = Place {
            name: name.to_owned(),
            new: self.temporary(),
            from: None,
        }
        .install(bytes)?;
        matches_image(name, bytes)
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

impl Files for Exchange<'_> {
    type Error = io::Error;

    fn stage(&mut self) -> io::Result<()> {
        let (source, target) = self.images.take().ok_or_else(unexpected)?;
        let marker = self.target.place.new.clone();
        self.stage_image(&marker, target)?;
        self.target.link_from(&marker)?;
        fs::hard_link(&self.source.place.name, &self.previous)?;
        flush_folder_of(&self.previous)?;
        let replacement = self.source.place.new.clone();
        self.stage_image(&replacement, source)?;
        self.source.link_from(&replacement)?;
        if let Some(mail) = &mut self.mail {
            mail.stage(self.letters.take().ok_or_else(unexpected)?)?;
        }
        Ok(())
    }

    fn commit(&mut self) -> io::Result<()> {
        self.same_source()?;
        if let Some(mail) = &self.mail {
            mail.before_handoff(true)?;
        }
        if self.source.linked_or_saved()? || self.target.linked_or_saved()? {
            return Err(unexpected());
        }
        // The target swap itself is the decision. committed flushes
        // and checks its inode even when the rename reported failure.
        self.target.publish()
    }

    fn committed(&mut self) -> io::Result<bool> {
        // The link to the original source comes after the target alias.
        // Its presence rules out an unlinked, partly prepared target.
        self.target.keep()?;
        if self.target.place.new == self.owed {
            self.reconcile()?;
        }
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
            if self.change != Change::Death
                && self.mail.is_none()
                && self.target.place.new != self.owed
            {
                // Publication is irreversible only after both directory
                // flushes. No subsequent save is allowed before this.
                if regular(&self.owed)?.is_some() {
                    return Err(unexpected());
                }
                Place {
                    name: self.owed.clone(),
                    new: self.target.place.new.clone(),
                    from: None,
                }
                .swap()?;
                self.target.place.new = self.owed.clone();
                self.target.keep()?;
            }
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
                    if self.target.place.new == self.owed {
                        return Err(unexpected());
                    }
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
        remove(&self.temporary())?;
        remove(&self.previous)?;
        self.source.retire()?;
        if let Some(mail) = &mut self.mail {
            if self.target.place.new == self.retired && (received || mail.offered()?) {
                return mail.inherit(&mut self.target);
            }
            mail.abandoned()?;
        }
        self.target.retire()
    }
}

/// Owed means the new player is durable but the old source cannot yet
/// be retired. Only the same player's next authorized save can replace it.
#[derive(Debug)]
#[must_use]
pub enum Completion {
    Settled(Finished),
    Owed(Owed, Pending),
}

/// A linear capability for the installed player and the exact outstanding
/// cleanup. Open files prevent reusing any of these three inode numbers.
pub struct Owed {
    lib: PathBuf,
    player: FileName,
    change: Change,
    held: handover::Retained<[fs::File; 3]>,
}

impl std::fmt::Debug for Owed {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Owed")
    }
}

impl Owed {
    /// The caller also holds the live character and item generations.
    /// No earlier save can serve as confirmation for this request.
    pub fn continue_corpse_save(
        self,
        player: &FileName,
        bytes: &[u8],
    ) -> Result<Completion, Blocked> {
        if bytes.is_empty() {
            return Err(unexpected().into());
        }
        self.finish(player, Some(bytes))
    }

    /// The player has already been published. This cannot install
    /// another save or acknowledge a new transfer.
    pub fn finish_corpse_save(self, player: &FileName) -> Result<Completion, Blocked> {
        self.finish(player, None)
    }

    fn finish(self, player: &FileName, successor: Option<&[u8]>) -> Result<Completion, Blocked> {
        if self.player != *player {
            return Err(unexpected().into());
        }
        let lib = &self.lib;
        let Some(super::Order::Corpse(receipt)) = super::order_pending(lib)? else {
            return Err(unexpected().into());
        };
        if receipt.player != *player
            || receipt.change != self.change
            || receipt.phase != Phase::Owed
        {
            return Err(unexpected().into());
        }
        rename::no_pending_move(lib)?;
        rename::no_other_saves(lib, player, None)?;
        if crate::install::collection::pending(lib)?.is_some() {
            return Err(unexpected().into());
        }
        let mut files = Exchange::new(lib, &receipt)?;
        for (held, path) in self.held.handles().iter().zip(files.witnesses()) {
            let named = regular(path)?.ok_or_else(unexpected)?;
            if inode(&held.metadata()?) != inode(&named) {
                return Err(unexpected().into());
            }
        }
        if !files.target.linked_or_saved()? || files.giver_saved()? {
            return Err(unexpected().into());
        }
        let mut next = files.successor();
        next.vacant()?;
        if let Some(bytes) = successor {
            let staged = next.place.new.clone();
            files.stage_image(&staged, bytes)?;
            next.link_from(&staged)?;
            next.publish()?;
            if !next.linked_or_saved()? {
                return Err(unexpected().into());
            }
            files.reconcile()?;
        }
        let mut disk = Pair(files);
        let done = super::settle(&mut disk, None);
        disk.0.completion(lib, player, done)
    }
}

impl handover::Cleanup for Exchange<'_> {
    type Error = io::Error;
    type Handles = [fs::File; 3];

    fn player_is_published(&mut self) -> io::Result<bool> {
        self.target.linked_or_saved()
    }

    fn source_is_released(&mut self) -> io::Result<bool> {
        self.giver_saved()
    }

    fn pin_cleanup(&mut self) -> io::Result<Self::Handles> {
        self.target.keep()?;
        let [a, b, c] = self.witnesses();
        Ok([fs::File::open(a)?, fs::File::open(b)?, fs::File::open(c)?])
    }
}

impl Exchange<'_> {
    fn witnesses(&self) -> [&Path; 3] {
        [&self.owed, &self.previous, &self.source.place.new]
    }

    fn completion(
        &mut self,
        lib: &Path,
        player: &FileName,
        result: Result<Finished, Pending>,
    ) -> Result<Completion, Blocked> {
        let pending = match result {
            Ok(done) => return Ok(Completion::Settled(done)),
            Err(why) => why,
        };
        let owed = self.target.place.new == self.owed;
        let Some(held) = handover::retain_pickup(self, &pending.failures, owed)? else {
            return Err(Blocked::Pending(pending));
        };
        let authority = Owed {
            lib: lib.into(),
            player: *player,
            change: self.change,
            held,
        };
        Ok(Completion::Owed(authority, pending))
    }

    fn successor(&self) -> Candidate {
        Candidate::new(
            Place::ordinary(self.target.place.name.clone()),
            self.owed.with_file_name(".successor"),
            "succeeding",
        )
    }

    fn reconcile(&mut self) -> io::Result<()> {
        // Exactly one link must identify the current primary. An old
        // marker never authorizes replacing a third generation.
        let mut next = self.successor();
        if regular(&self.owed)?.is_none() {
            return Err(unexpected());
        }
        match (self.target.saved()?, next.saved()?) {
            (true, false) => {
                if regular(&next.place.new)?.is_some() {
                    next.retire()?;
                }
            }
            (false, true) => {
                Place {
                    name: self.owed.clone(),
                    new: next.place.new,
                    from: None,
                }
                .swap()?;
                self.target.keep()?;
            }
            _ => return Err(unexpected()),
        }
        Ok(())
    }
}
