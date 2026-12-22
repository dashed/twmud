//! The runtime directory `tw serve` runs the server in:
//!
//! - `DIR/lib`: the game's data directory, copied from the repository's `lib/` the
//!   first time and never written by `tw` again, because the server then keeps the
//!   players' characters in it (`players.d/`).
//! - `DIR/logs`: server and build logs.
//!
//! The copy is made in `DIR/lib.partial` and renamed to `DIR/lib` only once complete,
//! so an interrupted copy is never taken for a finished one: `DIR/lib` either does not
//! exist or is whole, and a leftover `lib.partial` is discarded and redone.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::error::{Context, Error, Result};

pub struct Runtime {
    /// Absolute path of the game data directory, passed to the server with `-d`.
    pub lib: PathBuf,
    pub logs: PathBuf,
    /// True when this call created `lib` by copying the repository's data.
    pub created: bool,
    /// Half-written saves removed from `lib/players.d` (see [`remove_stale_temp_saves`]).
    pub stale_removed: usize,
}

/// Junk in the repository's `lib/` that the server never reads.
fn skip(name: &OsStr, top_level: bool) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    // `z` and `tinyworld.zip` are only junk at the top: `players.d/z/` holds characters.
    name == "CVS"
        || name == "gmon.out"
        || name.starts_with("vgcore.")
        || (top_level && (name == "z" || name == "tinyworld.zip"))
}

pub fn prepare(source_lib: &Path, dir: &Path) -> Result<Runtime> {
    let logs = dir.join("logs");
    fs::create_dir_all(&logs).context(format_args!("creating {}", logs.display()))?;
    let logs = fs::canonicalize(&logs).context(format_args!("resolving {}", logs.display()))?;

    let lib = dir.join("lib");
    let created = match fs::symlink_metadata(&lib) {
        Ok(meta) if meta.is_dir() => false,
        Ok(_) => {
            return Err(Error::msg(format!(
                "{} exists but is not a directory",
                lib.display()
            )));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let staging = dir.join("lib.partial");
            if staging.exists() {
                fs::remove_dir_all(&staging).context(format_args!(
                    "removing unfinished copy {}",
                    staging.display()
                ))?;
            }
            copy_tree(source_lib, &staging, true).context(format_args!(
                "copying {} to {}",
                source_lib.display(),
                staging.display()
            ))?;
            fs::rename(&staging, &lib).context(format_args!(
                "renaming {} to {}",
                staging.display(),
                lib.display()
            ))?;
            true
        }
        Err(e) => return Err(e).context(format_args!("checking {}", lib.display())),
    };

    let lib = fs::canonicalize(&lib).context(format_args!("resolving {}", lib.display()))?;
    let stale_removed = remove_stale_temp_saves(&lib.join("players.d"))
        .context("removing half-written saves from players.d")?;
    Ok(Runtime {
        lib,
        logs,
        created,
        stale_removed,
    })
}

fn copy_tree(from: &Path, to: &Path, top_level: bool) -> io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if skip(&entry.file_name(), top_level) {
            continue;
        }
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(&src, &dst, false)?;
        } else if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&src)?, &dst)?;
        } else {
            fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// The server saves a character to `players.d/<letter>/<name>.tmp` before moving it into
/// place, and at boot loads every file in `players.d/<letter>/` except `*.bak`. A `.tmp`
/// left by a crash would be loaded as a player, so remove them before each start, as
/// `src/autorun` did.
fn remove_stale_temp_saves(players: &Path) -> io::Result<usize> {
    let mut removed = 0;
    let letters = match fs::read_dir(players) {
        Ok(it) => it,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    for letter in letters {
        let letter = letter?;
        if !letter.file_type()?.is_dir() {
            continue;
        }
        for save in fs::read_dir(letter.path())? {
            let save = save?;
            if save.path().extension() == Some(OsStr::new("tmp")) && save.file_type()?.is_file() {
                fs::remove_file(save.path())?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn write(path: &Path, contents: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn source(tmp: &TempDir) -> PathBuf {
        let src = tmp.path().join("srclib");
        for (path, contents) in [
            ("tinyworld.wld", "rooms"),
            ("players.d/z/zed", "zed's save"),
            ("players.d/a/alice", "alice's save"),
            ("world/zone.wld", "zone"),
            // junk:
            ("z", "4 MB of something"),
            ("tinyworld.zip", "zip"),
            ("vgcore.1539", "core"),
            ("gmon.out", "profile"),
            ("CVS/Entries", "cvs"),
            ("world/CVS/Root", "cvs"),
        ] {
            write(&src.join(path), contents);
        }
        src
    }

    #[test]
    fn copies_game_data_and_skips_junk() {
        let tmp = TempDir::new("copy");
        let rt = prepare(&source(&tmp), &tmp.path().join("run")).unwrap();
        assert!(rt.created);
        assert!(rt.lib.is_absolute());
        for kept in [
            "tinyworld.wld",
            "players.d/z/zed",
            "players.d/a/alice",
            "world/zone.wld",
        ] {
            assert!(rt.lib.join(kept).is_file(), "{kept} should be copied");
        }
        for skipped in [
            "z",
            "tinyworld.zip",
            "vgcore.1539",
            "gmon.out",
            "CVS",
            "world/CVS",
        ] {
            assert!(
                !rt.lib.join(skipped).exists(),
                "{skipped} should be skipped"
            );
        }
        assert!(rt.logs.is_dir());
    }

    #[test]
    fn interrupted_copy_is_redone() {
        let tmp = TempDir::new("interrupted");
        let run = tmp.path().join("run");
        // What a copy killed halfway leaves behind: a staging directory and no lib/.
        write(&run.join("lib.partial/tinyworld.wld"), "half a file");
        write(&run.join("lib.partial/leftover"), "not in the source");

        let rt = prepare(&source(&tmp), &run).unwrap();
        assert!(rt.created);
        assert!(!run.join("lib.partial").exists());
        assert!(!rt.lib.join("leftover").exists());
        assert_eq!(
            fs::read_to_string(rt.lib.join("tinyworld.wld")).unwrap(),
            "rooms"
        );
        assert!(rt.lib.join("players.d/a/alice").is_file());
    }

    #[test]
    fn existing_lib_is_never_overwritten() {
        let tmp = TempDir::new("keep");
        let src = source(&tmp);
        let run = tmp.path().join("run");
        let first = prepare(&src, &run).unwrap();
        write(
            &first.lib.join("players.d/b/bob"),
            "a character made in the game",
        );
        write(&src.join("tinyworld.wld"), "rooms, changed in the repo");
        write(&src.join("players.d/a/alice"), "alice, changed in the repo");

        let second = prepare(&src, &run).unwrap();
        assert!(!second.created);
        assert!(second.lib.join("players.d/b/bob").is_file());
        assert_eq!(
            fs::read_to_string(second.lib.join("tinyworld.wld")).unwrap(),
            "rooms"
        );
        assert_eq!(
            fs::read_to_string(second.lib.join("players.d/a/alice")).unwrap(),
            "alice's save"
        );
    }

    #[test]
    fn half_written_saves_are_removed() {
        let tmp = TempDir::new("tmpsaves");
        let run = tmp.path().join("run");
        let rt = prepare(&source(&tmp), &run).unwrap();
        write(&rt.lib.join("players.d/a/alice.tmp"), "half a save");
        write(&rt.lib.join("players.d/a/alice.bak"), "previous save");

        let again = prepare(&source(&tmp), &run).unwrap();
        assert_eq!(again.stale_removed, 1);
        assert!(!again.lib.join("players.d/a/alice.tmp").exists());
        assert!(again.lib.join("players.d/a/alice").is_file());
        assert!(again.lib.join("players.d/a/alice.bak").is_file());
    }
}
