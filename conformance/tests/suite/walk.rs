//! The map and the walker of the browser page, `runner/web/map.js` and `walk.js`, do what
//! `spec/walk.spock` says. The driver, `runner/tests/walk-driver.mjs`, needs Node.

use crate::spock_test;

#[test]
fn the_page_walks_as_the_spec_says() {
    let results = spock_test("spec/walk.spock", |_| {});
    let expected = [("page_walks", "ok"), ("page_walks_into_danger", "diverges")];
    assert_eq!(
        results,
        expected.map(|(name, result)| (name.into(), result.into()))
    );
}
