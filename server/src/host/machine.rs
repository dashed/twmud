//! The clock and the network of the machine: `game_loop` and `new_descriptor`.

use std::io::{self, ErrorKind, Write as _};
use std::net::{TcpListener, TcpStream};
use std::process::{self, ExitCode};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use game::calendar::UnixTime;
use game::gods::shutdown::End;
use game::who::startup::{self, CannotOpen};
use machine::{signals, worked};

use super::{Closing, Host, Line, NameReply, Read};
use crate::options::Options;
use crate::server::Server;

/// `OPT_USEC`
pub const PULSE: Duration = Duration::from_millis(250);

/// Where the clients of a server connect.
pub struct Port {
    listener: TcpListener,
    who: Option<TcpListener>,
    resolver: machine::Resolver,
}

fn announce(line: &str) {
    crate::files::log(seconds(since_1970()), line.as_bytes());
}

/// Read and announce the command line before the first listener opens.
pub fn options(words: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Options, String> {
    Options::read_with(words, announce)
}

impl Port {
    /// # Errors
    ///
    /// One of the two ports is unavailable.
    pub fn listen(options: &Options) -> Result<Port, String> {
        let listen = |number| {
            let at = (options.address, number);
            let failed = |why| format!("Cannot listen on {} port {}: {why}", at.0, at.1);
            let port = TcpListener::bind(at).map_err(failed)?;
            port.set_nonblocking(true).map_err(failed)?;
            Ok(port)
        };
        let ports = startup::open(options.port, announce, listen);
        let (listener, who) = match ports {
            Ok(ports) => ports,
            Err(CannotOpen::NoNextPort) => return Err("The next port must exist.".to_owned()),
            Err(CannotOpen::Host(why)) => return Err(why),
        };
        Ok(Port {
            listener,
            who: Some(who),
            resolver: machine::Resolver::default(),
        })
    }
}

const ENDS: [(i32, Closing); 4] = [
    (signals::SIGINT, Closing::Interrupted),
    (signals::SIGTERM, Closing::Interrupted),
    (signals::SIGHUP, Closing::Interrupted),
    (signals::SIGUSR2, Closing::Request),
];

/// From now on the machine can ask this program to end, by SIGTERM and the like, and by SIGABRT.
///
/// # Errors
///
/// It cannot hear of it.
pub fn hears_signals() -> Result<(), String> {
    let ends = ENDS.map(|(signal, _)| signal);
    let installed = signals::install(&ends)
        .and_then(|()| signals::hear_alarm())
        .and_then(|()| signals::hear_abort());
    installed.map_err(|why| format!("Cannot hear of signals: {why}"))
}

/// main.c reports the last request after the loop has ended.
pub fn closing() -> Closing {
    let last = signals::last();
    ENDS.into_iter()
        .find_map(|(signal, why)| (signal == last).then_some(why))
        .unwrap_or(Closing::Game)
}

/// `tw` starts the server again when it ends with this number: `run_the_game` in main.c.
pub fn exit_code(how: End) -> ExitCode {
    match how {
        End::Stops => ExitCode::SUCCESS,
        End::StartsAgain => ExitCode::from(52),
    }
}

/// Pulse after pulse, until the machine or somebody in the game asks for an end. If anything in the game
/// breaks, or somebody ends the program with SIGABRT, everybody is saved beside their last save, and it
/// aborts.
///
/// # Errors
///
/// Nothing can watch over it.
pub fn plays<H: Host>(server: Server<H>, clock: Clock, patience: Duration) -> Result<End, String> {
    drive(server, clock, patience)
}

/// Both forms of live play have one signal, watchdog and crash path.
/// A change of time can replace the server only between two whole pulses.
pub(crate) trait Running {
    fn live(&mut self) -> &mut Server<impl Host>;
    fn between(&mut self, _: &mut Clock) {}

    fn advance(&mut self, now: Duration) {
        self.live().pulse(seconds(now));
    }
}

impl<H: Host> Running for Server<H> {
    fn live(&mut self) -> &mut Server<impl Host> {
        self
    }
}

pub(crate) fn drive(
    mut game: impl Running,
    mut clock: Clock,
    patience: Duration,
) -> Result<End, String> {
    let pulses = Arc::default();
    watches(Arc::clone(&pulses), patience).map_err(|why| format!("Cannot watch: {why}"))?;
    let ended = crate::crash::alone(|| {
        while closing() == Closing::Game && !game.live().is_over() {
            game.between(&mut clock);
            game.live().before_wait(seconds(clock.at()));
            let now = clock.wait();
            if signals::aborted() {
                return None;
            }
            game.advance(now);
            pulses.fetch_add(1, Ordering::Relaxed);
        }
        Some(game.live().ends(closing()))
    });
    match ended.flatten() {
        Some(how) => Ok(how),
        None => game.live().crashes(),
    }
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
    started: UnixTime,
    /// When the last pulse was to begin. Pulses that are late follow each other without a pause.
    /// Without a deadline each turn waits for its entire interval.
    due: Option<Instant>,
    resumed: Option<(Instant, Duration)>,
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
            due: Some(now.checked_sub(late).unwrap_or(now)),
            resumed: None,
        }
    }

    /// As in the comparison clock in pace.c, allow the full interval
    /// on every pulse, regardless of earlier delays or time spent loading.
    pub fn spaced(pulse: Duration) -> Clock {
        Clock {
            pulse,
            started: seconds(since_1970()),
            due: None,
            resumed: None,
        }
    }

    /// The second in which the server started.
    pub fn started(&self) -> UnixTime {
        self.started
    }

    /// Waits until the next pulse begins, and says when that is.
    pub fn next_pulse(&mut self) -> UnixTime {
        seconds(self.wait())
    }

    /// The original clock continues from the frozen instant (come_back).
    /// Count no paused time as missed pulses. Keep the fraction of a
    /// second at that instant, so even the next boundary is unchanged.
    pub(crate) fn resumes(&mut self, at: Duration) {
        let now = Instant::now();
        if self.due.is_some() {
            self.due = Some(now);
        }
        self.resumed = Some((now, at));
    }

    fn at(&self) -> Duration {
        match self.resumed {
            None => since_1970(),
            Some((since, at)) => at.saturating_add(since.elapsed()),
        }
    }

    fn wait(&mut self) -> Duration {
        let pause = match &mut self.due {
            Some(due) => {
                *due += self.pulse;
                due.saturating_duration_since(Instant::now())
            }
            None => self.pulse,
        };
        thread::sleep(pause);
        self.at()
    }
}

/// What the clock of the machine shows.
fn since_1970() -> Duration {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.unwrap_or_default()
}

pub(crate) fn seconds(since: Duration) -> UnixTime {
    UnixTime(since.as_secs().cast_signed())
}

/// A visitor can receive only the one reply. The game never reads this stream.
pub struct Visitor(TcpStream);

impl super::who::Visitor for Visitor {
    fn send(&mut self, text: &[u8]) {
        // A short write or a failure did not make the old server try twice.
        let _ = io::Write::write(&mut self.0, text);
    }
}

fn arrival(
    listener: &TcpListener,
    absent: impl Fn(&io::Error) -> bool,
) -> io::Result<Option<(TcpStream, Vec<u8>)>> {
    let (line, from) = match listener.accept() {
        Err(why) if absent(&why) => return Ok(None),
        accepted => accepted?,
    };
    line.set_nonblocking(true)?;
    Ok(Some((line, from.ip().to_string().into_bytes())))
}

impl Host for Port {
    type Line = TcpStream;
    type Visitor = Visitor;

    fn alarm(&mut self) -> bool {
        signals::take_alarm()
    }

    fn accept_who(&mut self, _: super::who::Pass) -> io::Result<Option<(Visitor, Vec<u8>)>> {
        let Some(listener) = &self.who else {
            return Ok(None);
        };
        let accepted = arrival(listener, |why| why.kind() == ErrorKind::WouldBlock)?;
        Ok(accepted.map(|(line, from)| (Visitor(line), from)))
    }

    fn close_who(&mut self, _: super::who::Pass) {
        self.who = None;
    }

    fn accept(&mut self) -> io::Result<Option<(TcpStream, Vec<u8>)>> {
        // Whoever is gone again before they were let in was never here.
        arrival(&self.listener, |why| {
            waits(why) || why.kind() == ErrorKind::ConnectionAborted
        })
    }

    fn lookup(&mut self, address: &[u8]) -> Option<NameReply> {
        let address = std::str::from_utf8(address).ok()?.parse().ok()?;
        self.resolver.ask(address).map(NameReply::new)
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
