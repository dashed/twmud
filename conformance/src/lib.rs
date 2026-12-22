//! Shared parts of the conformance tests. See README.md for what each test shows.

pub mod compile;
pub mod fileops;
pub mod playable;
pub mod save;
pub mod server;

// `runner/` has no library target yet, so its modules are included as source files.
#[path = "../../runner/src/error.rs"]
pub mod error;
#[path = "../../runner/src/repo.rs"]
pub mod repo;
#[path = "../../runner/src/saves.rs"]
pub mod saves;
#[path = "../../runner/src/telnet.rs"]
#[allow(clippy::new_without_default)]
pub mod telnet;

/// The parts of the `tw` tool under test.
pub mod tw {
    pub use crate::{saves, telnet};
}

use std::path::{Path, PathBuf};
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

/// Build `interpose/NAME.c`, a library that DYLD_INSERT_LIBRARIES loads into a server.
pub fn interposer(name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("interpose/{name}.c"));
    let library = scratch(name).join(format!("{name}.dylib"));
    let status = std::process::Command::new("cc")
        .args(["-dynamiclib", "-O1", "-Wall", "-Werror", "-o"])
        .args([&library, &source])
        .status()
        .expect("run cc");
    assert!(status.success(), "could not build {}", source.display());
    library
}
