//! `tw serve` end to end, with a shell script standing in for the C++ server.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Behaves like src/thievesworld as far as `tw` can tell: logs "Entering game loop",
/// reboots (exit 52) on its first run, and on SIGTERM shuts down with exit 0.
const FAKE_SERVER: &str = r#"#!/bin/sh
state="$TW_FAKE_STATE"
runs=$(( $(cat "$state/runs" 2>/dev/null || echo 0) + 1 ))
echo $runs > "$state/runs"
echo "$*" >> "$state/args"
trap 'echo "LOG: Received SIGTERM. Shutting down"; echo $runs > "$state/terminated"; exit 0' TERM
echo "LOG: Entering game loop."
[ $runs = 1 ] && exit 52
while :; do sleep 0.05; done
"#;

fn wait_for(what: &str, timeout: Duration, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + timeout;
    while !done() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn restarts_after_reboot_and_ctrl_c_stops_cleanly() {
    let tmp = std::env::temp_dir().join(format!("tw-serve-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let (state, run) = (tmp.join("state"), tmp.join("run"));
    fs::create_dir_all(&state).unwrap();
    // An existing lib/ is used as is, so the repository's game data is not copied.
    fs::create_dir_all(run.join("lib/players.d")).unwrap();
    let fake = tmp.join("fake-server");
    fs::write(&fake, FAKE_SERVER).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    let stderr = fs::File::create(tmp.join("tw.stderr")).unwrap();

    let mut tw = Command::new(env!("CARGO_BIN_EXE_tw"))
        .args(["serve", "--port", "6391", "--dir"])
        .arg(&run)
        .env("TW_SERVER", &fake)
        .env("TW_FAKE_STATE", &state)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr)
        .spawn()
        .unwrap();

    let log = run.join("logs/server.log");
    wait_for(
        "the second run to be ready",
        Duration::from_secs(15),
        || read(&log).matches("Entering game loop").count() == 2,
    );

    // What Ctrl-C in the terminal does to tw (the server is in its own process group).
    let sent = Command::new("kill")
        .args(["-INT", &tw.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let mut status = None;
    wait_for("tw to exit", Duration::from_secs(10), || {
        status = tw.try_wait().unwrap();
        status.is_some()
    });

    let messages = read(&tmp.join("tw.stderr"));
    assert!(status.unwrap().success(), "tw failed:\n{messages}");
    assert_eq!(
        read(&state.join("terminated")).trim(),
        "2",
        "SIGTERM reached run 2"
    );
    let lib = fs::canonicalize(run.join("lib")).unwrap();
    let expected_args = format!("-a -b 127.0.0.1 -d {} 6391", lib.display());
    for (n, args) in read(&state.join("args")).lines().enumerate() {
        assert_eq!(args, expected_args, "arguments of run {}", n + 1);
    }
    assert!(read(&log).contains("Received SIGTERM"));
    assert!(messages.contains("rebooted"), "{messages}");
    assert!(messages.contains("characters are saved"), "{messages}");

    let _ = fs::remove_dir_all(&tmp);
}
