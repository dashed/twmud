//! `tw make-god` and `tw set-password`: change one saved character while no server runs.
//!
//! Nobody can become a god from inside a new game: only a god can make another, and the
//! code that made the first player one is disabled (act.wizard.c, `do_start`). Both
//! commands therefore edit the save in `DIR/lib/players.d`:
//!
//! - they hold the directory's [`DirLock`], so no server is using the save;
//! - they first recover interrupted saves, as `tw serve` does, so that they change the
//!   save that the next server would load;
//! - they refuse a save that does not check as exact, and the repository's own `lib/`;
//! - they change only the fields named below, and keep every other byte;
//! - they first keep a copy of the old save in [`backups`];
//! - they replace the save with a rename, so it is always either the old or the new one.
//!
//! The copies of gods that the server keeps in `gods.d` are left alone. It writes them
//! but never reads them.

use std::ffi::{CStr, CString, c_char};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::mem::ManuallyDrop;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::backups;
use crate::error::{Context, Error, Result};
use crate::repo;
use crate::runtime::{self, DirLock};
use crate::saves::{self, Fields};
use crate::serve;
use crate::signals;
use crate::term::Terminal;

/// What the game's own `wizset init NAME project_manager` sets. Trust gives access to
/// `wizset` and lifts the level limits on commands, so levels need no change; each god
/// command also needs its bit in the command set. The position is only a title.
const MAX_TRUST: u8 = 10;
const PROJECT_MANAGER: u32 = 1;
const ALL_COMMANDS: u32 = u32::MAX;

/// `_parse_name` in interpreter.c accepts this many letters.
const MAX_NAME: usize = 16;
const MAX_PASSWORD: usize = 10;
/// How much of a hash the game compares, and how much its `chpwd` command stores.
const HASH_LEN: usize = 10;
/// crypt(3) ignores the rest of the password.
const CRYPT_READS: usize = 8;

pub fn make_god(name: &str, dir: Option<PathBuf>) -> Result<ExitCode> {
    let character = Character::open(name, &runtime_dir(dir)?)?;
    let new = with_god_commands(&character.save, &character.fields);
    if new == character.save {
        println!("{} already has every god command.", character.name);
        return Ok(ExitCode::SUCCESS);
    }
    let backup = character.replace(&new)?;
    println!(
        "{} now has every god command. The save from before is {}.",
        character.name,
        backup.display()
    );
    Ok(ExitCode::SUCCESS)
}

pub fn set_password(name: &str, dir: Option<PathBuf>) -> Result<ExitCode> {
    let character = Character::open(name, &runtime_dir(dir)?)?;
    let password = ask_twice(&character.name)?;
    let hash = hash(&password, &character.name)?;
    let backup = character.replace(&with_password(&character.save, &character.fields, &hash))?;
    println!(
        "{} has a new password. The save from before is {}.",
        character.name,
        backup.display()
    );
    if password.len() > CRYPT_READS {
        println!("The game only looks at the first {CRYPT_READS} characters of a password.");
    }
    Ok(ExitCode::SUCCESS)
}

fn runtime_dir(dir: Option<PathBuf>) -> Result<PathBuf> {
    dir.map_or_else(repo::default_runtime_dir, Ok)
}

/// A character's save, in a runtime directory that stays locked for as long as this lives.
struct Character {
    /// As in the file name: lower case.
    name: String,
    dir: PathBuf,
    path: PathBuf,
    save: Vec<u8>,
    fields: Fields,
    _lock: DirLock,
}

impl Character {
    fn open(name: &str, dir: &Path) -> Result<Character> {
        // Letters only, as in the game. This also keeps the path inside players.d.
        if !(1..=MAX_NAME).contains(&name.len()) || !name.bytes().all(|b| b.is_ascii_alphabetic()) {
            return Err(Error::msg(format!(
                "a character's name is 1 to {MAX_NAME} letters"
            )));
        }
        let name = name.to_ascii_lowercase();

        // Checked before locking, which would leave a lock file in the directory.
        let lib = dir.join("lib");
        if !fs::symlink_metadata(&lib).is_ok_and(|m| m.is_dir()) {
            return Err(Error::msg(format!(
                "{} has no game data yet; run `tw serve` first",
                dir.display()
            )));
        }
        let dir = fs::canonicalize(dir).context(format_args!("resolving {}", dir.display()))?;
        if repo::is_checkout(&dir) {
            return Err(Error::msg(format!(
                "{} is the repository's own game data, which tw never changes; name a runtime directory such as run/",
                lib.display()
            )));
        }

        let lock = DirLock::acquire(&dir)?;
        serve::report_recovery(&runtime::recover_saves(&dir)?);
        let path = dir.join("lib/players.d").join(&name[..1]).join(&name);
        match fs::canonicalize(&path) {
            Ok(real) if real == path && path.is_file() => {}
            Ok(_) => {
                return Err(Error::msg(format!(
                    "{} is a link or not a file, so it was left alone",
                    path.display()
                )));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Error::msg(format!(
                    "there is no character called {name} in {}",
                    dir.join("lib/players.d").display()
                )));
            }
            Err(e) => return Err(e).context(format_args!("finding {}", path.display())),
        }
        let save = fs::read(&path).context(format_args!("reading {}", path.display()))?;
        let fields = saves::locate(&save).map_err(|problem| {
            Error::msg(format!(
                "{name}'s save is damaged, so it was left alone: {problem}"
            ))
        })?;
        Ok(Character {
            name,
            dir,
            path,
            save,
            fields,
            _lock: lock,
        })
    }

    /// Back the save up, then put `new` in its place. Returns where the backup is.
    fn replace(&self, new: &[u8]) -> Result<PathBuf> {
        saves::check(new)
            .map_err(|problem| Error::msg(format!("the changed save would be bad: {problem}")))?;
        let backup = backups::copy(&self.dir, &self.name, &self.path)
            .context(format_args!("backing up {}", self.path.display()))?;

        // Written beside the backups, so that a half-written save is never in players.d.
        let staged = backup.with_file_name(format!("{}.new", self.name));
        let install = || -> io::Result<()> {
            let mut file = File::create(&staged)?;
            file.set_permissions(fs::metadata(&self.path)?.permissions())?;
            file.write_all(new)?;
            file.sync_all()?;
            fs::rename(&staged, &self.path)
        };
        if let Err(e) = install() {
            let _ = fs::remove_file(&staged);
            return Err(e).context(format_args!("replacing {}", self.path.display()));
        }
        // The rename has happened. Failing to flush the directory entry does not undo it.
        if let Some(folder) = self.path.parent() {
            let _ = File::open(folder).and_then(|f| f.sync_all());
        }
        Ok(backup)
    }
}

fn with_god_commands(save: &[u8], at: &Fields) -> Vec<u8> {
    let mut new = save.to_vec();
    new[at.trust] = MAX_TRUST;
    new[at.god_position..][..4].copy_from_slice(&PROJECT_MANAGER.to_le_bytes());
    new[at.god_commands..][..4].copy_from_slice(&ALL_COMMANDS.to_le_bytes());
    new
}

fn with_password(save: &[u8], at: &Fields, hash: &str) -> Vec<u8> {
    let old_len = usize::from(save[at.password]);
    let hash_len = u8::try_from(hash.len()).expect("a hash is short");
    let mut new = save.to_vec();
    new.splice(
        at.password..at.password + 1 + old_len,
        std::iter::once(hash_len).chain(hash.bytes()),
    );
    // The objects and aliases sections have moved, so correct their offsets in the header.
    for at in [12, 16] {
        let old = i32::from_le_bytes(save[at..at + 4].try_into().expect("4 bytes"));
        let moved = old + i32::from(hash_len) - old_len as i32;
        new[at..at + 4].copy_from_slice(&moved.to_le_bytes());
    }
    new
}

/// The game's crypt(3) hash, as `chpwd` stores it: salted with the name, first 10 characters.
fn hash(password: &str, name: &str) -> Result<String> {
    // The salt is two characters. A one-letter name is doubled, or login would derive a
    // different salt from the hash than the one used here.
    let salt: String = name.chars().cycle().take(2).collect();
    let hash = crypt(password, &salt)
        .and_then(|h| h.get(..HASH_LEN).map(str::to_owned))
        .ok_or_else(|| {
            Error::msg("this system's crypt(3) can't make the game's password hashes")
        })?;
    // The comparison that login makes.
    if crypt(password, &hash).is_none_or(|h| !h.starts_with(&hash)) {
        return Err(Error::msg(
            "this system's crypt(3) does not accept its own hash, so the password was not changed",
        ));
    }
    Ok(hash)
}

fn crypt(password: &str, setting: &str) -> Option<String> {
    #[cfg_attr(not(target_os = "macos"), link(name = "crypt"))]
    unsafe extern "C" {
        #[link_name = "crypt"]
        fn c_crypt(key: *const c_char, setting: *const c_char) -> *mut c_char;
    }
    // crypt(3) returns a buffer that its next call overwrites.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().ok()?;
    let (key, setting) = (CString::new(password).ok()?, CString::new(setting).ok()?);
    // SAFETY: both arguments are valid C strings, and the result is null or a C string
    // that stays valid until the next call, which the lock holds off until it is copied.
    unsafe {
        let hash = c_crypt(key.as_ptr(), setting.as_ptr());
        if hash.is_null() {
            return None;
        }
        CStr::from_ptr(hash).to_str().ok().map(str::to_owned)
    }
}

/// The password as the game would take it, or why a player could not log in with it.
fn usable(typed: &[u8]) -> Result<String> {
    // The game skips spaces before a password.
    let password = typed.trim_ascii_start();
    let problem = if password.is_empty() {
        "the password is empty"
    } else if password.len() > MAX_PASSWORD {
        "the game allows at most 10 characters"
    } else if !password.iter().all(|b| (b' '..=b'~').contains(b)) {
        "the game only accepts plain ASCII letters, digits, punctuation and spaces"
    } else if password == b"!" || password[0] == b'^' {
        // process_input in comm.c expands these before login sees them.
        "the game treats `!` alone, and anything starting with `^`, as a command"
    } else {
        return Ok(password.iter().map(|&b| b as char).collect());
    };
    Err(Error::msg(format!("{problem}; nothing was changed")))
}

fn ask_twice(name: &str) -> Result<String> {
    let mut prompt = Prompt::new()?;
    let password = usable(&prompt.ask(&format!("New password for {name}: "))?)?;
    if usable(&prompt.ask("Type it again: ")?)? != password {
        return Err(Error::msg(
            "the two passwords are different; nothing was changed",
        ));
    }
    Ok(password)
}

/// Reads lines from stdin with the terminal's echo off. Dropping it restores the
/// terminal, also after Ctrl-C, which only wakes the read.
struct Prompt {
    stdin: ManuallyDrop<File>,
    wake: OwnedFd,
    terminal: Option<Terminal>,
    /// Read but not yet returned: piped input can arrive several lines at a time.
    pending: Vec<u8>,
}

impl Prompt {
    fn new() -> Result<Prompt> {
        let wake = signals::wake_pipe().context("creating signal pipe")?;
        signals::install(&[
            signals::SIGINT,
            signals::SIGTERM,
            signals::SIGHUP,
            signals::SIGQUIT,
        ])
        .context("installing signal handlers")?;
        let terminal = Terminal::stdin().context("reading terminal settings")?;
        if let Some(terminal) = &terminal {
            terminal
                .set_echo(false)
                .context("turning terminal echo off")?;
        }
        Ok(Prompt {
            // SAFETY: fd 0 stays open for the life of the process; ManuallyDrop never closes it.
            stdin: ManuallyDrop::new(unsafe { File::from_raw_fd(libc::STDIN_FILENO) }),
            wake,
            terminal,
            pending: Vec::new(),
        })
    }

    fn ask(&mut self, question: &str) -> Result<Vec<u8>> {
        eprint!("{question}");
        let line = self.line();
        if self.terminal.is_some() {
            eprintln!(); // the Enter that was not echoed
        }
        line
    }

    fn line(&mut self) -> Result<Vec<u8>> {
        let cancelled = || Error::msg("cancelled; nothing was changed");
        let mut buf = [0u8; 256];
        loop {
            if let Some(end) = self.pending.iter().position(|&b| b == b'\n') {
                let mut line: Vec<u8> = self.pending.drain(..=end).collect();
                line.pop();
                return Ok(line);
            }
            let poll = |fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let mut fds = [poll(self.wake.as_raw_fd()), poll(libc::STDIN_FILENO)];
            // SAFETY: fds is a valid array of pollfd for the duration of the call.
            if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) } < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e).context("waiting for the password");
            }
            if signals::received() > 0 {
                return Err(cancelled());
            }
            match self.stdin.read(&mut buf) {
                Ok(0) if self.pending.is_empty() => return Err(cancelled()),
                Ok(0) => return Ok(std::mem::take(&mut self.pending)),
                Ok(n) => self.pending.extend(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e).context("reading the password"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::os::unix::fs::{PermissionsExt, symlink};

    /// A runtime directory whose only character is `tester`.
    fn runtime(label: &str) -> (TempDir, PathBuf, PathBuf) {
        let tmp = TempDir::new(label);
        let dir = fs::canonicalize(tmp.path()).unwrap().join("run");
        let save = dir.join("lib/players.d/t/tester");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        fs::write(&save, saves::tests::save("A tester stands here.")).unwrap();
        (tmp, dir, save)
    }

    fn refusal(name: &str, dir: &Path) -> String {
        match Character::open(name, dir) {
            Ok(_) => panic!("{name} was opened"),
            Err(e) => e.to_string(),
        }
    }

    fn u32_at(save: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(save[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn make_god_changes_only_the_god_fields() {
        let (_tmp, dir, path) = runtime("god");
        let old = fs::read(&path).unwrap();
        let _ = make_god("Tester", Some(dir.clone())).unwrap();

        let new = fs::read(&path).unwrap();
        let at = saves::locate(&new).unwrap();
        assert_eq!(new[at.trust], 10);
        assert_eq!(u32_at(&new, at.god_position), 1);
        assert_eq!(u32_at(&new, at.god_commands), u32::MAX);
        assert_eq!(with_god_commands(&new, &at), new);
        let mut undone = new;
        undone[at.trust] = old[at.trust];
        for field in [at.god_position, at.god_commands] {
            undone[field..field + 4].copy_from_slice(&old[field..field + 4]);
        }
        assert_eq!(undone, old);

        assert_eq!(
            fs::read(dir.join(backups::FOLDER).join("tester.1")).unwrap(),
            old
        );
    }

    #[test]
    fn a_new_password_moves_the_rest_of_the_save_unchanged() {
        let old = saves::tests::save("A tester stands here.");
        let at = saves::locate(&old).unwrap();
        let old_end = at.password + 1 + usize::from(old[at.password]);
        for hash in [
            "tenletters",
            "thirteenchars",
            "a-hash-longer-than-the-old-one",
        ] {
            let new = with_password(&old, &at, hash);
            assert_eq!(saves::check(&new), Ok(()));
            assert_eq!(new[..12], old[..12]);
            assert_eq!(new[20..at.password], old[20..at.password]);
            assert_eq!(usize::from(new[at.password]), hash.len());
            let new_end = at.password + 1 + hash.len();
            assert_eq!(&new[at.password + 1..new_end], hash.as_bytes());
            assert_eq!(new[new_end..], old[old_end..]);
        }
    }

    #[test]
    fn replacing_keeps_the_mode_and_numbers_the_backups() {
        let (_tmp, dir, path) = runtime("replace");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let character = Character::open("tester", &dir).unwrap();
        for (n, hash) in [(1, "firsthash1"), (2, "secondhash")] {
            let old = fs::read(&path).unwrap();
            let new = with_password(&character.save, &character.fields, hash);
            let backup = character.replace(&new).unwrap();
            assert_eq!(
                backup,
                dir.join(backups::FOLDER).join(format!("tester.{n}"))
            );
            assert_eq!(fs::read(&backup).unwrap(), old);
            assert_eq!(fs::read(&path).unwrap(), new);
        }
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        // Nothing but the save itself may be left where the server loads players from.
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn hashes_are_the_games() {
        // Traditional DES crypt of "password" with the salt "ab", cut to 10 characters.
        assert_eq!(hash("password", "abel").unwrap(), "abJnggxhB/");
        assert_eq!(hash("passwordXY", "abel").unwrap(), "abJnggxhB/");
        // A one-letter name still gives a hash that login accepts, which hash() checks.
        assert!(hash("password", "a").unwrap().starts_with("aa"));
    }

    #[test]
    fn passwords_follow_the_games_rules() {
        for (typed, taken) in [
            ("  secret", "secret"),
            ("0123456789", "0123456789"),
            ("a b!^", "a b!^"),
        ] {
            assert_eq!(usable(typed.as_bytes()).unwrap(), taken);
        }
        for typed in [
            "",
            "   ",
            "01234567890",
            "tab\there",
            "caf\u{e9}",
            "!",
            "^a^b",
        ] {
            assert!(usable(typed.as_bytes()).is_err(), "{typed:?} was accepted");
        }
    }

    #[test]
    fn refuses_while_the_directory_is_locked() {
        let (_tmp, dir, path) = runtime("locked");
        let old = fs::read(&path).unwrap();
        let server = DirLock::acquire(&dir).unwrap();
        assert!(refusal("tester", &dir).contains("in use"));
        assert_eq!(fs::read(&path).unwrap(), old);
        drop(server);
    }

    #[test]
    fn recovers_an_interrupted_save_first() {
        let (_tmp, dir, path) = runtime("interrupted");
        fs::rename(&path, path.with_extension("bak")).unwrap();
        let character = Character::open("tester", &dir).unwrap();
        assert_eq!(character.path, path);
        assert!(path.is_file());
    }

    #[test]
    fn refuses_a_checkout_without_touching_it() {
        let (_tmp, dir, _) = runtime("checkout");
        fs::create_dir(dir.join("src")).unwrap();
        fs::write(dir.join("src/Makefile"), "").unwrap();
        assert!(refusal("tester", &dir).contains("the repository's own"));
        assert!(!dir.join(crate::runtime::LOCK_FILE).exists());
    }

    #[test]
    fn refuses_names_the_game_would_not_take() {
        let (_tmp, dir, _) = runtime("names");
        for name in ["", "../t/tester", "tester.bak", "zoë", "seventeenletterss"] {
            assert!(refusal(name, &dir).contains("1 to 16 letters"), "{name:?}");
        }
        assert!(refusal("nobody", &dir).contains("no character called nobody"));
    }

    #[test]
    fn refuses_missing_data_links_and_damaged_saves() {
        let (tmp, dir, path) = runtime("damaged");
        assert!(refusal("tester", &tmp.path().join("none")).contains("run `tw serve` first"));
        assert!(!tmp.path().join("none").exists());

        symlink(&path, dir.join("lib/players.d/t/twin")).unwrap();
        assert!(refusal("twin", &dir).contains("is a link"));
        symlink(dir.join("lib"), tmp.path().join("lib")).unwrap();
        assert!(refusal("tester", tmp.path()).contains("no game data"));

        // A byte too many. A save that is only cut off would be mended first, as at a start.
        let grown = [fs::read(&path).unwrap(), vec![0]].concat();
        fs::write(&path, &grown).unwrap();
        assert!(refusal("tester", &dir).contains("damaged"));
        assert_eq!(fs::read(&path).unwrap(), grown);
    }
}
