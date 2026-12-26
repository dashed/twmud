//! What tests leave behind when they fail does not stay for ever, and what others use does not go. And whoever
//! looks at a test that failed finds why.

use std::fs;
use std::process::Command;
use std::time::Duration;

use conformance::drive::Program;
use conformance::{compile, delete_abandoned, scratch};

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

/// Two processes make the same server at once: whoever comes last uses that of the other one, whose
/// files stay the same for whoever has begun to use them.
#[test]
fn a_build_stays_when_another_process_has_made_it_too() {
    let dir = scratch("builds");
    let done = dir.join("done");
    let server = done.join("src/thievesworld");
    for who in ["first", "second"] {
        let staging = dir.join(who);
        fs::create_dir_all(staging.join("src")).unwrap();
        fs::write(staging.join("src/thievesworld"), who).unwrap();
        compile::keep(&staging, &done);
        assert!(!staging.exists());
        assert_eq!(fs::read_to_string(&server).unwrap(), "first");
    }

    // A folder without a server is no build, and makes room for one.
    fs::remove_file(&server).unwrap();
    let staging = dir.join("third");
    fs::create_dir_all(staging.join("src")).unwrap();
    fs::write(staging.join("src/thievesworld"), "third").unwrap();
    compile::keep(&staging, &done);
    assert_eq!(fs::read_to_string(&server).unwrap(), "third");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);

    // Whatever else is in the way is said.
    fs::remove_dir_all(&done).unwrap();
    let kept = std::panic::catch_unwind(|| compile::keep(&staging, &done));
    assert!(kept.is_err());
    fs::remove_dir_all(dir).unwrap();
}

/// Such as the report of a sanitizer, of which the end is not enough.
#[test]
fn a_program_that_dies_says_what_it_wrote() {
    let script =
        "read line; echo first >&2; seq 1000 >&2; echo done; read line; echo why >&2; exit 3";
    let mut program = Program::start(Command::new("sh").args(["-c", script]));
    program.tell("one");
    let asks = std::panic::AssertUnwindSafe(|| program.ask("another"));
    let why = std::panic::catch_unwind(asks).unwrap_err();
    let why = why.downcast_ref::<String>().unwrap();
    for part in [
        "another",
        "exit status: 3",
        "\"done\"",
        "first\n1\n2\n",
        "\nwhy\n",
    ] {
        assert!(why.contains(part), "{part:?} is not in {why}");
    }
}
