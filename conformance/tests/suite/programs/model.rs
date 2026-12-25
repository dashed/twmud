//! The model of programs that run inside each other, spec/programs.spock, and both servers.

use std::path::Path;

use crate::spock_walks;

/// Spock starts programs and has people leave and die, and both servers show what comes of it. Two
/// have to be noticed: a server where whoever has left still counts as there, and Rust when others may
/// have somebody do things who is dying, as in the C++ server.
#[test]
fn both_do_what_the_spec_says() {
    let program = Path::new(env!("CARGO_BIN_EXE_programs-driver"));
    // Built once, before spock starts the driver.
    conformance::compile::driver("programs", conformance::compile::Build::Normal);
    let (results, walks) = spock_walks("spec/programs_driven.slow", |spock| {
        let driver = format!("programs-driver={}", program.display());
        spock.args(["--entry-bin", &driver]);
    });
    let expected = [
        ("programs_rust", "ok"),
        ("programs_remember", "diverges"),
        ("programs_rust_unasked", "refused_enabled"),
        ("programs_cpp", "ok"),
    ];
    let expected = expected.map(|(name, result)| (name.to_owned(), result.to_owned()));
    assert_eq!(results, expected);
    println!("{walks}");
    for server in ["--rust", "--cpp"] {
        walks.assert_often(server, 50, &["begin", "leave", "finish"]);
        walks.assert_often(server, 25, &["start", "say", "tell", "die", "bury"]);
    }
}
