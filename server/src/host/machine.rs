//! The clock and the network of the machine: `game_loop` and `new_descriptor`.

use std::io::{self, ErrorKind};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use game::calendar::UnixTime;
use machine::signals;

use super::{Host, Line, Read};
use crate::options::Options;

/// `OPT_USEC`
pub const PULSE: Duration = Duration::from_millis(250);

pub struct Machine {
    port: TcpListener,
    pulse: Duration,
    /// When the next pulse is to begin. Pulses that are late follow each other without a pause.
    next: Instant,
}

impl Machine {
    /// Listens, and ends when the machine asks it to. A test can have shorter pulses.
    ///
    /// # Errors
    ///
    /// Somebody else has the port.
    pub fn new(options: &Options, pulse: Duration) -> Result<Machine, String> {
        let at = (options.address, options.port);
        let failed = |why| format!("Cannot listen on {} port {}: {why}", at.0, at.1);
        let port = TcpListener::bind(at).map_err(failed)?;
        port.set_nonblocking(true).map_err(failed)?;
        let ends = [
            signals::SIGINT,
            signals::SIGTERM,
            signals::SIGHUP,
            signals::SIGUSR2,
        ];
        signals::install(&ends).map_err(failed)?;
        Ok(Machine {
            port,
            pulse,
            next: Instant::now(),
        })
    }
}

/// What the clock of the machine shows.
pub fn now() -> UnixTime {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    UnixTime(since.map_or(0, |since| since.as_secs().cast_signed()))
}

impl Host for Machine {
    type Line = TcpStream;

    fn pulse(&mut self) -> Option<UnixTime> {
        self.next += self.pulse;
        thread::sleep(self.next.saturating_duration_since(Instant::now()));
        (signals::received() == 0).then(now)
    }

    fn accept(&mut self) -> io::Result<Option<(TcpStream, Vec<u8>)>> {
        let (line, from) = match self.port.accept() {
            // Whoever is gone again before they were let in was never here.
            Err(e) if waits(&e) || e.kind() == ErrorKind::ConnectionAborted => return Ok(None),
            accepted => accepted?,
        };
        line.set_nonblocking(true)?;
        Ok(Some((line, from.ip().to_string().into_bytes())))
    }
}

impl Line for TcpStream {
    fn read(&mut self, most: usize) -> Read {
        let mut bytes = vec![0; most];
        match io::Read::read(self, &mut bytes) {
            Ok(0) => Read::Gone,
            Ok(count) => {
                bytes.truncate(count);
                Read::Bytes(bytes)
            }
            Err(e) if waits(&e) => Read::Nothing,
            Err(_) => Read::Gone,
        }
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match io::Write::write(self, bytes) {
            Err(e) if waits(&e) => Ok(0),
            done => done,
        }
    }
}

fn waits(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted)
}
