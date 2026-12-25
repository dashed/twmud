//! `server [options] PORT`: starts the game in a folder with a world, as the C++ server does.

use std::process::ExitCode;

use server::host::machine::{self, Machine};
use server::missing;
use server::options::{Options, USAGE};
use server::server::Server;

fn main() -> ExitCode {
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    if words == ["--missing"] {
        for what in missing::all() {
            println!("{what}");
        }
        return ExitCode::SUCCESS;
    }
    let options = match Options::read(words) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: &Options) -> Result<(), String> {
    let host = Machine::new(options, machine::PULSE)?;
    Server::start(host, options, machine::now())?.run();
    Ok(())
}
