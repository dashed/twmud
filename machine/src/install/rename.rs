//! Moving a save and the letters for it. The caller has the exclusive lock of
//! this library throughout. No concurrent changes may be made to either name.

use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::{OnDisk, Place, flush_folder_of, remove};
use rules::name::FileName;
use rules::rename::{File, Found, Halt, Intent, Locked, Name, Pair, Pending, Side};

const MARK: &str = ".name-change";
const BYTES: usize = 2 + 2 * FileName::LONGEST;

fn missing() -> io::Error {
    io::Error::from_raw_os_error(libc::ENOENT)
}

fn unexpected() -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        "unexpected files during a name change",
    )
}

type Request = Pending<FileName>;

/// A version, flags and two canonical names, right-padded with zero.
/// This record is neither a save nor a mailbox.
fn bytes(plan: &Request) -> [u8; BYTES] {
    let mut out = [0; BYTES];
    out[0] = 1;
    out[1] = u8::from(plan.mail.letters) | (u8::from(plan.mail.stale) << 1);
    let mut start = 2;
    for name in [&plan.from, &plan.to] {
        let bytes = name.as_bytes();
        out[start..start + bytes.len()].copy_from_slice(bytes);
        start += FileName::LONGEST;
    }
    out
}

fn read(record: [u8; BYTES]) -> io::Result<Request> {
    let field = |s: &[u8]| {
        let used = s.iter().position(|c| *c == 0).unwrap_or(s.len());
        FileName::of(&s[..used]).ok_or_else(unexpected)
    };
    let (old, new) = record[2..].split_at(FileName::LONGEST);
    let plan = Request {
        from: field(old)?,
        to: field(new)?,
        mail: Intent {
            letters: record[1] & 1 != 0,
            stale: record[1] & 2 != 0,
        },
    };
    if plan.from == plan.to || bytes(&plan) != record {
        return Err(unexpected());
    }
    Ok(plan)
}

fn metadata(path: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(why) if why.kind() == ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    }
}

/// Parent folders inside the locked library must be ordinary directories.
/// An absent mail folder is fine when nobody has any letters to move to it.
fn folder(path: &Path) -> io::Result<Option<Metadata>> {
    match metadata(path)? {
        Some(meta) if !meta.is_dir() => Err(unexpected()),
        other => Ok(other),
    }
}

fn regular(path: &Path) -> io::Result<Option<Metadata>> {
    match metadata(path)? {
        Some(meta) if !meta.is_file() => Err(unexpected()),
        other => Ok(other),
    }
}

fn status(lib: &Path) -> io::Result<Option<Request>> {
    use std::io::Read;
    let path = lib.join(MARK);
    let known = regular(&path)?;
    // A previous attempt can have stopped just after unlinking or publishing.
    flush_folder_of(&path)?;
    let Some(meta) = known else { return Ok(None) };
    if meta.len() != BYTES as u64 || meta.nlink() != 1 {
        return Err(unexpected());
    }
    let mut bytes = [0; BYTES];
    fs::File::open(&path)?.read_exact(&mut bytes)?;
    read(bytes).map(Some)
}

struct Paths<'a> {
    lib: &'a Path,
    old: &'a FileName,
    new: &'a FileName,
}

impl Paths<'_> {
    fn path(&self, file: File, side: Side) -> PathBuf {
        let name = match side {
            Side::Former => self.old,
            Side::Latter => self.new,
        };
        match file {
            File::Save => Place::player(self.lib, name.leaf()).name,
            File::Mail => self.lib.join(name.mail()),
        }
    }

    fn pair(&self, file: File) -> io::Result<Pair> {
        let old = self.path(file, Side::Former);
        let new = self.path(file, Side::Latter);
        let parents = |file: &Path| -> io::Result<Option<Metadata>> {
            let here = file.parent().ok_or_else(unexpected)?;
            folder(here.parent().ok_or_else(unexpected)?)?;
            folder(here)
        };
        let from = parents(&old)?;
        let to = parents(&new)?;
        let a = regular(&old)?;
        let b = regular(&new)?;
        // Both player folders are needed even when one name is gone.
        // Mail folders are optional unless mail must change hands.
        if file == File::Save || a.is_some() {
            let source = from.ok_or_else(missing)?;
            let target = to.ok_or_else(missing)?;
            if source.dev() != target.dev() {
                return Err(io::Error::other("the folders are on different disks"));
            }
        }
        if let (Some(a), Some(b)) = (&a, &b)
            && (a.dev(), a.ino()) == (b.dev(), b.ino())
        {
            return if a.nlink() == 2 {
                Ok(Pair::Same)
            } else {
                Err(unexpected())
            };
        }
        match (
            a.as_ref().map(MetadataExt::nlink),
            b.as_ref().map(MetadataExt::nlink),
        ) {
            (None, None) => Ok(Pair::Neither),
            (Some(1), None) => Ok(Pair::Old),
            (None, Some(1)) => Ok(Pair::New),
            (Some(1), Some(1)) => Ok(Pair::Separate),
            _ => Err(unexpected()),
        }
    }

    /// Leave other recovery decisions to the normal player recovery. A
    /// failed save is not permission to discard a potentially newer copy.
    fn ready(&self) -> io::Result<()> {
        let panic = self.lib.join("panic.d");
        if folder(&panic)?.is_some() {
            flush_folder_of(&panic.join(self.old.leaf()))?;
        }
        for name in [self.old, self.new] {
            let saved = Place::player(self.lib, name.leaf());
            // The previous removal of a temporary save may have failed at
            // the folder flush. Its absence must survive a power loss.
            flush_folder_of(&saved.name)?;
            for other in [
                saved.new,
                saved.name.with_extension("bak"),
                saved.name.with_extension("mended"),
                panic.join(name.leaf()),
            ] {
                if metadata(&other)?.is_some() {
                    return Err(unexpected());
                }
            }
        }
        Ok(())
    }
}

impl Locked for Paths<'_> {
    type Key = FileName;
    type Error = io::Error;

    fn names(&self) -> (&FileName, &FileName) {
        (self.old, self.new)
    }

    fn marked(&mut self) -> io::Result<Option<Request>> {
        status(self.lib)
    }

    fn begin(&mut self, plan: &Request) -> io::Result<()> {
        let mut mark = Place {
            name: self.lib.join(MARK),
            new: self.lib.join(format!("{MARK}.tmp")),
            from: None,
        };
        if regular(&mark.new)?.is_some_and(|meta| meta.nlink() != 1) {
            return Err(unexpected());
        }
        let _ = mark.install(&bytes(plan))?;
        // Never start on the saves unless the same record is readable.
        if self.marked()?.as_ref() != Some(plan) {
            return Err(unexpected());
        }
        Ok(())
    }

    fn end(&mut self) -> io::Result<()> {
        remove(&self.lib.join(MARK)).map(drop)
    }

    fn found(&mut self) -> io::Result<Found> {
        Ok(Found {
            save: self.pair(File::Save)?,
            mail: self.pair(File::Mail)?,
        })
    }

    fn link(&mut self, file: File) -> io::Result<()> {
        fs::hard_link(self.path(file, Side::Former), self.path(file, Side::Latter))
    }

    fn flush(&mut self, file: File, side: Side) -> io::Result<()> {
        flush_folder_of(&self.path(file, side))
    }

    fn remove(&mut self, file: File, side: Side) -> io::Result<()> {
        remove(&self.path(file, side)).map(drop)
    }
}

fn reason(why: Halt<io::Error>) -> io::Error {
    match why {
        Halt::Io(why) => why,
        Halt::OtherRecord => io::Error::other("a different name change is pending"),
        Halt::Unexpected(found) => io::Error::other(format!("unexpected name change: {found:?}")),
    }
}

/// Called before ordinary save recovery. Any error blocks startup.
pub fn resume(lib: &Path) -> io::Result<Option<Name>> {
    let Some(change) = status(lib)? else {
        return Ok(None);
    };
    let mut paths = Paths {
        lib,
        old: &change.from,
        new: &change.to,
    };
    paths.found()?;
    paths.ready()?;
    change.resume(&mut paths).map(Some).map_err(reason)
}

/// The caller must report any errors. Only Changed moves a player,
/// including after an error whose effect is now settled.
#[must_use]
pub enum Answer {
    Taken,
    Changed(Option<io::Error>),
    Kept(io::Error),
}

/// Neither a normal refusal nor a successful switch is established. The
/// caller must prevent either name from being used until recovery, also
/// for crash saves.
#[derive(Debug)]
pub struct Unsettled {
    pub first: io::Error,
    pub again: Option<io::Error>,
}

pub fn change(lib: &Path, old: &FileName, new: &FileName) -> Result<Answer, Unsettled> {
    let mut paths = Paths { lib, old, new };
    match status(lib) {
        Ok(None) => (),
        other => {
            return Err(Unsettled {
                first: other.err().unwrap_or_else(unexpected),
                again: None,
            });
        }
    }
    let before = match paths.found() {
        Ok(found) => found,
        Err(why) => return Ok(Answer::Kept(why)),
    };
    if old == new || matches!(before.save, Pair::Separate | Pair::Same | Pair::New) {
        return Ok(Answer::Taken);
    }
    if before.save == Pair::Neither {
        return Ok(Answer::Kept(missing()));
    }
    let Some(plan) = Pending::for_move(*old, *new, before) else {
        return Ok(Answer::Kept(unexpected()));
    };
    if let Err(why) = paths.ready() {
        return Ok(Answer::Kept(why));
    }
    let first = match plan.change(&mut paths) {
        Ok(Name::Latter) => return Ok(Answer::Changed(None)),
        Ok(Name::Former) => return Ok(Answer::Kept(unexpected())),
        Err(why) => reason(why),
    };
    match plan.resume(&mut paths) {
        Ok(Name::Latter) => Ok(Answer::Changed(Some(first))),
        Ok(Name::Former) => Ok(Answer::Kept(first)),
        Err(again) => Err(Unsettled {
            first,
            again: Some(reason(again)),
        }),
    }
}

/// Move a secondary copy without overwriting a different one. A failure
/// can leave an extra copy. It cannot change who owns the playable save.
pub fn move_copy(from: &Path, to: &Path) -> io::Result<()> {
    let Some(meta) = regular(from)? else {
        return Ok(());
    };
    if meta.nlink() != 1 {
        return Err(unexpected());
    }
    fs::hard_link(from, to)?;
    flush_folder_of(to)?;
    remove(from).map(drop)
}

/// A server started without the runner must never treat an unfinished
/// transaction as two unrelated saves.
pub fn ready(lib: &Path) -> io::Result<()> {
    match status(lib)? {
        None => Ok(()),
        Some(_) => Err(io::Error::other(
            "a name change needs recovery before startup",
        )),
    }
}
