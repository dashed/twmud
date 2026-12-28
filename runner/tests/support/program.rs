//! The ordinary workspace binaries for the launcher and page comparisons.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

pub(crate) fn build(name: &str) -> PathBuf {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("a crate in the workspace");
    let output = Command::new(env!("CARGO"))
        .args([
            "build",
            "-q",
            "-p",
            name,
            "--bin",
            name,
            "--locked",
            "--message-format=json",
        ])
        .current_dir(repo)
        .output()
        .expect("run cargo");
    assert!(
        output.status.success(),
        "could not build {name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| {
            let artifact = serde_json::from_str::<Value>(line).unwrap();
            if artifact["target"]["name"] != name {
                return None;
            }
            artifact["executable"].as_str().map(PathBuf::from)
        })
        .next_back()
        .expect("cargo names the program")
}
