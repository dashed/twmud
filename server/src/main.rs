//! `server [options] PORT`: starts the game in a folder with a world, as the C++ server does.

use std::process::ExitCode;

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
    machine::hears_signals()?;
    let port = Port::listen(options)?;
    let mut clock = Clock::start(machine::PULSE);
    let now = clock.started();
    let mut server = Server::start(port, options, now, Generators::at(now))?;
    while !machine::is_to_end() {
        server.pulse(clock.next_pulse());
    }
    server.ends();
    Ok(())
}
