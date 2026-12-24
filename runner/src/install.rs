//! The files that [`rules::install`] works on. Nothing else in `tw` writes a save of a player where
//! a server reads it.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use rules::install::{self, Disk, Failed, Installed};

/// NAME and the file that is to take its place. Whoever has one holds the
/// [`DirLock`](crate::runtime::DirLock), or works on files that nobody else knows of.
pub struct Place {
    pub name: PathBuf,
    /// In a folder on the same disk. A save that is made by `tw`, or by the Rust server, is made
    /// right beside NAME.
    pub new: PathBuf,
}

impl Place {
    /// The save of a player, by the name of the file, which has small letters only.
    pub fn of_player(lib: &Path, name: &str) -> Place {
        let folder = lib.join("players.d").join(&name[..1]);
        Place {
            name: folder.join(name),
            new: folder.join(format!("{name}.tmp")),
        }
    }

    /// `new` holds these bytes, and then it is NAME.
    pub fn install(&mut self, save: &[u8]) -> io::Result<Installed> {
        self.told(|disk| install::install(disk, save))
    }

    /// `new` is there already, and becomes NAME.
    pub fn put_in_place(&mut self) -> io::Result<Installed> {
        self.told(install::put_in_place)
    }

    fn told(
        &mut self,
        install: impl FnOnce(&mut Place) -> Result<Installed, Failed<io::Error>>,
    ) -> io::Result<Installed> {
        install(self).map_err(|Failed { step, why }| {
            let what = format!("{step:?} for {}: {why}", self.name.display());
            io::Error::new(why.kind(), what)
        })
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
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&self.new)?;
        match fs::metadata(&self.name) {
            Ok(last) => file.set_permissions(last.permissions()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn write(&mut self, save: &[u8]) -> io::Result<()> {
        OpenOptions::new()
            .write(true)
            .open(&self.new)?
            .write_all(save)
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
