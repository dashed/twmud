//! The server in Rust, `server/`, as the tests run it. It is the same but for its clock: with PACE_US
//! its pulses take so many microseconds, as with `interpose/pace.c` those of the C++ server.

use std::time::Duration;

use server::host::machine::{self, Machine};
use server::options::Options;
use server::server::Server;

fn main() -> Result<(), String> {
    let options = Options::read(std::env::args_os().skip(1))?;
    let pace = std::env::var("PACE_US").ok();
    let pace = pace.map(|pace| pace.parse().expect("PACE_US is a number"));
    let pulse = pace.map_or(machine::PULSE, Duration::from_micros);
    let host = Machine::new(&options, pulse)?;
    Server::start(host, &options, machine::now())?.run();
    Ok(())
}
