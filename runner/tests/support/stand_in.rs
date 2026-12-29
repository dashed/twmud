//! Test servers that the launcher runs as programs.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// Another test can fork while this script is open for writing. Even with
/// close-on-exec, the other child can hold the writer long enough for Linux
/// to refuse to run the script. Only the writer process opens the file.
pub(super) fn write(path: &Path, script: &str) {
    let status = Command::new("/bin/sh")
        .args(["-c", r#"printf '%s' "$2" > "$1""#, "write-server"])
        .arg(path)
        .arg(script)
        .status()
        .unwrap();
    assert!(status.success(), "writing {}: {status}", path.display());
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
