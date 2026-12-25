//! `DIR/character-backups`: saves that something else has replaced, or that could not be used.
//!
//! The server never reads this directory. It is outside `DIR/lib`, because the server loads
//! almost every file in `players.d` as a player. The files are named `NAME.1`, `NAME.2` and
//! so on, and `tw` never overwrites or deletes one, so there is always a way back:
//!
//! ```sh
//! cp run/character-backups/NAME.N run/lib/players.d/<first letter>/NAME
//! ```
//!
//! Callers hold the directory's [`DirLock`](crate::runtime::DirLock).

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use machine::install::Place;

pub const FOLDER: &str = "character-backups";

/// Keep a copy of `file`, a save of the character `name`, and leave `file` where it is.
/// The copy has reached the disk when this returns, and is dated as the save was.
pub fn copy(dir: &Path, name: &str, file: &Path) -> io::Result<PathBuf> {
    let bytes = fs::read(file)?;
    let saved_at = fs::metadata(file)?.modified()?;
    let folder = folder(dir)?;
    let path = unused(&folder, name);
    let mut copy = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    copy.write_all(&bytes)?;
    copy.set_modified(saved_at)?;
    copy.sync_all()?;
    flush(&folder)?;
    Ok(path)
}

/// [`copy`], unless a copy of `file` with the same contents is kept already: then where that is.
pub fn copy_once(dir: &Path, name: &str, file: &Path) -> io::Result<PathBuf> {
    let bytes = fs::read(file)?;
    let folder = folder(dir)?;
    for entry in fs::read_dir(&folder)? {
        let path = entry?.path();
        let numbered = path.file_name().and_then(|f| f.to_str()).is_some_and(|f| {
            f.strip_prefix(name)
                .and_then(|f| f.strip_prefix('.'))
                .is_some_and(|n| n.parse::<u64>().is_ok())
        });
        if numbered && fs::read(&path)? == bytes {
            // Whoever made it may have been killed before it was on the disk, or its flush failed. So
            // it is made again, and then takes its own place.
            Place {
                name: path.clone(),
                new: folder.join(format!("{name}.new")),
                from: Some(path.clone()),
            }
            .install(&bytes)?;
            return Ok(path);
        }
    }
    copy(dir, name, file)
}

/// Move `file`, a save of the character `name`, out of the game data. It has reached its new place
/// on the disk when this returns.
pub fn set_aside(dir: &Path, name: &str, file: &Path) -> io::Result<PathBuf> {
    let folder = folder(dir)?;
    let path = unused(&folder, name);
    fs::rename(file, &path)?;
    flush(&folder)?;
    Ok(path)
}

/// The names in a folder have reached the disk.
fn flush(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

fn folder(dir: &Path) -> io::Result<PathBuf> {
    let folder = dir.join(FOLDER);
    // Saves hold password hashes.
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    Ok(folder)
}

/// Nothing else picks a name at the same time, because the caller holds the lock.
fn unused(folder: &Path, name: &str) -> PathBuf {
    (1..)
        .map(|n: u64| folder.join(format!("{name}.{n}")))
        .find(|path| fs::symlink_metadata(path).is_err())
        .expect("the numbers do not run out")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn numbers_backups_and_never_reuses_one() {
        let tmp = TempDir::new("backups");
        let (dir, file) = (tmp.path(), tmp.path().join("save"));
        for (n, text) in [(1, "one"), (2, "two")] {
            fs::write(&file, text).unwrap();
            let path = copy(dir, "zed", &file).unwrap();
            assert_eq!(path, dir.join(FOLDER).join(format!("zed.{n}")));
        }
        let saved_at = fs::metadata(&file).unwrap().modified().unwrap();
        let moved = set_aside(dir, "zed", &file).unwrap();
        assert!(!file.exists());

        let kept = |n| fs::read_to_string(dir.join(FOLDER).join(format!("zed.{n}"))).unwrap();
        assert_eq!([kept(1), kept(2), kept(3)], ["one", "two", "two"]);
        for path in [&moved, &dir.join(FOLDER).join("zed.2")] {
            assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), saved_at);
        }
        // Kept once: the same contents again give the copy that holds them.
        fs::write(&file, "one").unwrap();
        assert_eq!(
            copy_once(dir, "zed", &file).unwrap(),
            dir.join(FOLDER).join("zed.1")
        );
        fs::write(&file, "four").unwrap();
        assert_eq!(
            copy_once(dir, "zed", &file).unwrap(),
            dir.join(FOLDER).join("zed.4")
        );
        assert_eq!(
            copy_once(dir, "zed", &file).unwrap(),
            dir.join(FOLDER).join("zed.4")
        );
        assert_eq!(
            copy_once(dir, "ze", &file).unwrap(),
            dir.join(FOLDER).join("ze.1")
        );
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir.join(FOLDER)), 0o700);
        assert_eq!(mode(&dir.join(FOLDER).join("zed.1")), 0o600);
    }
}
