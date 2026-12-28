//! The model of programs that run inside each other, spec/programs.spock, and both servers.

use conformance::compile::{Build, driver};
use conformance::spock::{Test, agrees, differs, refuses};

use crate::spock_test;

/// The spec, led by the driver of both servers.
fn programs() -> Test {
    spock_test("spec/programs_driven.slow")
        .driver("programs-driver", env!("CARGO_BIN_EXE_programs-driver"))
        .env("PROGRAMS", driver("programs", Build::Normal))
}

/// Spock starts programs and has people leave and die, and both servers show what comes of it. Two
/// have to be noticed: a server where whoever has left still counts as there, and Rust when others may
/// have somebody do things who is dying, as in the C++ server.
#[test]
fn both_do_what_the_spec_says() {
    let walks = programs()
        // Among all steps hardly anybody acts on what they saw, so the last two are about that.
        .gives(&[
            agrees("programs_rust").without(&["game::Game::act_on_it"]),
            differs(
                "programs_remember",
                "game::Game::leave",
                &["about", "owner"],
            ),
            refuses("programs_rust_unasked", "unasked::Game::start"),
            agrees("programs_cpp")
                .without(&["there::Game::act_on_it", "there::Game::act_on_nobody"]),
            // Nobody dies there.
            agrees("programs_rust_watching").without(&["game::Game::bury"]),
            agrees("programs_cpp_watching").without(&["there::Game::bury"]),
        ]);
    for server in ["--rust", "--cpp"] {
        walks.assert_often(server, 50, &["begin", "leave", "finish"]);
        walks.assert_often(server, 25, &["start", "say", "tell", "die", "bury"]);
        let watching = format!("{server} watching");
        walks.assert_often(&watching, 50, &["see", "act_on_it", "leave"]);
        walks.assert_often(&watching, 15, &["act_on_nobody"]);
    }

    // The real zone files supply both answers and all the changes to the visitor.
    let visits = spock_test("spec/zone_events.spock")
        .driver("programs-driver", env!("CARGO_BIN_EXE_programs-driver"))
        .env("PROGRAMS", driver("programs", Build::Normal))
        .gives(&[
            agrees("zone_returns_cpp"),
            agrees("zone_returns_rust"),
            differs("zone_returns_changed", "Visit::rises", &["room"]),
        ]);
    for server in ["--zones-cpp", "--zones-rust"] {
        visits.assert_often(server, 20, &["comes", "falls", "rises", "anew"]);
        visits.assert_often(server, 8, &["joins"]);
    }

    // Reuse the room fixture. The program and its room have different lifetimes.
    let bells = spock_test("spec/room_owners.spock")
        .driver("timers-driver", env!("CARGO_BIN_EXE_timers-driver"))
        .env("ROOM_TIMERS", driver("room_timers", Build::Normal))
        .gives(&[
            agrees("bell_cpp"),
            agrees("bell_rust"),
            differs("wrong_bell", "Bell::brass", &["note"]),
            differs("forgotten_bell", "Bell::reads_again", &["heard", "note"]),
        ]);
    for side in ["--rooms-bell-cpp", "--rooms-bell-rust"] {
        bells.assert_often(
            side,
            10,
            &[
                "brass",
                "silver",
                "missing",
                "knock",
                "reads_again",
                "rebuild",
            ],
        );
    }
}

/// A step that the driver refuses is a mistake that has to be noticed for what it is, as any other is
/// (trust.rs). No other spec expects one.
#[test]
fn a_refusal_counts_only_for_its_step() {
    const UNASKED: &str = "programs_rust_unasked";
    // As many walks as the spec has. Spock ends with the first that goes wrong, which is an early one.
    let unasked = programs().only(UNASKED, 40, 1);
    let there = refuses(UNASKED, "unasked::Game::start");
    unasked.run(&[there]).unwrap();
    for (expected, why) in [
        (
            refuses(UNASKED, "unasked::Game::die"),
            "it goes wrong elsewhere",
        ),
        (
            differs(UNASKED, "unasked::Game::start", &["here"]),
            "the spec expects refused_enabled, not diverges",
        ),
        (agrees(UNASKED), "the spec expects refused_enabled, not ok"),
    ] {
        let wrong = unasked.run(&[expected]).err();
        let wrong = wrong.unwrap_or_else(|| panic!("not refused: {why}"));
        assert!(wrong.contains(why), "{why}: {wrong}");
    }
}
