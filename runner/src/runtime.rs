//! The runtime directory a server runs in:
//!
//! - `DIR/lib`: the game's data directory. `tw serve` copies it from the repository's
//!   `lib/` the first time and never writes it again, because the server then keeps
//!   the players' characters in it (`players.d/`). `tw sandbox` replaces it each start,
//!   but only in a directory marked as a sandbox (`DIR/tw-sandbox`), so that it can never
//!   delete the characters of a directory that `tw serve` uses.
//! - `DIR/logs`: server logs.
//! - `DIR/character-backups`: saves that recovery replaced or did not use; see
//!   [`recover_saves`] and [`crate::backups`].
//! - `DIR/tw.lock`: see [`DirLock`].
//!
//! The copy is made in `DIR/lib.partial` and renamed to `DIR/lib` only once complete,
//! so an interrupted copy is never taken for a finished one: `DIR/lib` either does not
//! exist or is whole, and a leftover `lib.partial` is discarded and redone. Replacing
//! `DIR/lib` renames it to `DIR/lib.discard` before deleting it, for the same reason.
//!
//! Before each server start, [`recover_saves`] finishes or undoes any save the last
//! server was killed in the middle of, installs the saves it made as it crashed, and mends
//! a save that was cut off at the end.
//!
//! `DIR` is created with mode 0700: logs and saves hold players' input and password hashes.

use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, FileExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Context, Error, Result};
use crate::events::V;
use crate::own_pid::OwnPid;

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

/// What comes before each pid in the lock file.
const TW: &str = "tw ";
const SERVER: &str = "server ";

/// Who holds a lock, from the pids its holder wrote into the lock file.
fn holder(dir: &Path) -> String {
    let text = fs::read_to_string(dir.join(LOCK_FILE)).unwrap_or_default();
    let pid = |role: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(role)?.trim().parse::<i32>().ok())
            .filter(|&p| alive(p))
    };
    match (pid(TW), pid(SERVER)) {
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
        let end = self.record_tw()?;
        match server {
            Some(pid) => {
                let text = format!("{SERVER}{pid}\n");
                self.file.write_all_at(text.as_bytes(), end as u64)
            }
            None => Ok(()),
        }
    }

    /// Write our pid alone, and return where the server's goes.
    fn record_tw(&self) -> io::Result<usize> {
        let text = format!("{TW}{}\n", std::process::id());
        self.file.set_len(0)?;
        self.file.write_all_at(text.as_bytes(), 0)?;
        Ok(text.len())
    }

    /// Make `command`'s process inherit the lock, so the directory stays locked
    /// for as long as that process lives, even if `tw` does not. That process also writes
    /// its pid into the lock file, so [`holder`] can name it whenever `tw` dies.
    pub(crate) fn pass_to(&self, command: &mut Command) {
        let fd: RawFd = self.file.as_raw_fd();
        // As in `record`'s callers, a server that is not on record is better than none.
        let mut server = self
            .record_tw()
            .ok()
            .map(|end| (OwnPid::new(SERVER, "\n"), end));
        // SAFETY: the closure runs in the child between fork and exec and calls only
        // fcntl(2) and `OwnPid::write`, which are async-signal-safe. Clearing FD_CLOEXEC
        // keeps the open file, and with it the flock, across exec.
        unsafe {
            command.pre_exec(move || {
                if let Some((pid, offset)) = &mut server {
                    let _ = pid.write(fd, Some(*offset));
                }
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
    /// The runtime directory, absolute.
    pub dir: PathBuf,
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

/// Marks a directory as `tw sandbox`'s: its `lib` is disposable.
pub const SANDBOX_MARK: &str = "tw-sandbox";

/// Folder in `lib` where a crashing server saves each character, for [`recover_saves`].
pub const CRASH_SAVES: &str = "panic.d";

/// What a runtime directory is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// `tw serve`: `lib` holds the players' characters and is never replaced.
    Serve,
    /// `tw sandbox`: `lib` is a disposable copy, replaced when `fresh`.
    Sandbox { fresh: bool },
}

/// Whether `dir` is a sandbox. A sandbox made before the mark existed is known by the
/// sanitizer logs that only `tw sandbox` writes.
pub fn is_sandbox(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join(SANDBOX_MARK)).is_ok() || dir.join("logs/sanitizer").is_dir()
}

/// Refuse to use `dir` for `serve` if it is a sandbox, or for `sandbox` if it has a
/// `lib` and is not one, so that a fresh sandbox can never delete characters.
/// [`prepare`] checks this; callers can check it sooner, before they write anything.
pub fn check_use(dir: &Path, purpose: Use) -> Result<()> {
    let lib = dir.join("lib");
    match purpose {
        Use::Serve if is_sandbox(dir) => Err(Error::msg(format!(
            "{} is a sandbox: `tw sandbox` replaces its game data, characters \
                 included, every time it starts. Choose another --dir",
            dir.display()
        ))),
        Use::Sandbox { .. } if fs::symlink_metadata(&lib).is_ok() && !is_sandbox(dir) => {
            Err(Error::msg(format!(
                "{} holds game data that `tw sandbox` did not make, perhaps characters \
                 from `tw serve`. A sandbox replaces its game data every time it starts, \
                 so tw will not use it. To try out a copy of it, use `--from {}` and \
                 another --dir",
                lib.display(),
                dir.display()
            )))
        }
        _ => Ok(()),
    }
}

/// Prepare `dir` (already locked by the caller) for `purpose`: keep its `lib` if it has
/// one, unless it is a sandbox started `fresh`, in which case `lib` is replaced with a
/// new copy of `source_lib`. Refuses what [`check_use`] refuses.
pub fn prepare(source_lib: &Path, dir: &Path, purpose: Use) -> Result<Runtime> {
    check_use(dir, purpose)?;
    let lib = dir.join("lib");
    let has_lib = fs::symlink_metadata(&lib).is_ok();
    let fresh = purpose == Use::Sandbox { fresh: true };
    let logs = dir.join("logs");
    fs::create_dir_all(&logs).context(format_args!("creating {}", logs.display()))?;
    let logs = fs::canonicalize(&logs).context(format_args!("resolving {}", logs.display()))?;
    let mark = dir.join(SANDBOX_MARK);
    if matches!(purpose, Use::Sandbox { .. }) && fs::symlink_metadata(&mark).is_err() {
        // Before any copy, so that the lib/ it makes is known to be a sandbox's.
        fs::write(
            &mark,
            "tw sandbox uses this directory: it replaces lib/ every time it starts.\n",
        )
        .context(format_args!("writing {}", mark.display()))?;
    }
    let discard = dir.join("lib.discard");
    if fs::symlink_metadata(&discard).is_ok() {
        fs::remove_dir_all(&discard).context(format_args!("removing {}", discard.display()))?;
    }
    if fresh && has_lib {
        // Renamed first, so that a kill while deleting cannot leave a partial lib/
        // that the next start would take for a whole one.
        fs::rename(&lib, &discard).context(format_args!("moving {} aside", lib.display()))?;
        fs::remove_dir_all(&discard).context(format_args!("removing {}", discard.display()))?;
    }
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
    let dir = fs::canonicalize(dir).context(format_args!("resolving {}", dir.display()))?;
    add_letter_dirs(&lib).context("creating the a-z folders of players.d and gods.d")?;
    let recovery = recover_saves(&dir)?;
    Ok(Runtime {
        dir,
        lib,
        logs,
        created,
        recovery,
    })
}

/// The server saves a character to `players.d/<c>/<name>` and copies gods to
/// `gods.d/<c>/<name>`, but never creates `<c>`: the shipped gods.d has 14 of the 26.
/// Crash saves go to `panic.d`, which the shipped data does not have.
fn add_letter_dirs(lib: &Path) -> io::Result<()> {
    match fs::create_dir(lib.join(CRASH_SAVES)) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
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

/// What [`recover_saves`] did. Characters are named `letter/name`, as under `players.d`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Recovery {
    /// Characters whose save was missing or unreadable, put back from `NAME.tmp` or
    /// `NAME.bak`: (character, the suffix of the copy used).
    pub restored: Vec<(String, &'static str)>,
    /// Characters given the save that the server made as it crashed:
    /// (character, where the save it replaced is kept).
    pub crash_saves: Vec<(String, PathBuf)>,
    /// Files moved to `DIR/character-backups` because recovery did not use them:
    /// (the file, relative to `lib`, and where it is now).
    pub set_aside: Vec<(String, PathBuf)>,
    /// Unreadable `NAME.tmp` files deleted beside a readable save: saves that a kill
    /// interrupted while they were being written.
    pub removed: usize,
    /// Characters left with no readable save, because no copy of one was readable.
    pub unreadable: Vec<String>,
    /// Characters whose save had been cut off, and is mended: see step 4.
    pub mended: Vec<Mending>,
    /// Characters whose save had been cut off and is left so, because `gods.d` has a readable
    /// copy for the owner to choose: (character, where a copy of the god's copy is kept).
    pub gods_copies: Vec<(String, PathBuf)>,
    /// Characters whose save had been cut off and could not be mended, and why. The save is
    /// left as it is.
    pub not_mended: Vec<(String, crate::mend::Refused)>,
}

/// A character whose save is mended.
#[derive(Debug, PartialEq, Eq)]
pub struct Mending {
    pub character: String,
    /// Where its file had been cut, and so what came back.
    pub cut: crate::mend::Cut,
    /// Where the damaged file is kept.
    pub kept: PathBuf,
}

/// Finish or undo the saves that a server was killed in the middle of, install the saves
/// that it made as it crashed, and mend a save that was cut off at the end. `dir` is the
/// runtime directory, which the caller has locked. Follows the rule model-checked in
/// spec/save.spock, which [`plan`] alone decides, for each character that has a `NAME.tmp`,
/// a `NAME.bak`, a crash save in `lib/panic.d`, a `NAME.mended`, or a `NAME` that was cut
/// off. "Readable" means that `tw check-saves` finds the save exact.
///
/// 1. `NAME` is missing or unreadable: `NAME.tmp` becomes `NAME` if it is readable,
///    or else `NAME.bak` does if that is (an unreadable `NAME` is moved to
///    `character-backups` first). Any other `NAME.bak` is moved there too: it may be
///    the last good save, if `NAME` is what an unpatched server wrote as it crashed.
/// 2. `panic.d/NAME` is readable, `NAME` exists, and `panic.d/NAME` is newer or `NAME`
///    is unreadable: `NAME` is copied to `character-backups`, then `panic.d/NAME`
///    is renamed over it. Otherwise `panic.d/NAME` is moved to `character-backups`;
///    in particular, a missing `NAME` means the player deleted the character.
/// 3. A readable `NAME.tmp` is moved to `character-backups`. An unreadable one is
///    deleted, unless the character has no readable save left, when it is moved too.
/// 4. `NAME` is still unreadable, and only because it was cut off at the end (see
///    [`crate::mend`]). If `gods.d` has a readable copy, that is copied to
///    `character-backups`, because a login of the god would copy `NAME` over it, and `NAME`
///    is left for the owner to choose. Otherwise `NAME` is copied to `character-backups`,
///    unless the same file is there already, and the mended save is written to
///    `NAME.mended`, checked, and renamed over `NAME`. A `NAME.mended` left by a kill is
///    written again; one beside a `NAME` that needs no mending is moved to
///    `character-backups`. A missing `NAME` stays missing: the player deleted it. If the
///    mended save would not check, which would be a fault of `tw`, `NAME` stays as it is and
///    the report says why.
///
/// So no readable save is ever deleted, and a kill after any step leaves files that a
/// second run finishes. A crash save can be readable and wrong, which no check can
/// tell, so every one installed is reported with where the save it replaced is kept.
/// Finding the saves that were cut off reads every save in `players.d`: some 20 to 30 ms for
/// the 1,391 in the repository's `lib/`, most of it to open the files.
pub fn recover_saves(dir: &Path) -> Result<Recovery> {
    let lib = dir.join("lib");
    let mut characters = std::collections::BTreeSet::new();
    let players = lib.join("players.d");
    for letter in entries(&players)? {
        let folder = players.join(&letter);
        if !fs::metadata(&folder).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        for file in entries(&folder)? {
            let suffixed = [".tmp", ".bak", MENDED]
                .iter()
                .find_map(|suffix| file.strip_suffix(suffix));
            let name = match suffixed {
                Some(name) => name.to_string(),
                // A file that cannot be read cannot be mended either.
                None if !file.contains('.')
                    && save_bytes(&folder.join(&file))
                        .is_ok_and(|b| b.is_some_and(|b| crate::saves::cut_off(&b).is_some())) =>
                {
                    file
                }
                None => continue,
            };
            characters.insert(Character {
                letter: letter.clone(),
                name,
            });
        }
    }
    for name in entries(&lib.join(CRASH_SAVES))? {
        // The server saves `players.d/<first letter>/<name>`, all in lower case.
        match name.as_bytes().first() {
            Some(c) if c.is_ascii_lowercase() && !name.contains('.') => {
                let letter = char::from(*c).to_string();
                characters.insert(Character { letter, name });
            }
            _ => {}
        }
    }
    let mut recovery = Recovery::default();
    // Gathered before any save is mended, so that a mended one never counts.
    let mut evidence = None;
    for character in characters {
        recover_character(dir, &lib, &character, &mut evidence, &mut recovery).context(
            format_args!("recovering the save of {character} in {}", lib.display()),
        )?;
    }
    Ok(recovery)
}

/// Beside `NAME`, where step 4 writes the mended save.
const MENDED: &str = ".mended";

/// A character, by the folder and the name of its save in `players.d`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Character {
    letter: String,
    name: String,
}

impl std::fmt::Display for Character {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.letter, self.name)
    }
}

/// One of a character's files that recovery reads, moves or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Slot {
    /// `players.d/x/NAME`, the only one a login reads.
    Live,
    Tmp,
    Bak,
    /// `panic.d/NAME`, the save the server made as it crashed.
    Crash,
    /// `gods.d/x/NAME`.
    Gods,
    /// `players.d/x/NAME.mended`, which only step 4 writes.
    Mended,
}

impl Character {
    fn path(&self, lib: &Path, slot: Slot) -> PathBuf {
        let folder = lib.join("players.d").join(&self.letter);
        match slot {
            Slot::Live => folder.join(&self.name),
            Slot::Tmp => folder.join(format!("{}.tmp", self.name)),
            Slot::Bak => folder.join(format!("{}.bak", self.name)),
            Slot::Mended => folder.join(format!("{}{MENDED}", self.name)),
            Slot::Crash => lib.join(CRASH_SAVES).join(&self.name),
            Slot::Gods => lib.join("gods.d").join(&self.letter).join(&self.name),
        }
    }

    /// The file, relative to `lib`, as the report names it.
    fn file(&self, slot: Slot) -> String {
        self.path(Path::new(""), slot).display().to_string()
    }
}

/// What recovery finds in one of a character's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    Absent,
    /// A save that checks as exact.
    Exact,
    /// A save that was cut off at the end and nothing else, which step 4 can mend.
    Cut,
    /// Anything else.
    Damaged,
}

/// A character's files as recovery finds them.
#[derive(Clone, Copy, Debug)]
struct Files {
    live: Found,
    tmp: Found,
    bak: Found,
    crash: Found,
    gods: Found,
    /// Whether there is a `NAME.mended`, which only a kill of step 4 leaves.
    mended: bool,
    /// When `NAME`, `NAME.tmp`, `NAME.bak` and the crash save were written, for step 2.
    written: [Option<std::time::SystemTime>; 4],
}

impl Files {
    fn read(lib: &Path, c: &Character) -> Files {
        let (live, tmp, bak, crash) = [Slot::Live, Slot::Tmp, Slot::Bak, Slot::Crash]
            .map(|slot| found(&c.path(lib, slot)))
            .into();
        Files {
            live: live.0,
            tmp: tmp.0,
            bak: bak.0,
            crash: crash.0,
            gods: found(&c.path(lib, Slot::Gods)).0,
            mended: fs::symlink_metadata(c.path(lib, Slot::Mended)).is_ok(),
            written: [live.1, tmp.1, bak.1, crash.1],
        }
    }

    fn written(&self, slot: Slot) -> Option<std::time::SystemTime> {
        match slot {
            Slot::Live => self.written[0],
            Slot::Tmp => self.written[1],
            Slot::Bak => self.written[2],
            Slot::Crash => self.written[3],
            Slot::Gods | Slot::Mended => None,
        }
    }
}

/// What `path` holds, read through a link as the server reads it, and when it was written.
/// Only a plain file counts as cut off, because step 4 replaces it.
fn found(path: &Path) -> (Found, Option<std::time::SystemTime>) {
    let Ok(own) = fs::symlink_metadata(path) else {
        return (Found::Absent, None);
    };
    let meta = fs::metadata(path).ok();
    let written = meta.as_ref().and_then(|m| m.modified().ok());
    let bytes = meta
        .filter(|m| m.is_file() && m.len() <= crate::saves::MAX_SAVE_LEN)
        .and_then(|_| fs::read(path).ok());
    let found = match bytes {
        Some(b) if crate::saves::check(&b).is_ok() => Found::Exact,
        Some(b) if own.is_file() && crate::saves::cut_off(&b).is_some() => Found::Cut,
        _ => Found::Damaged,
    };
    (found, written)
}

/// `NAME.tmp` or `NAME.bak`, which step 1 can put back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spare {
    Tmp,
    Bak,
}

impl Spare {
    fn slot(self) -> Slot {
        match self {
            Spare::Tmp => Slot::Tmp,
            Spare::Bak => Slot::Bak,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Spare::Tmp => ".tmp",
            Spare::Bak => ".bak",
        }
    }
}

/// One step of recovery for a character. A kill after any of them leaves files that the next
/// start finishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    /// Move the file to `character-backups`.
    SetAside(Slot),
    /// Step 1: rename the copy over `NAME`.
    Restore(Spare),
    /// Step 2: copy `NAME` to `character-backups`, then rename the crash save over it.
    UseCrashSave,
    /// Step 3: delete `NAME.tmp`, an unreadable one beside a readable save.
    DeleteTmp,
    /// Step 4: copy `gods.d/x/NAME` to `character-backups`, unless the same file is there.
    KeepGodsCopy,
    /// Step 4: copy `NAME` to `character-backups`, unless the same file is there, write the
    /// mended save to `NAME.mended`, check it, and rename it over `NAME`.
    Mend,
}

/// What becomes of a character's save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// `NAME` is a readable save that the server made: its own, or one put back.
    Readable,
    /// `NAME` is mended, unless [`crate::mend::mend`] refuses.
    Mended,
    /// `NAME` stays cut off beside a readable `gods.d` copy, for the owner to choose.
    LeftForOwner,
    /// `NAME` stays unreadable: no readable copy was found.
    Unreadable,
    /// There is no `NAME`, `NAME.tmp` or `NAME.bak`: the player deleted the character.
    Deleted,
}

/// What recovery does with a character's files, in order, and what becomes of its save.
#[derive(Debug, PartialEq, Eq)]
struct Plan {
    ops: Vec<Op>,
    outcome: Outcome,
}

/// The recovery rule of [`recover_saves`] for one character: which of its copies becomes its
/// save, and what happens to the others. Nothing else in `tw` decides it.
fn plan(f: &Files) -> Plan {
    use Found::*;
    let mut ops = Vec::new();
    let mut live = f.live;
    let mut written = f.written(Slot::Live);
    let mut tmp = f.tmp;
    // Step 1.
    let mut restored = None;
    if live != Exact {
        restored = match (f.tmp, f.bak) {
            (Exact, _) => Some(Spare::Tmp),
            (_, Exact) => Some(Spare::Bak),
            _ => None,
        };
        if let Some(spare) = restored {
            if live != Absent {
                ops.push(Op::SetAside(Slot::Live));
            }
            ops.push(Op::Restore(spare));
            (live, written) = (Exact, f.written(spare.slot()));
            if spare == Spare::Tmp {
                tmp = Absent;
            }
        }
    }
    if f.bak != Absent && restored != Some(Spare::Bak) {
        ops.push(Op::SetAside(Slot::Bak));
    }
    // Step 2.
    if f.crash != Absent {
        let newer = matches!((f.written(Slot::Crash), written), (Some(c), Some(l)) if c > l);
        if f.crash == Exact && live != Absent && (live != Exact || newer) {
            ops.push(Op::UseCrashSave);
            live = Exact;
        } else {
            ops.push(Op::SetAside(Slot::Crash));
        }
    }
    // Step 3.
    if tmp != Absent {
        ops.push(if tmp == Exact || live != Exact {
            Op::SetAside(Slot::Tmp)
        } else {
            Op::DeleteTmp
        });
    }
    // Step 4.
    let outcome = match live {
        Exact => Outcome::Readable,
        Cut if f.gods == Exact => {
            ops.push(Op::KeepGodsCopy);
            Outcome::LeftForOwner
        }
        Cut => {
            ops.push(Op::Mend);
            Outcome::Mended
        }
        _ if f.live != Absent || f.tmp != Absent || f.bak != Absent => Outcome::Unreadable,
        // A crash save alone is not a character: its player may have deleted it.
        _ => Outcome::Deleted,
    };
    if f.mended && outcome != Outcome::Mended {
        ops.push(Op::SetAside(Slot::Mended));
    }
    Plan { ops, outcome }
}

/// Recovery for one character: [`plan`], then each step. `evidence` is gathered the first
/// time that a mending needs it.
fn recover_character(
    dir: &Path,
    lib: &Path,
    c: &Character,
    evidence: &mut Option<crate::mend::Evidence>,
    recovery: &mut Recovery,
) -> io::Result<()> {
    let files = Files::read(lib, c);
    let plan = plan(&files);
    let path = |slot| c.path(lib, slot);
    for op in plan.ops {
        match op {
            Op::SetAside(slot) => {
                let kept = crate::backups::set_aside(dir, &c.name, &path(slot))?;
                recovery.set_aside.push((c.file(slot), kept));
            }
            Op::Restore(spare) => {
                fs::rename(path(spare.slot()), path(Slot::Live))?;
                recovery.restored.push((c.to_string(), spare.suffix()));
            }
            Op::UseCrashSave => {
                // A copy, not a rename: if tw is killed before the next step, NAME is still there.
                let previous = crate::backups::copy(dir, &c.name, &path(Slot::Live))?;
                fs::rename(path(Slot::Crash), path(Slot::Live))?;
                recovery.crash_saves.push((c.to_string(), previous));
            }
            Op::DeleteTmp => {
                fs::remove_file(path(Slot::Tmp))?;
                recovery.removed += 1;
            }
            Op::KeepGodsCopy => {
                // A login of the god would copy NAME over it, before it refuses NAME.
                let kept = crate::backups::copy_once(dir, &c.name, &path(Slot::Gods))?;
                recovery.gods_copies.push((c.to_string(), kept));
            }
            Op::Mend => {
                let mended = mend(lib, c, evidence)?;
                match mended {
                    Ok(mended) => {
                        let mending = install(dir, lib, c, mended, files.mended)?;
                        recovery.mended.push(mending);
                    }
                    Err(refused) => {
                        recovery.not_mended.push((c.to_string(), refused));
                        if files.mended {
                            let kept =
                                crate::backups::set_aside(dir, &c.name, &path(Slot::Mended))?;
                            recovery.set_aside.push((c.file(Slot::Mended), kept));
                        }
                    }
                }
            }
        }
    }
    if plan.outcome == Outcome::Unreadable {
        recovery.unreadable.push(c.to_string());
    }
    Ok(())
}

/// The mended save of `c`, whose `NAME` the plan found cut off.
fn mend(
    lib: &Path,
    c: &Character,
    evidence: &mut Option<crate::mend::Evidence>,
) -> io::Result<std::result::Result<crate::mend::Mended, crate::mend::Refused>> {
    let live = c.path(lib, Slot::Live);
    let damaged = save_bytes(&live)?;
    let Some((damaged, cut)) = damaged.and_then(|d| crate::saves::cut_off(&d).map(|cut| (d, cut)))
    else {
        return Err(io::Error::other(format!(
            "{} changed while it was being recovered",
            live.display()
        )));
    };
    if crate::mend::needs_evidence(&cut) && evidence.is_none() {
        *evidence = Some(gather_evidence(&lib.join("players.d"))?);
    }
    let none = crate::mend::Evidence::default();
    Ok(crate::mend::mend(
        &damaged,
        &cut,
        evidence.as_ref().unwrap_or(&none),
    ))
}

/// Put `mended` in the place of `c`'s save, which was cut off, after keeping that.
fn install(
    dir: &Path,
    lib: &Path,
    c: &Character,
    mended: crate::mend::Mended,
    leftover: bool,
) -> io::Result<Mending> {
    let live = c.path(lib, Slot::Live);
    let path = c.path(lib, Slot::Mended);
    // A copy, not a rename: if tw is killed before the rename below, NAME is still there,
    // and the next start mends it again.
    let kept = crate::backups::copy_once(dir, &c.name, &live)?;
    if leftover {
        fs::remove_file(&path)?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.set_permissions(fs::metadata(&live)?.permissions())?;
    file.write_all(mended.bytes())?;
    file.sync_all()?;
    drop(file);
    if !readable(&path) {
        return Err(io::Error::other(format!(
            "{} did not check as exact once written",
            path.display()
        )));
    }
    fs::rename(&path, &live)?;
    // The rename has happened. Failing to flush the directory entry does not undo it.
    if let Some(folder) = live.parent() {
        let _ = File::open(folder).and_then(|f| f.sync_all());
    }
    Ok(Mending {
        character: c.to_string(),
        cut: mended.into_cut(),
        kept,
    })
}

/// The whole objects of every save in `players`, to complete a cut one from.
fn gather_evidence(players: &Path) -> io::Result<crate::mend::Evidence> {
    let mut evidence = crate::mend::Evidence::default();
    for letter in fs::read_dir(players)? {
        let letter = letter?;
        if !letter.file_type()?.is_dir() {
            continue;
        }
        for file in fs::read_dir(letter.path())? {
            let file = file?;
            if file.file_name().as_encoded_bytes().contains(&b'.') {
                continue;
            }
            if let Some(bytes) = save_bytes(&file.path())? {
                evidence.add(&bytes);
            }
        }
    }
    Ok(evidence)
}

/// The contents of `path` if it is a file, not a link, and no longer than any save.
/// One open and one fstat(2): recovery calls this for every save at every start.
fn save_bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        // A link.
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => return Ok(None),
        Err(e) => return Err(e),
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > crate::saves::MAX_SAVE_LEN {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    io::Read::read_to_end(&mut file, &mut bytes)?;
    Ok(Some(bytes))
}

/// The names in `dir` that are valid UTF-8; none if it does not exist.
fn entries(dir: &Path) -> Result<Vec<String>> {
    let list = match fs::read_dir(dir) {
        Ok(list) => list,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).context(format_args!("reading {}", dir.display())),
    };
    let mut names = Vec::new();
    for entry in list {
        let entry = entry.context(format_args!("reading {}", dir.display()))?;
        if let Ok(name) = entry.file_name().into_string() {
            names.push(name);
        }
    }
    Ok(names)
}

/// Whether `path` is a save that checks as exact.
fn readable(path: &Path) -> bool {
    found(path).0 == Found::Exact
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
        let rt = prepare(&source(&tmp), &tmp.path().join("run"), Use::Serve).unwrap();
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

        let rt = prepare(&source(&tmp), &run, Use::Serve).unwrap();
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
        let first = prepare(&src, &run, Use::Serve).unwrap();
        write(
            &first.lib.join("players.d/b/bob"),
            "a character made in the game",
        );
        write(&src.join("tinyworld.wld"), "rooms, changed in the repo");
        write(&src.join("players.d/a/alice"), "alice, changed in the repo");

        let second = prepare(&src, &run, Use::Serve).unwrap();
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

    /// A runtime directory after a first `prepare`, with players.d/a/alice replaced by
    /// `files` (name, contents) in players.d/a and `crash` in panic.d; returns it and
    /// what the next `prepare` recovered.
    fn recover_with(
        files: &[(&str, &[u8])],
        crash: &[(&str, &[u8])],
    ) -> (TempDir, PathBuf, Recovery) {
        let tmp = TempDir::new("recover");
        let run = tmp.path().join("run");
        let rt = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        fs::remove_file(rt.lib.join("players.d/a/alice")).unwrap();
        for (name, contents) in files {
            fs::write(rt.lib.join("players.d/a").join(name), contents).unwrap();
        }
        for (name, contents) in crash {
            fs::write(rt.lib.join(CRASH_SAVES).join(name), contents).unwrap();
        }
        let again = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        (tmp, again.dir, again.recovery)
    }

    fn recover(files: &[(&str, &[u8])]) -> (TempDir, PathBuf, Recovery) {
        recover_with(files, &[])
    }

    /// The files in `dir`, sorted, with their contents; none if it does not exist.
    fn contents(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let Ok(list) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut all: Vec<_> = list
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

    fn players(run: &Path) -> Vec<(String, Vec<u8>)> {
        contents(&run.join("lib/players.d/a"))
    }

    fn kept(run: &Path) -> Vec<(String, Vec<u8>)> {
        contents(&run.join(crate::backups::FOLDER))
    }

    fn file(name: &str, contents: &[u8]) -> (String, Vec<u8>) {
        (name.to_string(), contents.to_vec())
    }

    fn save(description: &str) -> Vec<u8> {
        crate::saves::tests::save(description)
    }

    fn cut(save: &[u8]) -> Vec<u8> {
        save[..save.len() - 10].to_vec()
    }

    /// Damaged in a way that step 4 does not mend: a byte too many.
    fn grown(save: &[u8]) -> Vec<u8> {
        [save, &[0]].concat()
    }

    #[test]
    fn killed_between_the_renames_restores_the_newest_save() {
        let (newer, older) = (save("newer"), save("older"));
        let (_tmp, run, r) = recover(&[("alice.tmp", &newer), ("alice.bak", &older)]);
        assert_eq!(players(&run), [file("alice", &newer)]);
        assert_eq!(r.restored, [("a/alice".to_string(), ".tmp")]);
        // The backup is not deleted: an unpatched server may have saved wrong data.
        assert_eq!(kept(&run), [file("alice.1", &older)]);
        assert_eq!(r.set_aside[0].0, "players.d/a/alice.bak");
        assert_eq!((r.removed, r.unreadable.len()), (0, 0));
    }

    #[test]
    fn an_unreadable_tmp_falls_back_to_the_backup_and_is_deleted() {
        let (newer, older) = (save("newer"), save("older"));
        let (_tmp, run, r) = recover(&[("alice.tmp", &cut(&newer)), ("alice.bak", &older)]);
        assert_eq!(players(&run), [file("alice", &older)]);
        assert_eq!(r.restored, [("a/alice".to_string(), ".bak")]);
        assert_eq!((r.removed, kept(&run).len()), (1, 0));
    }

    #[test]
    fn without_a_readable_copy_nothing_is_deleted() {
        let x = save("x");
        let (_tmp, run, r) = recover(&[("alice.tmp", &cut(&x)), ("alice.bak", b"junk")]);
        assert_eq!(players(&run), []);
        assert_eq!(
            kept(&run),
            [file("alice.1", b"junk"), file("alice.2", &cut(&x))]
        );
        assert_eq!(r.unreadable, ["a/alice"]);
        assert_eq!((r.restored.len(), r.removed), (0, 0));
    }

    #[test]
    fn leftovers_beside_a_readable_save_are_moved_or_deleted() {
        let (current, older) = (save("current"), save("older"));
        let files: [(&str, &[u8]); 3] = [
            ("alice", &current),
            ("alice.tmp", b"half a save"),
            ("alice.bak", &older),
        ];
        let (_tmp, run, r) = recover(&files);
        assert_eq!(players(&run), [file("alice", &current)]);
        assert_eq!(kept(&run), [file("alice.1", &older)]);
        assert_eq!((r.removed, r.restored.len(), r.unreadable.len()), (1, 0, 0));

        // A readable NAME.tmp is moved too, never deleted.
        let (_tmp, run, r) = recover(&[("alice", &current), ("alice.tmp", &older)]);
        assert_eq!(players(&run), [file("alice", &current)]);
        assert_eq!(kept(&run), [file("alice.1", &older)]);
        assert_eq!(r.removed, 0);
    }

    #[test]
    fn an_unreadable_save_is_replaced_by_a_readable_copy() {
        let (current, older) = (save("current"), save("older"));
        let (_tmp, run, r) = recover(&[("alice", &cut(&current)), ("alice.bak", &older)]);
        assert_eq!(players(&run), [file("alice", &older)]);
        assert_eq!(kept(&run), [file("alice.1", &cut(&current))]);
        assert_eq!(r.restored, [("a/alice".to_string(), ".bak")]);
        assert!(r.unreadable.is_empty());
    }

    #[test]
    fn an_unreadable_save_without_a_readable_copy_stays() {
        let x = save("x");
        let (_tmp, run, r) = recover(&[("alice", &grown(&x)), ("alice.bak", b"junk")]);
        assert_eq!(players(&run), [file("alice", &grown(&x))]);
        assert_eq!(kept(&run), [file("alice.1", b"junk")]);
        assert_eq!(r.unreadable, ["a/alice"]);
    }

    #[test]
    fn a_first_save_or_a_lone_backup_is_restored() {
        let x = save("x");
        let (_tmp, run, r) = recover(&[("alice.tmp", &x)]);
        assert_eq!(players(&run), [file("alice", &x)]);
        assert_eq!(r.restored, [("a/alice".to_string(), ".tmp")]);
        let (_tmp, run, r) = recover(&[("alice.bak", &x)]);
        assert_eq!(players(&run), [file("alice", &x)]);
        assert_eq!(r.restored, [("a/alice".to_string(), ".bak")]);
    }

    /// Sets the modification time of players.d/a/alice and panic.d/alice.
    fn dated(run: &Path, live_secs: u64, crash_secs: u64) {
        let at = |secs| std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        for (path, secs) in [
            ("lib/players.d/a/alice", live_secs),
            ("lib/panic.d/alice", crash_secs),
        ] {
            let f = File::options().write(true).open(run.join(path)).unwrap();
            f.set_modified(at(secs)).unwrap();
        }
    }

    /// `recover_with`, with alice dated before (or after) the crash save.
    fn crash_case(live: &[u8], crash: &[u8], crash_is_newer: bool) -> (TempDir, PathBuf, Recovery) {
        let tmp = TempDir::new("crash");
        let run = tmp.path().join("run");
        let rt = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        fs::write(rt.lib.join("players.d/a/alice"), live).unwrap();
        fs::write(rt.lib.join("panic.d/alice"), crash).unwrap();
        let (a, b) = if crash_is_newer {
            (1000, 2000)
        } else {
            (2000, 1000)
        };
        dated(&rt.dir, a, b);
        let again = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        (tmp, again.dir, again.recovery)
    }

    #[test]
    fn a_newer_crash_save_is_installed_and_the_previous_save_kept() {
        let (before, crash) = (save("before the crash"), save("as it crashed"));
        let (_tmp, run, r) = crash_case(&before, &crash, true);
        assert_eq!(players(&run), [file("alice", &crash)]);
        assert_eq!(kept(&run), [file("alice.1", &before)]);
        assert_eq!(
            r.crash_saves,
            [("a/alice".to_string(), run.join("character-backups/alice.1"))]
        );
        assert_eq!(contents(&run.join("lib/panic.d")), []);
    }

    #[test]
    fn a_crash_save_older_than_the_save_is_set_aside() {
        let (after, crash) = (save("saved since"), save("as it crashed"));
        let (_tmp, run, r) = crash_case(&after, &crash, false);
        assert_eq!(players(&run), [file("alice", &after)]);
        assert_eq!(kept(&run), [file("alice.1", &crash)]);
        assert_eq!(r.set_aside[0].0, "panic.d/alice");
        assert!(r.crash_saves.is_empty());
    }

    #[test]
    fn an_unreadable_crash_save_is_set_aside_and_a_readable_one_replaces_an_unreadable_save() {
        let (good, crash) = (save("good"), save("as it crashed"));
        let (_tmp, run, r) = crash_case(&good, &cut(&crash), true);
        assert_eq!(players(&run), [file("alice", &good)]);
        assert_eq!(kept(&run), [file("alice.1", &cut(&crash))]);
        assert!(r.crash_saves.is_empty());

        // Older, but the only readable save.
        let (_tmp, run, r) = crash_case(&cut(&good), &crash, false);
        assert_eq!(players(&run), [file("alice", &crash)]);
        assert_eq!(kept(&run), [file("alice.1", &cut(&good))]);
        assert_eq!(r.crash_saves.len(), 1);
    }

    #[test]
    fn a_deleted_character_stays_deleted() {
        let crash = save("as it crashed");
        let (_tmp, run, r) = recover_with(&[], &[("alice", &crash), ("odd.name", b"?")]);
        assert_eq!(players(&run), []);
        assert_eq!(kept(&run), [file("alice.1", &crash)]);
        assert!(r.crash_saves.is_empty() && r.unreadable.is_empty());
        // Not a character's crash save: left alone.
        assert!(run.join("lib/panic.d/odd.name").exists());
    }

    #[test]
    fn recovery_killed_part_way_is_finished_by_the_next_start() {
        let (before, crash, older) = (save("before"), save("crash"), save("older"));
        let tmp = TempDir::new("rerun");
        let run = tmp.path().join("run");
        let rt = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        fs::write(rt.lib.join("players.d/a/alice"), &before).unwrap();
        fs::write(rt.lib.join("players.d/a/alice.bak"), &older).unwrap();
        fs::write(rt.lib.join("panic.d/alice"), &crash).unwrap();
        dated(&rt.dir, 1000, 2000);
        // Killed after step 2 copied alice aside, before the rename.
        crate::backups::copy(&rt.dir, "alice", &rt.lib.join("players.d/a/alice")).unwrap();
        let r = prepare(&source(&tmp), &run, Use::Serve).unwrap().recovery;
        assert_eq!(players(&rt.dir), [file("alice", &crash)]);
        let kept = kept(&rt.dir);
        assert_eq!(
            kept.len(),
            3,
            "{:?}",
            kept.iter().map(|k| &k.0).collect::<Vec<_>>()
        );
        assert!(kept.contains(&file("alice.2", &older)));
        assert_eq!(r.crash_saves.len(), 1);
        // And a third start finds nothing left to do.
        let r = prepare(&source(&tmp), &run, Use::Serve).unwrap().recovery;
        assert_eq!(r, Recovery::default());
    }

    /// alice's save cut inside its second object, after "a l" of "a long sword", and what
    /// step 4 makes of it: the sword back in the inventory, and no aliases.
    fn cut_and_mended() -> (Vec<u8>, Vec<u8>) {
        let whole = save("x");
        let aliases_at = u32::from_le_bytes(whole[16..20].try_into().unwrap()) as usize;
        let objects = crate::saves::cut_off(&whole[..aliases_at]).unwrap().objects;
        let second = objects[1].start;
        let damaged = whole[..second + crate::saves::OBJECT_FIXED + 6 + 4].to_vec();
        let mut mended = whole[..aliases_at].to_vec();
        let place = second + crate::saves::object_place(&whole[second..]).unwrap();
        mended[place..place + 6].copy_from_slice(&[0xff, 0xff, 0, 0, 2, 0]);
        mended.push(0);
        assert_eq!(crate::saves::check(&mended), Ok(()));
        (damaged, mended)
    }

    /// `recover`, with bob's save in players.d/b to complete alice's sword from, and
    /// `god` as gods.d/a/alice.
    fn mend_case(files: &[(&str, &[u8])], god: Option<&[u8]>) -> (TempDir, PathBuf, Recovery) {
        let tmp = TempDir::new("mend");
        let run = tmp.path().join("run");
        let rt = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        fs::remove_file(rt.lib.join("players.d/a/alice")).unwrap();
        fs::write(rt.lib.join("players.d/b/bob"), save("bob")).unwrap();
        for (name, contents) in files {
            fs::write(rt.lib.join("players.d/a").join(name), contents).unwrap();
        }
        if let Some(god) = god {
            fs::write(rt.lib.join("gods.d/a/alice"), god).unwrap();
        }
        let again = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        (tmp, again.dir, again.recovery)
    }

    #[test]
    fn a_cut_off_save_is_mended_and_the_damaged_file_kept() {
        let (damaged, mended) = cut_and_mended();
        let (tmp, run, r) = mend_case(&[("alice", &damaged)], None);
        assert_eq!(players(&run), [file("alice", &mended)]);
        assert_eq!(kept(&run), [file("alice.1", &damaged)]);
        let cut = crate::mend::Cut::InItems {
            were: 2,
            whole: 1,
            through: crate::mend::Through::Completed {
                short: "a long sword".to_string(),
                from: 1,
            },
        };
        let kept_as = run.join("character-backups/alice.1");
        let expected = [Mending {
            character: "a/alice".to_string(),
            cut,
            kept: kept_as,
        }];
        assert_eq!(r.mended, expected);
        assert!(r.unreadable.is_empty() && r.set_aside.is_empty());
        // Mended once: the next start finds nothing to do.
        let r = prepare(&source(&tmp), &run, Use::Serve).unwrap().recovery;
        assert_eq!(r, Recovery::default());
    }

    #[test]
    fn a_mending_killed_part_way_is_finished_by_the_next_start() {
        let (damaged, mended) = cut_and_mended();
        // Killed after the copy, as NAME.mended was being written.
        let tmp = TempDir::new("mend-killed");
        let run = tmp.path().join("run");
        let rt = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        let alice = rt.lib.join("players.d/a/alice");
        fs::write(&alice, &damaged).unwrap();
        fs::write(rt.lib.join("players.d/b/bob"), save("bob")).unwrap();
        crate::backups::copy(&rt.dir, "alice", &alice).unwrap();
        fs::write(alice.with_extension("mended"), &mended[..100]).unwrap();
        let r = prepare(&source(&tmp), &run, Use::Serve).unwrap().recovery;
        assert_eq!(players(&rt.dir), [file("alice", &mended)]);
        // The same copy is not kept twice.
        assert_eq!(kept(&rt.dir), [file("alice.1", &damaged)]);
        assert_eq!(r.mended.len(), 1);
        assert!(r.set_aside.is_empty());
    }

    #[test]
    fn a_leftover_mended_file_beside_a_save_that_needs_none_is_set_aside() {
        let x = save("x");
        let (_tmp, run, r) = mend_case(&[("alice", &x), ("alice.mended", &x)], None);
        assert_eq!(players(&run), [file("alice", &x)]);
        assert_eq!(kept(&run), [file("alice.1", &x)]);
        assert_eq!(r.set_aside[0].0, "players.d/a/alice.mended");
        assert!(r.mended.is_empty());
    }

    #[test]
    fn a_deleted_character_is_not_mended() {
        let (damaged, mended) = cut_and_mended();
        // As a kill while NAME.mended was written leaves it, had the player then deleted the
        // character: a half-written NAME.mended, itself cut off, and the copy of NAME.
        let half = &mended[..mended.len() - 5];
        let tmp = TempDir::new("mend-deleted");
        let run = tmp.path().join("run");
        let rt = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        fs::remove_file(rt.lib.join("players.d/a/alice")).unwrap();
        fs::write(rt.lib.join("players.d/a/alice.mended"), half).unwrap();
        let backups = rt.dir.join(crate::backups::FOLDER);
        fs::create_dir(&backups).unwrap();
        fs::write(backups.join("alice.1"), &damaged).unwrap();
        let r = prepare(&source(&tmp), &run, Use::Serve).unwrap().recovery;
        assert_eq!(players(&rt.dir), []);
        assert_eq!(
            kept(&rt.dir),
            [file("alice.1", &damaged), file("alice.2", half)]
        );
        assert!(r.mended.is_empty() && r.unreadable.is_empty());
        // Nor is a save damaged in another way: here, its version.
        let mut other = damaged.clone();
        other[4] = 32;
        let (_tmp, run, r) = mend_case(&[("alice", &other)], None);
        assert_eq!(players(&run), [file("alice", &other)]);
        assert!(r.mended.is_empty() && kept(&run).is_empty());
    }

    /// A mending that [`crate::mend::mend`] refuses leaves the save as it is, says why, and
    /// keeps no copy. Here the item before the cut has the last number there is, so the item
    /// that the cut went through cannot have one.
    #[test]
    fn a_refused_mending_leaves_the_save_and_says_why() {
        let (mut damaged, _) = cut_and_mended();
        let objects_at = u32::from_le_bytes(damaged[12..16].try_into().unwrap()) as usize;
        let first = objects_at + 2;
        let ident = first + crate::saves::object_place(&damaged[first..]).unwrap() + 4;
        damaged[ident..ident + 2].copy_from_slice(&i16::MAX.to_le_bytes());
        let leftover = b"half a mended save";
        let files: [(&str, &[u8]); 2] = [("alice", &damaged), ("alice.mended", leftover)];
        let (_tmp, run, r) = mend_case(&files, None);
        assert_eq!(players(&run), [file("alice", &damaged)]);
        assert_eq!(kept(&run), [file("alice.1", leftover)]);
        let refused = crate::mend::Refused::NoItemNumber;
        assert_eq!(r.not_mended, [("a/alice".to_string(), refused)]);
        assert!(r.mended.is_empty() && r.unreadable.is_empty());
        assert_eq!(r.set_aside[0].0, "players.d/a/alice.mended");
    }

    #[test]
    fn a_readable_copy_comes_first() {
        let (damaged, _) = cut_and_mended();
        let older = save("older");
        let (_tmp, run, r) = mend_case(&[("alice", &damaged), ("alice.bak", &older)], None);
        assert_eq!(players(&run), [file("alice", &older)]);
        assert_eq!(kept(&run), [file("alice.1", &damaged)]);
        assert!(r.mended.is_empty());
    }

    #[test]
    fn a_god_whose_copy_in_gods_d_is_readable_is_left_for_the_owner() {
        let (damaged, _) = cut_and_mended();
        let god = save("god");
        let (tmp, run, r) = mend_case(&[("alice", &damaged)], Some(&god));
        assert_eq!(players(&run), [file("alice", &damaged)]);
        assert_eq!(kept(&run), [file("alice.1", &god)]);
        let kept_as = run.join("character-backups/alice.1");
        assert_eq!(r.gods_copies, [("a/alice".to_string(), kept_as.clone())]);
        assert!(r.mended.is_empty() && r.unreadable.is_empty());
        // Said again at each start, with no second copy.
        let r = prepare(&source(&tmp), &run, Use::Serve).unwrap().recovery;
        assert_eq!(r.gods_copies, [("a/alice".to_string(), kept_as)]);
        assert_eq!(kept(&run).len(), 1);
        // A copy in gods.d that is cut off too does not count.
        let (_tmp, run, r) = mend_case(&[("alice", &damaged)], Some(&damaged));
        assert_eq!(r.mended.len(), 1);
        assert_eq!(fs::read(run.join("lib/gods.d/a/alice")).unwrap(), damaged);
    }

    #[test]
    fn a_run_dir_made_by_an_older_tw_keeps_every_shipped_save() {
        // What tw serve made before recovery existed: lib/ with the shipped players.d and
        // gods.d (14 letter folders), no panic.d and no character-backups.
        let repo_lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lib");
        let tmp = TempDir::new("oldrun");
        let run = tmp.path().join("run");
        fs::create_dir_all(run.join("logs")).unwrap();
        fs::create_dir(run.join("lib")).unwrap();
        for dir in ["players.d", "gods.d"] {
            copy_tree(&repo_lib.join(dir), &run.join("lib").join(dir), false).unwrap();
        }
        fs::write(run.join(LOCK_FILE), "tw 1\nserver 2\n").unwrap();
        let before = tree(&run.join("lib"));
        assert!(before.len() > 1000, "the shipped saves are there");
        // One leftover that an unpatched server leaves: killed just before its last unlink.
        let (name, bytes) = before
            .iter()
            .find(|(name, bytes)| {
                name.starts_with("players.d/") && crate::saves::check(bytes).is_ok()
            })
            .expect("a readable shipped save");
        let bak = run.join("lib").join(format!("{name}.bak"));
        fs::write(&bak, bytes).unwrap();

        let rt = prepare(Path::new("/nonexistent"), &run, Use::Serve).unwrap();
        assert!(!rt.created);
        // No assert_eq on saves: a failure would print password hashes.
        let after = tree(&rt.lib);
        let changed: Vec<&String> = before
            .keys()
            .filter(|f| after.get(*f) != before.get(*f))
            .collect();
        let cut = ["players.d/k/krin", "players.d/m/maxx"];
        assert!(
            changed == cut && after.len() == before.len(),
            "changed: {changed:?}"
        );
        assert!(!bak.exists());
        let r = &rt.recovery;
        assert_eq!(r.set_aside.len(), 1);
        assert_eq!(r.set_aside[0].0, format!("{name}.bak"));
        assert!(r.unreadable.is_empty() && r.restored.is_empty() && r.gods_copies.is_empty());
        assert!(rt.lib.join("gods.d/z").is_dir() && rt.lib.join("panic.d").is_dir());

        // The two saves that were cut off are mended: exact, and the same up to the cut.
        let said: Vec<String> = r
            .mended
            .iter()
            .map(|m| format!("{}: {}", m.character, m.cut))
            .collect();
        assert_eq!(
            said,
            [
                "k/krin: 58 of its 67 items are back; 9 items and any aliases it had are lost. \
                 The item that the cut went through, a scroll of recall, is completed from the \
                 919 whole items in players.d that begin the same way, and is in the inventory: \
                 where it was is not known",
                "m/maxx: 45 of its 48 items are back; 3 items and any aliases it had are lost. \
                 The item that the cut went through, A Golden crown, is completed from the 1 \
                 whole item in players.d that begins the same way, and is in the inventory: \
                 where it was is not known",
            ]
        );
        for (m, file) in r.mended.iter().zip(cut) {
            let (damaged, mended) = (&before[file], &after[file]);
            assert!(
                fs::read(&m.kept).unwrap() == *damaged,
                "{file} is kept as it was"
            );
            assert!(crate::saves::check(mended).is_ok(), "{file} is exact");
            let objects_at = u32::from_le_bytes(damaged[12..16].try_into().unwrap()) as usize;
            assert!(mended[..16] == damaged[..16], "{file}: header");
            assert!(
                mended[20..objects_at] == damaged[20..objects_at],
                "{file}: player"
            );
            let whole = crate::saves::cut_off(damaged).unwrap().objects;
            let last = whole.last().unwrap().end;
            assert!(
                mended[objects_at + 2..last] == damaged[objects_at + 2..last],
                "{file}"
            );
        }
    }

    /// What [`plan`]'s steps do to a character's files, done on names rather than files: where
    /// each file is at the end, by what it holds and where it was at the start (`None` for the
    /// mended save), what character-backups gained, and what was deleted.
    #[allow(clippy::type_complexity)]
    fn follow(
        f: &Files,
        plan: &Plan,
    ) -> (
        std::collections::HashMap<Slot, (Found, Option<Slot>)>,
        Vec<(Found, Option<Slot>)>,
        Vec<Found>,
    ) {
        use Found::*;
        let leftover = if f.mended { Damaged } else { Absent };
        let mut at: std::collections::HashMap<Slot, (Found, Option<Slot>)> = [
            (Slot::Live, f.live),
            (Slot::Tmp, f.tmp),
            (Slot::Bak, f.bak),
            (Slot::Crash, f.crash),
            (Slot::Gods, f.gods),
            (Slot::Mended, leftover),
        ]
        .map(|(slot, found)| (slot, (found, Some(slot))))
        .into();
        let (mut kept, mut deleted) = (Vec::new(), Vec::new());
        let absent = (Absent, None);
        for op in &plan.ops {
            match *op {
                Op::SetAside(slot) => {
                    assert_ne!(at[&slot].0, Absent, "{op:?} in {plan:?}");
                    kept.push(at.insert(slot, absent).unwrap());
                }
                Op::Restore(spare) => {
                    // NAME was moved aside first, if there was one.
                    assert_eq!(at[&Slot::Live].0, Absent, "{plan:?}");
                    let copy = at.insert(spare.slot(), absent).unwrap();
                    at.insert(Slot::Live, copy);
                }
                Op::UseCrashSave => {
                    kept.push(at[&Slot::Live]);
                    let crash = at.insert(Slot::Crash, absent).unwrap();
                    at.insert(Slot::Live, crash);
                }
                Op::DeleteTmp => deleted.push(at.insert(Slot::Tmp, absent).unwrap().0),
                Op::KeepGodsCopy => kept.push(at[&Slot::Gods]),
                Op::Mend => {
                    assert_eq!(at[&Slot::Live].0, Cut, "{plan:?}");
                    kept.push(at[&Slot::Live]);
                    at.insert(Slot::Mended, absent);
                    at.insert(Slot::Live, (Exact, None));
                }
            }
        }
        (at, kept, deleted)
    }

    /// The rules of spec/save.spock that the choice of steps alone can keep or break, for
    /// every combination of a character's files. Whether a kill between any two steps leaves
    /// files that the next start finishes is checked with real files, in conformance/.
    #[test]
    fn the_plan_keeps_the_rules_for_every_combination_of_files() {
        use Found::*;
        let at = |secs| Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs));
        let all = [Absent, Exact, Cut, Damaged];
        let mut checked = 0;
        for (live, tmp, bak, crash) in all.into_iter().flat_map(|live| {
            all.into_iter().flat_map(move |tmp| {
                all.into_iter()
                    .flat_map(move |bak| all.map(|crash| (live, tmp, bak, crash)))
            })
        }) {
            for gods in [Absent, Exact, Cut] {
                for mended in [false, true] {
                    // The crash save older than NAME and NAME.tmp, or newer than both.
                    for crash_written in [1, 30] {
                        let f = Files {
                            live,
                            tmp,
                            bak,
                            crash,
                            gods,
                            mended,
                            written: [at(10), at(20), at(5), at(crash_written)],
                        };
                        let plan = plan(&f);
                        let what = format!("{f:?}\n{plan:?}");
                        let (after, kept, deleted) = follow(&f, &plan);
                        let live_after = after[&Slot::Live];
                        let somewhere = |file| after.values().chain(&kept).any(|x| *x == file);
                        let before = [(Slot::Live, live), (Slot::Tmp, tmp), (Slot::Bak, bak)];
                        let in_players = before.iter().any(|(_, x)| *x != Absent);

                        // No readable save is ever lost. Nor is a NAME that was cut off: a
                        // NAME.tmp that a kill cut off is only half a save, and is deleted.
                        assert!(!deleted.contains(&Exact), "{what}");
                        for (slot, x) in before.into_iter().chain([(Slot::Crash, crash)]) {
                            if x == Exact || x == Cut && slot == Slot::Live {
                                assert!(somewhere((x, Some(slot))), "{slot:?} lost: {what}");
                            }
                        }
                        // gods.d is only ever copied.
                        assert_eq!(after[&Slot::Gods], (gods, Some(Slot::Gods)), "{what}");
                        // Every leftover is dealt with, and NAME.mended never stays.
                        for slot in [Slot::Tmp, Slot::Bak, Slot::Crash, Slot::Mended] {
                            assert_eq!(after[&slot].0, Absent, "{slot:?} left: {what}");
                        }
                        // A deleted character stays deleted.
                        if !in_players {
                            assert_eq!(live_after.0, Absent, "{what}");
                        }
                        // A readable save of the server wins over any other. A crash save
                        // needs a NAME: without one, the player deleted the character.
                        let readable_left = before.iter().any(|(_, x)| *x == Exact)
                            || crash == Exact && live != Absent;
                        if readable_left {
                            assert!(live_after.0 == Exact && live_after.1.is_some(), "{what}");
                        }
                        // A save that was cut off is mended where nothing readable is beside it,
                        // a gods.d copy included, and only there.
                        let mendable = live == Cut && !readable_left && gods != Exact;
                        assert_eq!(live_after == (Exact, None), mendable, "{what}");
                        // The outcome says what NAME is.
                        let outcome = match live_after {
                            (Exact, None) => Outcome::Mended,
                            (Exact, Some(_)) => Outcome::Readable,
                            (Cut, _) if gods == Exact => Outcome::LeftForOwner,
                            _ if in_players => Outcome::Unreadable,
                            _ => Outcome::Deleted,
                        };
                        assert_eq!(plan.outcome, outcome, "{what}");
                        // The next start has nothing left to do but say again that the god's
                        // copy is there, which it does not copy a second time.
                        let again = Files {
                            live: live_after.0,
                            tmp: Absent,
                            bak: Absent,
                            crash: Absent,
                            mended: false,
                            ..f
                        };
                        let again = super::plan(&again);
                        let left = if outcome == Outcome::LeftForOwner {
                            vec![Op::KeepGodsCopy]
                        } else {
                            Vec::new()
                        };
                        assert_eq!(again.ops, left, "{what}");
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 4 * 4 * 4 * 4 * 3 * 2 * 2);
    }

    /// Every file under `root`, by path relative to it, with its contents.
    fn tree(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        let mut files = std::collections::BTreeMap::new();
        let mut dirs = vec![root.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    let name = path
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned();
                    files.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        files
    }

    #[test]
    fn every_letter_has_its_folders() {
        let tmp = TempDir::new("letters");
        let rt = prepare(&source(&tmp), &tmp.path().join("run"), Use::Serve).unwrap();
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
        prepare(&source(&tmp), &run, Use::Sandbox { fresh: true }).unwrap();
        // What a kill partway through deleting the old lib/ leaves.
        fs::rename(run.join("lib"), run.join("lib.discard")).unwrap();
        fs::remove_file(run.join("lib.discard/tinyworld.wld")).unwrap();
        let rt = prepare(&source(&tmp), &run, Use::Sandbox { fresh: false }).unwrap();
        assert!(rt.created, "lib/ is copied again");
        assert!(rt.lib.join("tinyworld.wld").is_file());
        assert!(!run.join("lib.discard").exists());
    }

    #[test]
    fn a_sandbox_replaces_its_own_lib() {
        let tmp = TempDir::new("fresh");
        let run = tmp.path().join("sandbox");
        let first = prepare(&source(&tmp), &run, Use::Sandbox { fresh: true }).unwrap();
        assert!(is_sandbox(&run));
        write(&first.lib.join("players.d/b/bob"), "made in the sandbox");
        let kept = prepare(&source(&tmp), &run, Use::Sandbox { fresh: false }).unwrap();
        assert!(kept.lib.join("players.d/b/bob").exists(), "--keep");
        let again = prepare(&source(&tmp), &run, Use::Sandbox { fresh: true }).unwrap();
        assert!(again.created);
        assert!(!again.lib.join("players.d/b/bob").exists());
        assert!(again.lib.join("players.d/a/alice").is_file());
    }

    #[test]
    fn a_sandbox_never_replaces_characters_it_did_not_make() {
        let tmp = TempDir::new("guard");
        let run = tmp.path().join("run");
        let rt = prepare(&source(&tmp), &run, Use::Serve).unwrap();
        write(
            &rt.lib.join("players.d/b/bob"),
            "a character made in the game",
        );
        let before = tree(&run);
        for fresh in [true, false] {
            let err = prepare(&source(&tmp), &run, Use::Sandbox { fresh })
                .err()
                .expect("refused")
                .to_string();
            assert!(err.contains("did not make"), "{err}");
        }
        assert_eq!(tree(&run), before, "nothing in run/ changed");
        assert!(!is_sandbox(&run));

        // And the other way round: a sandbox is no place for characters to keep.
        let sandbox = tmp.path().join("sandbox");
        prepare(&source(&tmp), &sandbox, Use::Sandbox { fresh: true }).unwrap();
        let err = prepare(&source(&tmp), &sandbox, Use::Serve)
            .err()
            .expect("refused");
        assert!(err.to_string().contains("is a sandbox"), "{err}");
    }

    #[test]
    fn a_sandbox_from_before_the_mark_is_still_one() {
        let tmp = TempDir::new("oldsandbox");
        let run = tmp.path().join("sandbox");
        let rt = prepare(&source(&tmp), &run, Use::Sandbox { fresh: true }).unwrap();
        fs::remove_file(run.join(SANDBOX_MARK)).unwrap();
        assert!(prepare(&source(&tmp), &run, Use::Sandbox { fresh: true }).is_err());
        fs::create_dir(rt.logs.join("sanitizer")).unwrap();
        prepare(&source(&tmp), &run, Use::Sandbox { fresh: true }).unwrap();
        assert!(run.join(SANDBOX_MARK).exists());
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
        // Simulate tw dying: its own handle goes away, and the pid it recorded for
        // itself would be dead. The server recorded its own.
        drop(lock);
        let recorded = fs::read_to_string(dir.join(LOCK_FILE)).unwrap();
        let ours = format!("tw {}\n", std::process::id());
        assert_eq!(recorded, format!("{ours}server {}\n", child.id()));
        fs::write(dir.join(LOCK_FILE), recorded.replace(&ours, "tw 999999\n")).unwrap();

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
