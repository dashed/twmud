//! Builds the C++ server in the two ways that most tests want it, before the first of them. Otherwise
//! whichever tests come first wait a minute for it, and look as slow as one that does too much: see
//! "How long a test may take" in README.md.

use conformance::compile::{Build, server};

fn main() {
    for build in [Build::Normal, Build::Sanitize] {
        eprintln!("{}", server(build).display());
    }
}
