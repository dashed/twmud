//! What tests leave behind when they fail does not stay for ever.

use std::fs;
use std::process::Command;
use std::time::Duration;

use conformance::{delete_abandoned, scratch};

#[test]
fn only_what_ended_runs_left_is_deleted() {
    let dir = scratch("abandoned");
    let mut child = Command::new("true").spawn().unwrap();
    let ended = child.id();
    child.wait().unwrap();
    let left = format!("tw-conf-{ended}-0-world");
    let others = [
        format!("tw-conf-{}-0-world", std::process::id()),
        "tw-conf-ports".to_owned(),
        format!("world-{ended}-0"),
    ];
    for name in others.iter().chain([&left]) {
        fs::create_dir_all(dir.join(name).join("lib")).unwrap();
    }

    delete_abandoned(&dir, Duration::from_secs(60));
    assert!(dir.join(&left).exists(), "somebody may still look at it");
    delete_abandoned(&dir, Duration::ZERO);
    assert!(!dir.join(&left).exists());
    for name in &others {
        assert!(dir.join(name).exists(), "{name}");
    }
    fs::remove_dir_all(dir).unwrap();
}
