//! Drive gestures, motion, walks, visits and recovery in the real browser modules with Node.

use std::process::Command;

use crate::{not_in_the_model, spock_test};
use conformance::repo;
use conformance::spock::{agrees, differs};
use serde_json::{Value, json};

#[test]
fn the_page_recovers_without_repeating_input() {
    const DRIVER: &str = "runner/tests/browser-recovery-driver.mjs";
    spock_test("spec/browser_recovery.spock")
        .driver(DRIVER, repo().join(DRIVER))
        .gives(&[
            agrees("page_recovers"),
            differs(
                "page_repeats_a_command",
                "Recovery::reconnect",
                &["pending", "posts"],
            ),
            differs("page_replays_a_report", "Recovery::reconnect", &["reports"]),
            differs(
                "page_replaces_another_claim",
                "Recovery::restore",
                &["claim", "phase", "reports", "retried"],
            ),
            differs(
                "page_confuses_the_two_replies",
                "Recovery::late_conflict",
                &["claim", "pending", "phase"],
            ),
        ]);
}

#[test]
fn only_a_press_activates_a_room() {
    const DRIVER: &str = "runner/tests/gestures-driver.mjs";
    spock_test("spec/gestures.spock")
        .driver(DRIVER, repo().join(DRIVER))
        .gives(&[
            agrees("page_gestures"),
            differs("page_ignores_release_motion", "Gesture::release", &["sent"]),
            differs("page_leaks_inspection", "Gesture::clear", &["waiting"]),
            differs("page_ignores_focus", "Gesture::focus", &["held"]),
        ]);
}

#[test]
fn only_live_scenes_animate() {
    const DRIVER: &str = "runner/tests/motion-driver.mjs";
    spock_test("spec/motion.spock")
        .driver(DRIVER, repo().join(DRIVER))
        .gives(&[
            agrees("page_motion"),
            differs("page_keeps_job_after_clear", "Motion::clear", &["pending"]),
            differs("page_keeps_polling", "Motion::paint", &["pending"]),
        ]);
}

#[test]
fn the_page_walks_as_the_spec_says() {
    const DRIVER: &str = "runner/tests/walk-driver.mjs";
    spock_test("spec/walk.spock")
        .driver(DRIVER, repo().join(DRIVER))
        .gives(&[
            agrees("page_walks"),
            differs("page_walks_into_danger", "Walks::marks", &["plan"]),
        ]);
}

#[test]
fn the_visit_matches_the_chart() {
    let output = Command::new("node")
        .arg(repo().join("runner/tests/visit-driver.mjs"))
        .output()
        .expect("record the browser visit with Node");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let trace: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(not_in_the_model("visit/Visit", &[], &trace), None);

    // Keep an old observation across the first event that should clear it.
    // Even a new visit under the same name must get a fresh outfit.
    for (action, argument, field) in [
        ("Reset", json!("death"), "here"),
        ("Reset", json!("refresh"), "outfit"),
        ("Look", json!(0), "sky"),
        ("Look", json!(0), "walking"),
        ("Look", json!(0), "frame"),
    ] {
        let at = trace
            .windows(2)
            .position(|pair| {
                pair[1]["action"] == action
                    && pair[1]["params"][0] == argument
                    && pair[1]["state"][field] != pair[0]["state"][field]
            })
            .unwrap()
            + 1;
        let mut wrong = trace[..=at].to_vec();
        wrong[at]["state"][field] = trace[at - 1]["state"][field].clone();
        assert_eq!(
            not_in_the_model("visit/Visit", &[], &wrong),
            Some(at + 1),
            "stale {field}"
        );
    }
}
