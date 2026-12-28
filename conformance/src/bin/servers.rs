//! Builds the C++ servers for a full suite before its first test. Otherwise
//! whichever tests come first wait a minute for it, and look as slow as one that does too much: see
//! "How long a test may take" in README.md.

use conformance::compile::{Build, server};

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args_os().skip(1);
    let builds: &[Build] = match (args.next(), args.next()) {
        (None, None) => &[Build::Normal, Build::Sanitize, Build::Observed],
        (Some(arg), None) if arg == "--normal" => &[Build::Normal],
        _ => return Err("usage: servers [--normal]"),
    };
    for &build in builds {
        eprintln!("{}", server(build).display());
    }
    Ok(())
}
