//! The server in Rust, `server/`, as the tests run it. It is the same but for its clock: with PACE_US
//! its pulses take so many microseconds, as with `interpose/pace.c` those of the C++ server, and with
//! LOCKSTEP_SOCKET a harness lets it do one after the other. With PATIENCE_MS it is taken for hung after
//! so much time of the processor, and with HANGS it hangs as soon as somebody connects.

use std::env;
use std::io;
use std::net::TcpStream;
use std::time::Duration;

use conformance::held;
use game::random::generators::Generators;
use server::host::Host;
use server::host::machine::{self, Port};
use server::options::Options;
use server::server::Server;

struct Hangs(Port);

impl Host for Hangs {
    type Line = TcpStream;

    fn accept(&mut self) -> io::Result<Option<(TcpStream, Vec<u8>)>> {
        let accepted = self.0.accept()?;
        while accepted.is_some() && env::var_os("HANGS").is_some() {}
        Ok(accepted)
    }
}

fn main() -> Result<(), String> {
    let options = Options::read(env::args_os().skip(1))?;
    if let Some(socket) = env::var_os("LOCKSTEP_SOCKET") {
        return held::run(&options, &socket);
    }
    let number = |name| {
        let number = env::var(name).ok()?;
        Some(
            number
                .parse()
                .unwrap_or_else(|_| panic!("{name} is a number")),
        )
    };
    let pulse = number("PACE_US").map_or(machine::PULSE, Duration::from_micros);
    let patience = number("PATIENCE_MS").map_or(machine::PATIENCE, Duration::from_millis);
    machine::hears_signals()?;
    let (port, now) = (Port::listen(&options)?, machine::now());
    let server = Server::start(Hangs(port), &options, now, Generators::at(now))?;
    machine::plays(server, pulse, patience)
}
