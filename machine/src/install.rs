//! The files that [`rules::install`] works on. Nothing else writes a save of a player where a
//! server reads it, neither `tw` nor the server in Rust, and nothing else of that server takes a file away.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, fchown};
use std::path::{Path, PathBuf};

use rules::install::{self, Disk, Failed, Installed, Removal};

/// A report is an ordinary file. Fail on a symbolic link. Never wait for a pipe reader.
pub const REPORT_FLAGS: i32 = libc::O_NOFOLLOW | libc::O_NONBLOCK;

/// NAME and the file that is to take its place. Whoever has one holds the
/// lock of the folder, which `tw` takes, or works on files that nobody else knows of.
pub struct Place {
    pub name: PathBuf,
    /// In a folder on the same disk. A save that is made by `tw`, or by the Rust server, is made
    /// right beside NAME.
    pub new: PathBuf,
    /// Where the bytes were read from, if they are not new: NAME is as old as that file, and belongs
    /// to whom it belonged. How old a save is decides whether a crash save takes its place.
    pub from: Option<PathBuf>,
}

impl Place {
    /// The save of a player, by the name of the file, which has small letters only.
    pub fn of_player(lib: &Path, name: &str) -> Place {
        let folder = lib.join("players.d").join(&name[..1]);
        Place {
            name: folder.join(name),
            new: folder.join(format!("{name}.tmp")),
            from: None,
        }
    }

    /// `new` holds these bytes, and then it is NAME.
    pub fn install(&mut self, save: &[u8]) -> io::Result<Installed> {
        install::install(self, save).map_err(|Failed { step, why }| {
            let what = format!("{step:?} for {}: {why}", self.name.display());
            io::Error::new(why.kind(), what)
        })
    }

    /// The new file has the permissions of the last one, or all that is known of the one that its
    /// bytes were in.
    fn dress(&self, new: &File) -> io::Result<()> {
        let Some(from) = &self.from else {
            return match fs::metadata(&self.name) {
                Ok(last) => new.set_permissions(last.permissions()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e),
            };
        };
        let from = fs::metadata(from)?;
        give(new, &from)?;
        new.set_permissions(from.permissions())?;
        new.set_modified(from.modified()?)
    }
}

/// `new` belongs to whom `from` belongs. Only root can give a file away: without that it belongs to
/// whoever runs `tw`, as does each save that the server writes.
fn give(new: &File, from: &Metadata) -> io::Result<()> {
    let own = new.metadata()?;
    if (own.uid(), own.gid()) == (from.uid(), from.gid()) {
        return Ok(());
    }
    match fchown(new, Some(from.uid()), Some(from.gid())) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Ok(()),
        done => done,
    }
}

impl Disk for Place {
    type Error = io::Error;

    fn create(&mut self) -> io::Result<()> {
        unless_missing(fs::remove_file(&self.new))?;
        // A save has the hash of a password in it.
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&self.new)
            .map(drop)
    }

    fn write(&mut self, save: &[u8]) -> io::Result<()> {
        let mut new = OpenOptions::new().write(true).open(&self.new)?;
        new.write_all(save)?;
        self.dress(&new)
    }

    fn flush(&mut self) -> io::Result<()> {
        File::open(&self.new)?.sync_all()
    }

    fn swap(&mut self) -> io::Result<()> {
        fs::rename(&self.new, &self.name)
    }

    fn flush_folder(&mut self) -> io::Result<()> {
        flush_folder_of(&self.name)
    }
}

fn flush_folder_of(file: &Path) -> io::Result<()> {
    // Without one it is the topmost folder itself.
    File::open(file.parent().unwrap_or(file))?.sync_all()
}

/// There is no such file any more, also after a loss of power. True if the unlink found a file.
/// A missing name still needs the flush. A previous attempt may have unlinked it and failed there.
pub fn remove(file: &Path) -> io::Result<bool> {
    let mut removal = ToRemove {
        file,
        existed: false,
    };
    install::remove(&mut removal)?;
    Ok(removal.existed)
}

struct ToRemove<'a> {
    file: &'a Path,
    existed: bool,
}

impl Removal for ToRemove<'_> {
    type Error = io::Error;

    fn unlink(&mut self) -> io::Result<()> {
        let unlinked = fs::remove_file(self.file);
        self.existed = unlinked.is_ok();
        unless_missing(unlinked)
    }

    /// Without the folder there is no file in it.
    fn flush_unlinked(&mut self) -> io::Result<()> {
        unless_missing(flush_folder_of(self.file))
    }
}

fn unless_missing(done: io::Result<()>) -> io::Result<()> {
    match done {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}
