//! The clock and the network of the machine: `game_loop` and `new_descriptor`.

use std::io::{self, ErrorKind, Write as _};
use std::net::{TcpListener, TcpStream};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use game::calendar::UnixTime;
use machine::{signals, worked};

use super::{Host, Line, Read};
use crate::crash::Crashed;
use crate::options::Options;
use crate::server::Server;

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

/// From now on the machine can ask this program to end, by SIGTERM and the like, and by SIGABRT.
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
    let installed = signals::install(&ends).and_then(|()| signals::hear_abort());
    installed.map_err(|why| format!("Cannot hear of signals: {why}"))
}

pub fn is_to_end() -> bool {
    signals::received() > 0
}

/// Pulse after pulse, until the machine asks for an end. If anything in the game breaks, or somebody
/// ends the program with SIGABRT, everybody is saved beside their last save, and it aborts.
///
/// # Errors
///
/// Nothing can watch over it.
pub fn plays<H: Host>(
    mut server: Server<H>,
    pulse: Duration,
    patience: Duration,
) -> Result<(), String> {
    let pulses = Arc::default();
    watches(Arc::clone(&pulses), patience).map_err(|why| format!("Cannot watch: {why}"))?;
    let mut clock = Clock::new(pulse);
    let has_ended = server.or_crashes(|server| {
        while !is_to_end() {
            let now = clock.next_pulse();
            if signals::aborted() {
                return false;
            }
            server.pulse(now);
            pulses.fetch_add(1, Ordering::Relaxed);
        }
        server.ends();
        true
    });
    let Crashed = match has_ended {
        Ok(true) => return Ok(()),
        Ok(false) => server.crashes(),
        Err(crashed) => crashed,
    };
    process::abort()
}

/// `checkpointing` in signals.c: 15 minutes.
pub const PATIENCE: Duration = Duration::from_secs(15 * 60);

/// Whoever does no pulse while the processor works for so long hangs, and is ended. Nobody can be saved
/// then, as nobody knows what the game is in the middle of. The time of the processor counts, and not
/// that of the clock: a machine that sleeps, or has much else to do, ends nothing.
fn watches(pulses: Arc<AtomicU64>, patience: Duration) -> io::Result<()> {
    let watches = move || {
        let (mut since, mut before) = (worked(), 0);
        loop {
            thread::sleep(patience / 100);
            let now = worked();
            if now.saturating_sub(since) < patience {
                continue;
            }
            let done = pulses.load(Ordering::Relaxed);
            if done == before {
                let _ = io::stderr().write_all(b"CHECKPOINT shutdown: no pulse is done any more\n");
                process::abort();
            }
            (since, before) = (now, done);
        }
    };
    thread::Builder::new()
        .name("watch".to_owned())
        .spawn(watches)
        .map(drop)
}

pub struct Clock {
    pulse: Duration,
    /// When the next pulse is to begin. Pulses that are late follow each other without a pause.
    next: Instant,
}

impl Clock {
    /// [`PULSE`] for players. A test can have shorter ones.
    pub fn new(pulse: Duration) -> Clock {
        Clock {
            pulse,
            next: Instant::now(),
        }
    }

    /// Waits until the next pulse begins, and says when that is.
    pub fn next_pulse(&mut self) -> UnixTime {
        self.next += self.pulse;
        thread::sleep(self.next.saturating_duration_since(Instant::now()));
        now()
    }
}

/// What the clock of the machine shows.
pub fn now() -> UnixTime {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    UnixTime(since.map_or(0, |since| since.as_secs().cast_signed()))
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

    fn crashes(&mut self) {
        let ends = || {
            thread::sleep(Duration::from_secs(60));
            process::abort()
        };
        // Without it the saves have as long as they need.
        let _ = thread::Builder::new().spawn(ends);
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
