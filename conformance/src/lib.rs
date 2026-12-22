//! Shared parts of the conformance tests. See README.md for what each test shows.

pub mod compile;
pub mod fileops;
pub mod playable;
pub mod save;
pub mod server;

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

/// Build `interpose/NAME.c`, a library that DYLD_INSERT_LIBRARIES loads into a server.
pub fn interposer(name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("interpose/{name}.c"));
    let library = scratch_for_process(name).join(format!("{name}.dylib"));
    let status = std::process::Command::new("cc")
        .args(["-dynamiclib", "-O1", "-Wall", "-Werror", "-o"])
        .args([&library, &source])
        .status()
        .expect("run cc");
    assert!(status.success(), "could not build {}", source.display());
    library
}

/// Have a program load an [`interposer`], besides those it already loads.
pub fn insert(command: &mut std::process::Command, library: &Path) {
    let key = "DYLD_INSERT_LIBRARIES";
    let before = command.get_envs().find(|(k, _)| *k == key);
    let mut libraries = library.as_os_str().to_owned();
    if let Some((_, Some(others))) = before {
        libraries.push(":");
        libraries.push(others);
    }
    command.env(key, libraries);
}
