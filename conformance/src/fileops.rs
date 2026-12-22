//! Runs a program with interpose/fileops.c loaded, which records its file operations and
//! can kill it before a chosen one.
//!
//! The recorder is a separate library, so the program under test is the one players run.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::Value;

/// Build the recorder once per test process.
fn library() -> &'static Path {
    static LIBRARY: OnceLock<PathBuf> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("interpose/fileops.c");
        let library = crate::scratch("fileops").join("fileops.dylib");
        let status = Command::new("cc")
            .args(["-dynamiclib", "-O1", "-Wall", "-Werror", "-o"])
            .args([&library, &source])
            .status()
            .expect("run cc");
        assert!(status.success(), "could not build {}", source.display());
        library
    })
}

/// Load the recorder into `command`, which must not be a program macOS protects, such as
/// sandbox-exec: those ignore DYLD_ variables.
pub fn record(command: &mut Command, log: &Path) {
    command
        .env("DYLD_INSERT_LIBRARIES", library())
        .env("FILEOPS_LOG", log);
}

/// What `record` wrote, one value per operation.
pub fn read(log: &Path) -> Vec<Value> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}")))
        .collect()
}

/// The size and hash the recorder gives for a file, or null.
pub fn describe(path: &Path) -> Value {
    match fs::read(path) {
        Ok(bytes) => {
            let hash = bytes.iter().fold(2_166_136_261u32, |h, &b| {
                (h ^ u32::from(b)).wrapping_mul(16_777_619)
            });
            serde_json::json!([bytes.len(), hash])
        }
        Err(_) => Value::Null,
    }
}
