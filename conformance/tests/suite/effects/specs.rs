//! Character effects on both servers and the effects shown by the page.

use super::steps::program;
use crate::spock_test;
use conformance::spock::{agrees, differs};

/// Spock has effects and items come and go in the C++ server and in Rust, and compares what is
/// there, the flag and what has counted with the model after each step.
#[test]
fn both_do_what_the_specs_say() {
    let test = |spec| {
        spock_test(spec)
            .driver("effects-driver", env!("CARGO_BIN_EXE_effects-driver"))
            .env("EFFECTS", program())
    };
    test("spec/flags.spock").gives(&[
        agrees("flags_rust"),
        agrees("flags_cpp"),
        differs("flags_takes_it_along", "State::go", &["held", "seen"]),
        differs("flags_brings_it_back", "State::go", &["held", "seen"]),
    ]);
    test("spec/effects.spock").gives(&[
        agrees("lives_rust"),
        agrees("lives_cpp"),
        differs("lives_counts_twice", "State::login", &["twice"]),
        differs(
            "lives_asks_whoever_is_there",
            "State::late",
            &["effects", "ending", "added"],
        ),
    ]);
}

/// Spock sends reports through the browser's own reader, including overlapping
/// sources and lists cut short, and checks that neither flaw can go unnoticed.
#[test]
fn the_page_keeps_only_the_reported_effects() {
    const DRIVER: &str = "runner/tests/effects-driver.mjs";
    spock_test("spec/visible_effects.spock")
        .driver(DRIVER, conformance::repo().join(DRIVER))
        .gives(&[
            agrees("page_effects"),
            differs("page_drops_poison", "Effects::replace", &["layers"]),
            differs("page_claims_expiry", "Effects::replace", &["ended"]),
        ]);
}
