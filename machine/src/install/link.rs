//! A candidate that is published through a second, private link. Keep
//! the original name while recovery needs evidence of the publication.

use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use rules::install::Disk;
use rules::install::collection::{self, ErrorOf, Owner, Transfer};
use rules::name::FileName;

use super::{Place, flush_folder_of, inode, regular, remove};

pub(super) fn unexpected() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "unexpected delivery receipt")
}

pub(super) struct Candidate {
    pub place: Place,
    ordinary: PathBuf,
    alias: PathBuf,
}

enum Location {
    Missing,
    Private { linked: bool },
    Published,
}

impl Candidate {
    pub fn new(mut place: Place, private: PathBuf, extension: &str) -> Self {
        let ordinary = std::mem::replace(&mut place.new, private);
        let alias = place.name.with_extension(extension);
        Self {
            place,
            ordinary,
            alias,
        }
    }

    /// A tombstone is never renamed over the source. Keep its two
    /// links together so staging needs no permission to delete the
    /// old copy. An earlier interrupted write used the ordinary alias.
    pub(super) fn for_removal(&mut self, private: PathBuf) -> io::Result<()> {
        if regular(&self.alias)?.is_none() {
            self.alias = private;
        } else if regular(&private)?.is_some() {
            return Err(unexpected());
        }
        Ok(())
    }

    pub fn create(&mut self) -> io::Result<()> {
        self.vacant()?;
        self.place.create()
    }

    pub fn vacant(&mut self) -> io::Result<()> {
        if regular(&self.place.new)?.is_some() || regular(&self.alias)?.is_some() {
            return Err(unexpected());
        }
        // The separate receipt must respect the same refusal as a normal save.
        super::discard_temporary(&self.ordinary)?;
        self.place.flush_folder()
    }

    /// Prepare a link to this exact private file before a two-file
    /// decision binds the server to publish it.
    pub fn link_from(&mut self, source: &Path) -> io::Result<()> {
        fs::hard_link(source, &self.alias)?;
        flush_folder_of(&self.alias)
    }

    pub fn keep(&self) -> io::Result<()> {
        flush_folder_of(&self.place.new)
    }

    fn location(&mut self) -> io::Result<Location> {
        let marker = regular(&self.place.new)?;
        let alias = regular(&self.alias)?;
        let Some(marker) = marker else {
            return if alias.is_none() {
                Ok(Location::Missing)
            } else {
                Err(unexpected())
            };
        };
        // A failed swap can still have happened. Make the observed name
        // durable before deciding what remains to be done.
        self.place.flush_folder()?;
        let same = |other: &fs::Metadata| inode(other) == inode(&marker);
        let saved = regular(&self.place.name)?.as_ref().is_some_and(same);
        if alias.as_ref().is_some_and(|a| !same(a) || saved)
            || marker.nlink() != 1 + u64::from(saved || alias.is_some())
        {
            return Err(unexpected());
        }
        Ok(if saved {
            Location::Published
        } else {
            Location::Private {
                linked: alias.is_some(),
            }
        })
    }

    pub fn saved(&mut self) -> io::Result<bool> {
        Ok(matches!(self.location()?, Location::Published))
    }

    /// Both links were durable before this decision. If neither the
    /// final name nor the alias identifies it, never republish a stale file.
    pub fn linked_or_saved(&mut self) -> io::Result<bool> {
        match self.location()? {
            Location::Published => Ok(true),
            Location::Private { linked: true } => Ok(false),
            Location::Private { linked: false } | Location::Missing => Err(unexpected()),
        }
    }

    /// Both aliases predate a committed gift or letter. Only after
    /// the giver was published may the private destination be retired.
    pub fn delivery_image(&mut self, given: bool) -> io::Result<&Path> {
        match self.location()? {
            Location::Published => Ok(&self.place.name),
            Location::Private { linked: true } if !given => Ok(&self.place.new),
            Location::Missing if given && regular(&self.place.name)?.is_some() => {
                Ok(&self.place.name)
            }
            _ => Err(unexpected()),
        }
    }

    /// May resume after a link, a swap, or its directory flush.
    pub fn publish(&mut self) -> io::Result<()> {
        match self.location()? {
            Location::Missing => return Err(unexpected()),
            Location::Published => return Ok(()),
            Location::Private { linked: true } => (),
            Location::Private { linked: false } => fs::hard_link(&self.place.new, &self.alias)?,
        }
        Place {
            new: self.alias.clone(),
            name: self.place.name.clone(),
            from: None,
        }
        .swap()
    }

    pub fn retire(&mut self) -> io::Result<()> {
        // A previous attempt can have stopped before flushing either folder.
        remove(&self.alias)?;
        remove(&self.place.new).map(drop)
    }
}

pub(super) type ResultOf<T> = Result<(Owner, Option<ErrorOf<T>>), (ErrorOf<T>, ErrorOf<T>)>;

pub(super) fn settle<T: Transfer>(disk: &mut T, installed: bool) -> ResultOf<T> {
    let first = match collection::finish(disk, installed) {
        Ok(owner) => return Ok((owner, None)),
        Err(why) => why,
    };
    match collection::retry(disk, installed, &first) {
        Ok(owner) => Ok((owner, Some(first))),
        Err(why) => Err((first, why)),
    }
}

pub(super) fn name(bytes: &[u8]) -> io::Result<FileName> {
    let name = FileName::of(bytes).ok_or_else(unexpected)?;
    if name.as_bytes() != bytes {
        return Err(unexpected());
    }
    Ok(name)
}

/// At most one receipt, with a canonical spelling, under the library lock.
pub(super) fn marker<T>(
    lib: &Path,
    prefix: &str,
    read: impl Fn(&[u8]) -> io::Result<T>,
) -> io::Result<Option<T>> {
    let dir = lib.join("players.d");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(why),
    };
    let mut found = None;
    for entry in entries {
        let leaf = entry?.file_name();
        let Some(bytes) = leaf.as_encoded_bytes().strip_prefix(prefix.as_bytes()) else {
            continue;
        };
        if found.replace(read(bytes)?).is_some() {
            return Err(unexpected());
        }
    }
    fs::File::open(dir)?.sync_all()?;
    Ok(found)
}
