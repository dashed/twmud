//! `prepare SOURCE_LIB DIR serve|reset|sandbox`: one start of `tw`, up to where it would run the
//! server. A separate program, so that a test can kill it at any file operation.

use std::path::Path;
use std::process::ExitCode;

use tw::runtime::Use;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, dir, mode] = &args[..] else {
        eprintln!("usage: prepare SOURCE_LIB DIR serve|reset|sandbox");
        return ExitCode::from(2);
    };
    let purpose = match mode.as_str() {
        "serve" => Use::Serve,
        "reset" => Use::Sandbox { fresh: true },
        "sandbox" => Use::Sandbox { fresh: false },
        _ => panic!("no mode {mode}"),
    };
    let dir = Path::new(dir);
    let started = tw::runtime::DirLock::acquire(dir)
        .and_then(|_lock| tw::runtime::prepare(Path::new(source), dir, purpose));
    match started {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
