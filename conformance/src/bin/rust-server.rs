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
use server::host::{Host, Line, NameReply, Read};
use server::server::Server;

/// In the slow-client comparison only, make a chosen connection take a
/// prefix of a panel, then nothing for one write or for all that follow.
struct Tested {
    stream: TcpStream,
    blocked: Blocked,
}

enum Blocked {
    No,
    Once,
    Always,
}

impl Tested {
    fn slow(&self) -> Option<Blocked> {
        let file = std::env::var_os("SLOW_FILE")?;
        let instruction = std::fs::read_to_string(file).ok()?;
        let (port, mode) = instruction.trim().split_once(' ')?;
        if port.parse::<u16>().ok()? != self.stream.peer_addr().ok()?.port() {
            return None;
        }
        match mode {
            "some" => Some(Blocked::Once),
            "cut" => Some(Blocked::Always),
            _ => None,
        }
    }
}

impl Line for Tested {
    fn read(&mut self, most: usize) -> Read {
        self.stream.read(most)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self.blocked {
            Blocked::Always => return Ok(0),
            Blocked::Once => {
                self.blocked = Blocked::No;
                return Ok(0);
            }
            Blocked::No => {}
        }
        if bytes.starts_with(&[255, 250, 201])
            && let Some(how) = self.slow()
        {
            let taken = self.stream.write(&bytes[..bytes.len() / 2])?;
            if taken > 0 {
                self.blocked = how;
                eprintln!("Stopped in the middle of a GMCP message.");
            }
            return Ok(taken);
        }
        self.stream.write(bytes)
    }
}

struct Hangs(Port);

impl Host for Hangs {
    type Line = Tested;
    type Visitor = <Port as Host>::Visitor;

    fn alarm(&mut self) -> bool {
        self.0.alarm()
    }

    fn accept_who(
        &mut self,
        pass: server::host::who::Pass,
    ) -> io::Result<Option<(Self::Visitor, Vec<u8>)>> {
        self.0.accept_who(pass)
    }

    fn close_who(&mut self, pass: server::host::who::Pass) {
        self.0.close_who(pass);
    }

    fn accept(&mut self) -> io::Result<Option<(Tested, Vec<u8>)>> {
        let accepted = self.0.accept()?;
        if accepted.is_some() && env::var_os("HANGS").is_some() {
            eprintln!("It hangs.");
            loop {
                hint::spin_loop();
            }
        }
        Ok(accepted.map(|(stream, host)| {
            (
                Tested {
                    stream,
                    blocked: Blocked::No,
                },
                host,
            )
        }))
    }

    fn lookup(&mut self, _: &[u8]) -> Option<NameReply> {
        None
    }
}

fn main() -> Result<ExitCode, String> {
    let options = machine::options(env::args_os().skip(1))?;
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
    // The slow reader measures 120 whole waits. A login walk asks for
    // the same clock as its C++ peer, even after a delayed turn.
    let clock = if env::var_os("SLOW_FILE").is_some() || env::var_os("PACE_SPACED").is_some() {
        Clock::spaced(pulse)
    } else {
        Clock::start(pulse)
    };
    let now = clock.started();
    let server = Server::start(port, &options, now, Generators::at(now))?;
    machine::plays(server, clock, patience).map(machine::exit_code)
}
