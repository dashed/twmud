//! `server [options] PORT`: starts the game in a folder with a world, as the C++ server does.

use std::process::ExitCode;

use game::gods::shutdown::End;
use game::random::generators::Generators;
use server::host::machine::{self, Clock, Port};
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
    let options = match machine::options(words) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&options) {
        Ok(how) => machine::exit_code(how),
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: &Options) -> Result<End, String> {
    machine::hears_signals()?;
    let port = Port::listen(options)?;
    let clock = Clock::start(machine::PULSE);
    let now = clock.started();
    let server = Server::start(port, options, now, Generators::at(now))?;
    machine::plays(server, clock, machine::PATIENCE)
}
