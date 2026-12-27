//! The server in Rust, `server/`, as the tests run it. It is the same but for its clock: with PACE_US
//! its pulses take so many microseconds, as with `interpose/pace.c` those of the C++ server, and with
//! LOCKSTEP_SOCKET a harness lets it do one after the other. With PATIENCE_MS it is taken for hung after
//! so much time of the processor, and with HANGS it hangs as soon as somebody connects.

use std::env;
use std::hint;
use std::io;
use std::net::TcpStream;
use std::process::ExitCode;
use std::time::Duration;

use conformance::held;
use game::random::generators::Generators;
use server::host::machine::{self, Clock, Port};
use server::host::{Host, NameReply};
use server::options::Options;
use server::server::Server;

struct Hangs(Port);

impl Host for Hangs {
    type Line = TcpStream;

    fn accept(&mut self) -> io::Result<Option<(TcpStream, Vec<u8>)>> {
        let accepted = self.0.accept()?;
        if accepted.is_some() && env::var_os("HANGS").is_some() {
            eprintln!("It hangs.");
            loop {
                hint::spin_loop();
            }
        }
        Ok(accepted)
    }

    fn lookup(&mut self, _: &[u8]) -> Option<NameReply> {
        None
    }
}

fn main() -> Result<ExitCode, String> {
    let options = Options::read(env::args_os().skip(1))?;
    if let Some(socket) = env::var_os("LOCKSTEP_SOCKET") {
        return held::run(&options, &socket).map(machine::exit_code);
    }
    let number = |name| {
        let number = env::var(name).ok()?;
        let number = number.parse();
        Some(number.unwrap_or_else(|_| panic!("{name} is a number")))
    };
    let pulse = number("PACE_US").map_or(machine::PULSE, Duration::from_micros);
    let patience = number("PATIENCE_MS").map_or(machine::PATIENCE, Duration::from_millis);
    machine::hears_signals()?;
    let port = Hangs(Port::listen(&options)?);
    let clock = Clock::start(pulse);
    let now = clock.started();
    let server = Server::start(port, &options, now, Generators::at(now))?;
    machine::plays(server, clock, patience).map(machine::exit_code)
}
