//! Builds the C++ server in the two ways that most tests want it, before the first of them. Otherwise
//! whichever tests come first wait a minute for it, and look as slow as one that does too much: see
//! "How long a test may take" in README.md.

use conformance::compile::{Build, server};

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args_os().skip(1);
    let builds: &[Build] = match (args.next(), args.next()) {
        (None, None) => &[Build::Normal, Build::Sanitize],
        (Some(arg), None) if arg == "--normal" => &[Build::Normal],
        _ => return Err("usage: servers [--normal]"),
    };
    for &build in builds {
        eprintln!("{}", server(build).display());
    }
    Ok(())
}
