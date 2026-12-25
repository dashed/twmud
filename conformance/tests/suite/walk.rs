//! The map and the walker of the browser page, `runner/web/map.js` and `walk.js`, do what
//! `spec/walk.spock` says. The driver, `runner/tests/walk-driver.mjs`, needs Node.

use crate::spock_test;
use conformance::repo;
use conformance::spock::{agrees, differs};

const DRIVER: &str = "runner/tests/walk-driver.mjs";

#[test]
fn the_page_walks_as_the_spec_says() {
    spock_test("spec/walk.spock")
        .driver(DRIVER, repo().join(DRIVER))
        .gives(&[
            agrees("page_walks"),
            differs("page_walks_into_danger", "Walks::marks", &["plan"]),
        ]);
}
