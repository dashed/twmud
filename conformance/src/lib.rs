//! Shared parts of the conformance tests. See README.md for what each test shows.

pub mod calendar;
pub mod combat;
pub mod commands;
pub mod compare;
pub mod compile;
pub mod drive;
pub mod effects;
pub mod evidence;
pub mod fileops;
pub mod inventory;
pub mod lockstep;
pub mod movement;
pub mod places;
pub mod playable;
pub mod position;
pub mod program_list;
pub mod programs;
pub mod pulse;
pub mod random;
pub mod save;
pub mod saved;
pub mod server;
pub mod session;
pub mod world;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The top of the checkout.
pub fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("conformance/ is in the repository")
}

/// A new empty directory under the system's temporary directory. Tests delete theirs when
/// they pass; one that fails leaves its directory behind to look at.
pub fn scratch(label: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tw-conf-{}-{n}-{label}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create a scratch directory");
    dir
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
