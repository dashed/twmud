//! `spec/flags.spock` and `spec/effects.spock` against both servers.

use super::steps::program;
use crate::spock_test;

/// Spock has effects and items come and go in the C++ server and in Rust, and compares what is
/// there, the flag and what has counted with the model after each step.
#[test]
fn both_do_what_the_specs_say() {
    let driver = concat!("effects-driver=", env!("CARGO_BIN_EXE_effects-driver"));
    for (spec, name, mistakes) in [
        ("flags", "flags", ["takes_it_along", "brings_it_back"]),
        (
            "effects",
            "lives",
            ["counts_twice", "asks_whoever_is_there"],
        ),
    ] {
        let results = spock_test(&format!("spec/{spec}.spock"), |spock| {
            spock
                .args(["--entry-bin", driver])
                .env("EFFECTS", program());
        });
        let result = |test: &str, result: &str| (format!("{name}_{test}"), result.to_owned());
        let expected = [
            result("rust", "ok"),
            result("cpp", "ok"),
            result(mistakes[0], "diverges"),
            result(mistakes[1], "diverges"),
        ];
        assert_eq!(results, expected);
    }
}
