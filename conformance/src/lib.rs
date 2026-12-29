//! Shared parts of the conformance tests. See README.md for what each test shows.

pub mod arrivals;
pub mod asked;
pub mod auction;
pub mod bank;
pub mod blow;
pub mod boards;
pub mod calendar;
pub mod casting;
pub mod combat;
pub mod commands;
pub mod compare;
pub mod compile;
pub mod corpse;
pub mod counters;
pub mod counts;
pub mod deeds;
pub mod disk;
pub mod doors;
pub mod drive;
pub mod duels;
pub mod effects;
pub mod evidence;
pub mod fights;
pub mod fileops;
pub mod find;
pub mod following;
pub mod guilds;
pub mod held;
pub mod hero;
pub mod hour;
pub mod inventory;
pub mod keeps;
pub mod land;
pub mod life;
pub mod lockstep;
pub mod logins;
pub mod mail;
pub mod monsters;
pub mod movement;
pub mod notes;
pub mod places;
pub mod plants;
pub mod playable;
pub mod players;
pub mod position;
pub mod program_list;
pub mod programs;
pub mod properties;
pub mod pulse;
pub mod random;
pub mod recovery;
pub mod rent;
mod reported;
pub mod reward;
pub mod save;
pub mod saved;
pub mod server;
pub mod session;
pub mod shapes;
pub mod shops;
pub mod speech;
pub mod spells;
pub mod spock;
pub mod stat;
pub mod steps;
pub mod telling;
pub mod things;
pub mod together;
pub mod trails;
pub mod typed;
mod waits;
pub mod waking;
pub mod walks;
pub mod world;
pub mod zones;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, SystemTime};

/// The top of the checkout.
pub fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("conformance/ is in the repository")
}

/// The first directory that a process makes takes away what others left behind: see
/// [`delete_abandoned`].
const LEFT_TO_LOOK_AT: Duration = Duration::from_secs(4 * 60 * 60);

/// A new empty directory under the system's temporary directory. Tests delete theirs when
/// they pass; one that fails leaves its directory behind to look at, for some hours.
pub fn scratch(label: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    static OLD_ONES: Once = Once::new();
    OLD_ONES.call_once(|| delete_abandoned(&std::env::temp_dir(), LEFT_TO_LOOK_AT));
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tw-conf-{}-{n}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create a scratch directory");
    dir
}

/// Deletes the directories of [`scratch`] in `dir` whose process has ended, and in which nothing came
/// or went for so long.
pub fn delete_abandoned(dir: &Path, unchanged: Duration) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let process = name.to_str().and_then(|name| {
            let (process, _) = name.strip_prefix("tw-conf-")?.split_once('-')?;
            process.parse().ok().filter(|process| *process > 0)
        });
        let Some(process) = process else { continue };
        // SAFETY: signal 0 is not sent. It only asks whether there is such a process.
        let has_ended = unsafe { libc::kill(process, 0) } != 0
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
        let age = |changed: SystemTime| changed.elapsed().ok();
        let age = entry.metadata().and_then(|about| about.modified()).map(age);
        if has_ended && age.is_ok_and(|age| age.is_some_and(|age| age >= unchanged)) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// A scratch directory that this process needs until it ends, and that nobody has to look at.
pub fn scratch_for_process(label: &str) -> PathBuf {
    static DIRS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    extern "C" fn delete() {
        for dir in DIRS.lock().iter().flat_map(|dirs| dirs.iter()) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    let dir = scratch(label);
    let mut dirs = DIRS.lock().unwrap();
    if dirs.is_empty() {
        // SAFETY: `delete` cannot unwind, and only uses a static that is never dropped.
        unsafe { libc::atexit(delete) };
    }
    dirs.push(dir.clone());
    dir
}

/// The variable that has the dynamic loader load a library into a program first.
#[cfg(target_os = "macos")]
pub const PRELOAD: &str = "DYLD_INSERT_LIBRARIES";
#[cfg(not(target_os = "macos"))]
pub const PRELOAD: &str = "LD_PRELOAD";

/// Build `interpose/NAME.c`, a library that [`PRELOAD`] loads into a server.
pub fn interposer(name: &str) -> PathBuf {
    compile_interposer(name, "c", "cc", &[])
}

/// Build `interpose/NAME.cc` with the patched sources of a server.
pub fn interposer_with_sources(name: &str, build: compile::Build) -> PathBuf {
    let sources = format!("-I{}", compile::sources(build).display());
    // They are of 1995 to 2010.
    let options = ["-std=gnu++98", "-w", &sources];
    compile_interposer(name, "cc", "g++", &options)
}

/// Build the library `interpose/NAME.SUFFIX` with `compiler` and more `options`.
fn compile_interposer(name: &str, suffix: &str, compiler: &str, options: &[&str]) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("interpose/{name}.{suffix}"));
    let (kind, suffix): (&[&str], _) = if cfg!(target_os = "macos") {
        (&["-dynamiclib"], "dylib")
    } else {
        // See interpose.h.
        (
            &["-shared", "-fPIC", "-D_GNU_SOURCE", "-U_FORTIFY_SOURCE"],
            "so",
        )
    };
    let library = scratch_for_process(name).join(format!("{name}.{suffix}"));
    let status = std::process::Command::new(compiler)
        .args(kind)
        .args(["-O1", "-Wall", "-Werror"])
        .args(options)
        .arg("-o")
        .args([&library, &source])
        .status()
        .unwrap_or_else(|e| panic!("run {compiler}: {e}"));
    assert!(status.success(), "could not build {}", source.display());
    library
}

/// Have a program load an [`interposer`], besides those it already loads.
pub fn insert(command: &mut std::process::Command, library: &Path) {
    let before = command.get_envs().find(|(k, _)| *k == PRELOAD);
    let mut libraries = library.as_os_str().to_owned();
    if let Some((_, Some(others))) = before {
        libraries.push(":");
        libraries.push(others);
    }
    command.env(PRELOAD, libraries);
}
