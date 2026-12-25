//! The model of programs that run inside each other, spec/programs.spock, and both servers.

use conformance::compile::{Build, driver};
use conformance::spock::{agrees, differs, refuses};

use crate::spock_test;

/// Spock starts programs and has people leave and die, and both servers show what comes of it. Two
/// have to be noticed: a server where whoever has left still counts as there, and Rust when others may
/// have somebody do things who is dying, as in the C++ server.
#[test]
fn both_do_what_the_spec_says() {
    // Built once, before spock starts the driver.
    driver("programs", Build::Normal);
    let walks = spock_test("spec/programs_driven.slow")
        .driver("programs-driver", env!("CARGO_BIN_EXE_programs-driver"))
        // Nobody acts on what they saw while whoever did it is still there: `see` is rare, too.
        .gives(&[
            agrees("programs_rust").without(&["game::Game::act_on_it"]),
            differs(
                "programs_remember",
                "game::Game::leave",
                &["about", "owner"],
            ),
            refuses("programs_rust_unasked", "unasked::Game::start"),
            agrees("programs_cpp").without(&["there::Game::act_on_it"]),
        ]);
    for server in ["--rust", "--cpp"] {
        walks.assert_often(server, 50, &["begin", "leave", "finish"]);
        walks.assert_often(server, 25, &["start", "say", "tell", "die", "bury"]);
    }
}
