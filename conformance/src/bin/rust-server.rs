//! The server in Rust, `server/`, as the tests run it. It is the same but for its clock: with PACE_US
//! its pulses take so many microseconds, as with `interpose/pace.c` those of the C++ server, and with
//! LOCKSTEP_SOCKET a harness lets it do one after the other.

use std::env;
use std::time::Duration;

use conformance::held;
use game::random::generators::Generators;
use server::host::machine::{self, Clock, Port};
use server::options::Options;
use server::server::Server;

fn main() -> Result<(), String> {
    let options = Options::read(env::args_os().skip(1))?;
    if let Some(socket) = env::var_os("LOCKSTEP_SOCKET") {
        return held::run(&options, &socket);
    }
    let pace = env::var("PACE_US").ok();
    let pace = pace.map(|pace| pace.parse().expect("PACE_US is a number"));
    machine::hears_signals()?;
    let port = Port::listen(&options)?;
    let mut clock = Clock::start(pace.map_or(machine::PULSE, Duration::from_micros));
    let now = clock.started();
    let mut server = Server::start(port, &options, now, Generators::at(now))?;
    while !machine::is_to_end() {
        server.pulse(clock.next_pulse());
    }
    server.ends();
    Ok(())
}
