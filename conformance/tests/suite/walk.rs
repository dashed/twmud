//! Drive the browser's real map gestures and walks with Spock and Node.

use crate::spock_test;
use conformance::repo;
use conformance::spock::{agrees, differs};

#[test]
fn only_a_press_activates_a_room() {
    const DRIVER: &str = "runner/tests/gestures-driver.mjs";
    spock_test("spec/gestures.spock")
        .driver(DRIVER, repo().join(DRIVER))
        .gives(&[
            agrees("page_gestures"),
            differs("page_ignores_release_motion", "Gesture::release", &["sent"]),
            differs("page_leaks_inspection", "Gesture::clear", &["waiting"]),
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
