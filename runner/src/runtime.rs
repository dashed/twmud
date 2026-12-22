//! The runtime directory a server runs in:
//!
//! - `DIR/lib`: the game's data directory. `tw serve` copies it from the repository's
//!   `lib/` the first time and never writes it again, because the server then keeps
//!   the players' characters in it (`players.d/`). `tw sandbox` replaces it each start.
//! - `DIR/logs`: server logs.
//! - `DIR/tw.lock`: see [`DirLock`].
//!
//! The copy is made in `DIR/lib.partial` and renamed to `DIR/lib` only once complete,
//! so an interrupted copy is never taken for a finished one: `DIR/lib` either does not
//! exist or is whole, and a leftover `lib.partial` is discarded and redone. Replacing
//! `DIR/lib` renames it to `DIR/lib.discard` before deleting it, for the same reason.
//!
//! Before each server start, [`recover_saves`] finishes or undoes any save the last
//! server was killed in the middle of.
//!
//! `DIR` is created with mode 0700: logs and saves hold players' input and password hashes.

use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, FileExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Context, Error, Result};
use crate::events::V;

pub const LOCK_FILE: &str = "tw.lock";

/// An exclusive flock(2) on `DIR/tw.lock`, so two servers never share one set of saves.
///
/// The lock belongs to the open file, not to a path, so it disappears when every
/// process holding the file has exited; a stale lock file left by a killed `tw`
/// blocks nothing. The server inherits the descriptor when tw starts it, so if
/// `tw` is killed while its server keeps running, the directory stays locked until
/// that server exits too.
pub struct DirLock {
    file: File,
}

fn private_dir(dir: &Path) -> Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .context(format_args!("creating {}", dir.display()))?;
    // Also tighten a directory made by an earlier version or by hand.
    fs::set_permissions(dir, Permissions::from_mode(0o700))
        .context(format_args!("making {} private", dir.display()))
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    pid > 0 && unsafe { libc::kill(pid, 0) } == 0
}

/// Who holds a lock, from the pids its holder wrote into the lock file.
fn holder(dir: &Path) -> String {
    let text = fs::read_to_string(dir.join(LOCK_FILE)).unwrap_or_default();
    let pid = |role: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(role)?.trim().parse::<i32>().ok())
            .filter(|&p| alive(p))
    };
    match (pid("tw "), pid("server ")) {
        (Some(tw), _) => format!("another tw (pid {tw}) is using it"),
        (None, Some(server)) => format!(
            "a server (pid {server}) is still running in it after its tw exited. \
             `kill {server}` stops it, saving its players; if it is still running \
             30 seconds later, `kill -9 {server}` stops it without saving. Then try again"
        ),
        (None, None) => "another process holds its lock".to_owned(),
    }
}

impl DirLock {
    /// Create `dir` (mode 0700) if needed and lock it, or explain who holds it.
    pub fn acquire(dir: &Path) -> Result<DirLock> {
        private_dir(dir)?;
        let path = dir.join(LOCK_FILE);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .context(format_args!("opening {}", path.display()))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                let holder = holder(dir);
                crate::events::emit("tw_refused", false, &[("by", V::S(&holder))]);
                return Err(Error::msg(format!("{} is in use: {holder}", dir.display())));
            }
            Err(TryLockError::Error(e)) => {
                return Err(e).context(format_args!("locking {}", path.display()));
            }
        }
        let lock = DirLock { file };
        lock.record(None)?;
        crate::events::emit("tw_starts", true, &[]);
        Ok(lock)
    }

    /// Write our pid, and the current server's, for [`holder`] to report.
    pub(crate) fn record(&self, server: Option<u32>) -> io::Result<()> {
        let mut text = format!("tw {}\n", std::process::id());
        if let Some(pid) = server {
            text += &format!("server {pid}\n");
        }
        self.file.set_len(0)?;
        self.file.write_all_at(text.as_bytes(), 0)
    }

    /// Make `command`'s process inherit the lock, so the directory stays locked
    /// for as long as that process lives, even if `tw` does not.
    pub(crate) fn pass_to(&self, command: &mut Command) {
        let fd: RawFd = self.file.as_raw_fd();
        // SAFETY: the closure runs in the child between fork and exec and calls only
        // fcntl(2), which is async-signal-safe. Clearing FD_CLOEXEC keeps the open
        // file, and with it the flock, across exec.
        unsafe {
            command.pre_exec(move || {
                if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
}

impl Drop for DirLock {
    fn drop(&mut self) {
        // The file closes after this: tw's hold on the lock ends.
        crate::events::emit("tw_exits", false, &[]);
    }
}

/// Take a shared lock on `dir`'s lock file, if it has one, without creating or
/// changing anything there. Fails if a server holds `dir`. Keep the returned file
/// while reading `dir`, so that no server starts in it meanwhile.
pub fn hold_unused(dir: &Path) -> Result<Option<File>> {
    let path = dir.join(LOCK_FILE);
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context(format_args!("opening {}", path.display())),
    };
    match file.try_lock_shared() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Err(Error::msg(format!(
            "{} is in use: {}. Stop that server first.",
            dir.display(),
            holder(dir)
        ))),
        Err(TryLockError::Error(e)) => Err(e).context(format_args!("locking {}", path.display())),
    }
}

pub struct Runtime {
    /// Absolute path of the game data directory, passed to the server with `-d`.
    pub lib: PathBuf,
    pub logs: PathBuf,
    /// True when this call created `lib` by copying the repository's data.
    pub created: bool,
    /// What [`recover_saves`] did before the first start.
    pub recovery: Recovery,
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

/// Prepare `dir` (already locked by the caller): keep its `lib` if it has one, unless
/// `fresh`, in which case it is replaced with a new copy of `source_lib`.
pub fn prepare(source_lib: &Path, dir: &Path, fresh: bool) -> Result<Runtime> {
    let lib = dir.join("lib");
    let discard = dir.join("lib.discard");
    if fs::symlink_metadata(&discard).is_ok() {
        fs::remove_dir_all(&discard).context(format_args!("removing {}", discard.display()))?;
    }
    if fresh && fs::symlink_metadata(&lib).is_ok() {
        // Renamed first, so that a kill while deleting cannot leave a partial lib/
        // that the next start would take for a whole one.
        fs::rename(&lib, &discard).context(format_args!("moving {} aside", lib.display()))?;
        fs::remove_dir_all(&discard).context(format_args!("removing {}", discard.display()))?;
    }
    let logs = dir.join("logs");
    fs::create_dir_all(&logs).context(format_args!("creating {}", logs.display()))?;
    let logs = fs::canonicalize(&logs).context(format_args!("resolving {}", logs.display()))?;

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
    add_letter_dirs(&lib).context("creating the a-z folders of players.d and gods.d")?;
    let recovery = recover_saves(&lib)?;
    Ok(Runtime {
        lib,
        logs,
        created,
        recovery,
    })
}

/// The server saves a character to `players.d/<c>/<name>` and copies gods to
/// `gods.d/<c>/<name>`, but never creates `<c>`: the shipped gods.d has 14 of the 26.
fn add_letter_dirs(lib: &Path) -> io::Result<()> {
    for dir in ["players.d", "gods.d"] {
        for letter in b'a'..=b'z' {
            let path = lib.join(dir).join(char::from(letter).to_string());
            match fs::create_dir_all(&path) {
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
                _ => {}
            }
        }
    }
    Ok(())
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

/// What [`recover_saves`] did. Names are `letter/name` under `players.d`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Recovery {
    /// Characters whose save was missing, restored from `NAME.tmp` or `NAME.bak`:
    /// (name, the suffix it came from).
    pub restored: Vec<(String, &'static str)>,
    /// Leftover `.tmp` and `.bak` files removed beside a complete save.
    pub removed: usize,
    /// Characters left as they were because no copy is a complete save; nothing
    /// was deleted.
    pub kept: Vec<String>,
}

/// Finish or undo saves that a server was killed in the middle of. Saving (SaveChar
/// in src/recept.c) writes `NAME.tmp`, renames `NAME` to `NAME.bak`, renames
/// `NAME.tmp` to `NAME`, then deletes `NAME.bak`. A kill between the two renames
/// leaves no `NAME`: the player would be offered a new character, and the newest
/// data is in `NAME.tmp`. At boot the server loads every file except `*.bak`.
///
/// For each character with a `.tmp` or `.bak` file:
/// - `NAME` missing: rename the first of `NAME.tmp` and `NAME.bak` that is a
///   complete save (`tw check-saves` says exact) to `NAME`, then delete the other.
///   If neither is complete, keep both and report it.
/// - `NAME` complete: delete `NAME.tmp` (interrupted while being written) and
///   `NAME.bak` (left before the final delete; keeping it would bring a character
///   back after it is later deleted).
/// - `NAME` damaged: keep everything and report it.
///
/// A file is only ever deleted when a complete `NAME` exists, so the last good copy
/// is never lost.
pub fn recover_saves(lib: &Path) -> Result<Recovery> {
    let players = lib.join("players.d");
    let mut recovery = Recovery::default();
    let letters = match fs::read_dir(&players) {
        Ok(it) => it,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(recovery),
        Err(e) => return Err(e).context(format_args!("reading {}", players.display())),
    };
    for letter in letters {
        let letter = letter?;
        if letter.file_type()?.is_dir() {
            recover_letter(&letter.path(), &mut recovery).context(format_args!(
                "recovering saves in {}",
                letter.path().display()
            ))?;
        }
    }
    recovery.restored.sort();
    recovery.kept.sort();
    Ok(recovery)
}

fn recover_letter(dir: &Path, recovery: &mut Recovery) -> io::Result<()> {
    let mut names = std::collections::BTreeSet::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let file = entry.file_name();
        let Some(file) = file.to_str() else { continue };
        if let Some(name) = file
            .strip_suffix(".tmp")
            .or_else(|| file.strip_suffix(".bak"))
        {
            names.insert(name.to_string());
        }
    }
    let letter = dir
        .file_name()
        .map_or(String::new(), |l| l.to_string_lossy().into_owned());
    let complete = |path: &Path| {
        fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= crate::saves::MAX_SAVE_LEN)
            && fs::read(path).is_ok_and(|bytes| crate::saves::check(&bytes).is_ok())
    };
    for name in names {
        let save = dir.join(&name);
        let tmp = dir.join(format!("{name}.tmp"));
        let bak = dir.join(format!("{name}.bak"));
        let label = format!("{letter}/{name}");
        if fs::symlink_metadata(&save).is_err() {
            let Some((from, suffix)) = [(&tmp, ".tmp"), (&bak, ".bak")]
                .into_iter()
                .find(|(path, _)| complete(path))
            else {
                recovery.kept.push(label);
                continue;
            };
            fs::rename(from, &save)?;
            recovery.restored.push((label, suffix));
        } else if !complete(&save) {
            recovery.kept.push(label);
            continue;
        }
        // A complete NAME exists: anything left beside it is older or unfinished.
        for leftover in [&tmp, &bak] {
            match fs::remove_file(leftover) {
                Ok(()) => recovery.removed += 1,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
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
        let rt = prepare(&source(&tmp), &tmp.path().join("run"), false).unwrap();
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

        let rt = prepare(&source(&tmp), &run, false).unwrap();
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
        let first = prepare(&src, &run, false).unwrap();
        write(
            &first.lib.join("players.d/b/bob"),
            "a character made in the game",
        );
        write(&src.join("tinyworld.wld"), "rooms, changed in the repo");
        write(&src.join("players.d/a/alice"), "alice, changed in the repo");

        let second = prepare(&src, &run, false).unwrap();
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

    /// A runtime directory whose players.d/a holds `files` (name, contents), after a
    /// first `prepare`; returns the letter directory and the result of the next one.
    fn recover(files: &[(&str, &[u8])]) -> (TempDir, PathBuf, Recovery) {
        let tmp = TempDir::new("recover");
        let run = tmp.path().join("run");
        let rt = prepare(&source(&tmp), &run, false).unwrap();
        let dir = rt.lib.join("players.d/a");
        fs::remove_file(dir.join("alice")).unwrap();
        for (name, contents) in files {
            fs::write(dir.join(name), contents).unwrap();
        }
        let again = prepare(&source(&tmp), &run, false).unwrap();
        (tmp, dir, again.recovery)
    }

    fn contents(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut all: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                (
                    e.file_name().into_string().unwrap(),
                    fs::read(e.path()).unwrap(),
                )
            })
            .collect();
        all.sort();
        all
    }

    fn cut(save: &[u8]) -> Vec<u8> {
        save[..save.len() - 10].to_vec()
    }

    #[test]
    fn killed_between_the_renames_restores_the_newest_save() {
        let (newer, older) = (
            crate::saves::tests::save("newer"),
            crate::saves::tests::save("older"),
        );
        let (_tmp, dir, r) = recover(&[("alice.tmp", &newer), ("alice.bak", &older)]);
        assert_eq!(contents(&dir), [("alice".to_string(), newer)]);
        assert_eq!(r.restored, [("a/alice".to_string(), ".tmp")]);
        assert_eq!((r.removed, r.kept.len()), (1, 0));
    }

    #[test]
    fn a_damaged_tmp_falls_back_to_the_backup() {
        let (newer, older) = (
            crate::saves::tests::save("newer"),
            crate::saves::tests::save("older"),
        );
        let (_tmp, dir, r) = recover(&[("alice.tmp", &cut(&newer)), ("alice.bak", &older)]);
        assert_eq!(contents(&dir), [("alice".to_string(), older)]);
        assert_eq!(r.restored, [("a/alice".to_string(), ".bak")]);
    }

    #[test]
    fn without_a_complete_copy_nothing_is_deleted() {
        let save = crate::saves::tests::save("x");
        let files: [(&str, &[u8]); 2] = [("alice.tmp", &cut(&save)), ("alice.bak", b"junk")];
        let (_tmp, dir, r) = recover(&files);
        assert_eq!(
            contents(&dir),
            [
                ("alice.bak".to_string(), b"junk".to_vec()),
                ("alice.tmp".to_string(), cut(&save))
            ]
        );
        assert_eq!(r.kept, ["a/alice"]);
        assert!(r.restored.is_empty());
    }

    #[test]
    fn leftovers_beside_a_complete_save_are_removed() {
        let save = crate::saves::tests::save("current");
        let files: [(&str, &[u8]); 3] = [
            ("alice", &save),
            ("alice.tmp", b"half a save"),
            ("alice.bak", &save),
        ];
        let (_tmp, dir, r) = recover(&files);
        assert_eq!(contents(&dir), [("alice".to_string(), save)]);
        assert_eq!((r.removed, r.restored.len(), r.kept.len()), (2, 0, 0));
    }

    #[test]
    fn a_damaged_save_keeps_its_leftovers() {
        let save = crate::saves::tests::save("x");
        let files: [(&str, &[u8]); 2] = [("alice", &cut(&save)), ("alice.bak", &save)];
        let (_tmp, dir, r) = recover(&files);
        assert_eq!(contents(&dir).len(), 2);
        assert_eq!(r.kept, ["a/alice"]);
    }

    #[test]
    fn a_first_save_or_a_lone_backup_is_restored() {
        let save = crate::saves::tests::save("x");
        let (_tmp, dir, r) = recover(&[("alice.tmp", &save)]);
        assert_eq!(contents(&dir), [("alice".to_string(), save.clone())]);
        assert_eq!(r.restored, [("a/alice".to_string(), ".tmp")]);
        let (_tmp, dir, r) = recover(&[("alice.bak", &save)]);
        assert_eq!(contents(&dir), [("alice".to_string(), save)]);
        assert_eq!(r.restored, [("a/alice".to_string(), ".bak")]);
    }

    #[test]
    fn every_letter_has_its_folders() {
        let tmp = TempDir::new("letters");
        let rt = prepare(&source(&tmp), &tmp.path().join("run"), false).unwrap();
        for dir in ["players.d", "gods.d"] {
            for letter in ["a", "q", "z"] {
                assert!(rt.lib.join(dir).join(letter).is_dir(), "{dir}/{letter}");
            }
        }
    }

    #[test]
    fn a_replacement_killed_while_deleting_is_redone() {
        let tmp = TempDir::new("discard");
        let run = tmp.path().join("run");
        prepare(&source(&tmp), &run, false).unwrap();
        // What a kill partway through deleting the old lib/ leaves.
        fs::rename(run.join("lib"), run.join("lib.discard")).unwrap();
        fs::remove_file(run.join("lib.discard/tinyworld.wld")).unwrap();
        let rt = prepare(&source(&tmp), &run, false).unwrap();
        assert!(rt.created, "lib/ is copied again");
        assert!(rt.lib.join("tinyworld.wld").is_file());
        assert!(!run.join("lib.discard").exists());
    }

    #[test]
    fn fresh_replaces_lib() {
        let tmp = TempDir::new("fresh");
        let run = tmp.path().join("run");
        let first = prepare(&source(&tmp), &run, false).unwrap();
        write(&first.lib.join("players.d/b/bob"), "made in the sandbox");
        let again = prepare(&source(&tmp), &run, true).unwrap();
        assert!(again.created);
        assert!(!again.lib.join("players.d/b/bob").exists());
        assert!(again.lib.join("players.d/a/alice").is_file());
    }

    #[test]
    fn lock_is_exclusive_private_and_released_on_exit() {
        let tmp = TempDir::new("lock");
        let dir = tmp.path().join("run");
        let lock = DirLock::acquire(&dir).unwrap();
        let mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);

        let err = DirLock::acquire(&dir)
            .err()
            .expect("second lock")
            .to_string();
        assert!(err.contains("another tw (pid"), "{err}");
        assert!(
            hold_unused(&dir).is_err(),
            "a locked directory is not free to copy"
        );

        // What a killed tw leaves: the lock file, but no lock.
        drop(lock);
        assert!(dir.join(LOCK_FILE).exists());
        let _shared = soon(|| hold_unused(&dir).map(|f| f.expect("lock file")));
        drop(_shared);
        soon(|| DirLock::acquire(&dir));
    }

    /// `f`, retried for a moment: other tests in this process fork children, and each
    /// holds a copy of every descriptor (and so any flock) between its fork and exec.
    fn soon<T>(f: impl Fn() -> Result<T>) -> T {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            match f() {
                Ok(v) => return v,
                Err(e) => assert!(std::time::Instant::now() < until, "{e}"),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn lock_outlives_tw_while_its_server_runs() {
        let tmp = TempDir::new("inherit");
        let dir = tmp.path().join("run");
        let lock = DirLock::acquire(&dir).unwrap();
        let mut server = Command::new("sleep");
        server.arg("30");
        lock.pass_to(&mut server);
        let mut child = server.spawn().unwrap();
        lock.record(Some(child.id())).unwrap();
        // Simulate tw dying: its own handle goes away, and the pid it recorded for
        // itself would be dead; here we drop the lock and rewrite only the server.
        drop(lock);
        fs::write(
            dir.join(LOCK_FILE),
            format!("tw 999999\nserver {}\n", child.id()),
        )
        .unwrap();

        let err = DirLock::acquire(&dir)
            .err()
            .expect("server still holds it")
            .to_string();
        assert!(
            err.contains(&format!("server (pid {})", child.id())),
            "{err}"
        );

        child.kill().unwrap();
        child.wait().unwrap();
        soon(|| DirLock::acquire(&dir));
    }

    #[test]
    fn checking_an_unlocked_dir_writes_nothing() {
        let tmp = TempDir::new("holdunused");
        let dir = tmp.path().join("plain");
        fs::create_dir(&dir).unwrap();
        assert!(hold_unused(&dir).unwrap().is_none());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }
}
