//! The files that [`rules::install`] works on. Nothing else in `tw` writes a save of a player where
//! a server reads it.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, fchown};
use std::path::{Path, PathBuf};

use rules::install::{self, Disk, Failed, Installed};

/// NAME and the file that is to take its place. Whoever has one holds the
/// [`DirLock`](crate::runtime::DirLock), or works on files that nobody else knows of.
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
        match fs::remove_file(&self.new) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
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
        let folder = self.name.parent().expect("a file is in a folder");
        File::open(folder)?.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn nobody_else_reads_the_first_save_of_a_character() {
        let tmp = TempDir::new("install");
        fs::create_dir_all(tmp.path().join("players.d/z")).unwrap();
        let mut place = Place::of_player(tmp.path(), "zed");
        let _ = place.install(b"the hash of a password").unwrap();
        let mode = fs::metadata(&place.name).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
}
