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

/// Where the clients of a server connect.
pub struct Port(TcpListener);

impl Port {
    /// # Errors
    ///
    /// Somebody else has the port.
    pub fn listen(options: &Options) -> Result<Port, String> {
        let at = (options.address, options.port);
        let failed = |why| format!("Cannot listen on {} port {}: {why}", at.0, at.1);
        let port = TcpListener::bind(at).map_err(failed)?;
        port.set_nonblocking(true).map_err(failed)?;
        Ok(Port(port))
    }
}

/// From now on the machine can ask this program to end, by SIGTERM and the like.
///
/// # Errors
///
/// It cannot hear of it.
pub fn hears_signals() -> Result<(), String> {
    let ends = [
        signals::SIGINT,
        signals::SIGTERM,
        signals::SIGHUP,
        signals::SIGUSR2,
    ];
    signals::install(&ends).map_err(|why| format!("Cannot hear of signals: {why}"))
}

pub fn is_to_end() -> bool {
    signals::received() > 0
}

pub struct Clock {
    pulse: Duration,
    started: UnixTime,
    /// When the last pulse was to begin. Pulses that are late follow each other without a pause.
    due: Instant,
}

impl Clock {
    /// The server starts, and its pulses are due from the beginning of this second on, also those that it
    /// needs to read the world. They are [`PULSE`] long for players. A test can have shorter ones.
    pub fn start(pulse: Duration) -> Clock {
        let since = since_1970();
        let late = pulse * since.subsec_millis() / PULSE.as_millis() as u32;
        let now = Instant::now();
        Clock {
            pulse,
            started: seconds(since),
            due: now.checked_sub(late).unwrap_or(now),
        }
    }

    /// The second in which the server started.
    pub fn started(&self) -> UnixTime {
        self.started
    }

    /// Waits until the next pulse begins, and says when that is.
    pub fn next_pulse(&mut self) -> UnixTime {
        self.due += self.pulse;
        thread::sleep(self.due.saturating_duration_since(Instant::now()));
        seconds(since_1970())
    }
}

/// What the clock of the machine shows.
fn since_1970() -> Duration {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.unwrap_or_default()
}

fn seconds(since: Duration) -> UnixTime {
    UnixTime(since.as_secs().cast_signed())
}

impl Host for Port {
    type Line = TcpStream;

    fn accept(&mut self) -> io::Result<Option<(TcpStream, Vec<u8>)>> {
        let (line, from) = match self.0.accept() {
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
