//! The server in Rust, one pulse at a time: what `interpose/lockstep.c` does with the C++ server,
//! whose words it uses with the harness ([`lockstep`](crate::lockstep)). A clock, connections and
//! random numbers are all that this server gets from outside, so nothing has to be put in between.

use std::cell::RefCell;
use std::env;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::{self, BufRead, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use game::calendar::UnixTime;
use game::gods::shutdown::End;
use game::random::generators::{Asked, Generators, Given, Library, MitchellMoore};
use server::host::machine;
use server::host::{Host, Line, NameReply, Read};
use server::options::Options;
use server::server::Server;

use crate::lockstep::PULSES_PER_SECOND;

const PATIENCE: Duration = Duration::from_secs(20);

/// One that the server has accepted, by what went over it.
struct Connection {
    stream: TcpStream,
    written: u64,
    read: u64,
    is_open: bool,
}

/// What the server and the harness have in common.
#[derive(Default)]
struct Shared {
    /// In the order in which the harness made them.
    connections: Vec<Connection>,
    /// The last one, which the server has not taken yet.
    arrives: Option<usize>,
    /// The harness wants to see what is left when something breaks.
    is_to_break: bool,
}

struct Held(Rc<RefCell<Shared>>);

struct Counted {
    shared: Rc<RefCell<Shared>>,
    number: usize,
}

impl Host for Held {
    type Line = Counted;
    type Visitor = std::convert::Infallible;

    fn alarm(&mut self) -> bool {
        ::machine::signals::take_alarm()
    }

    // The harness gives the original game an empty initial poll.
    fn accept_who(
        &mut self,
        _: server::host::who::Pass,
    ) -> io::Result<Option<(Self::Visitor, Vec<u8>)>> {
        Ok(None)
    }

    fn close_who(&mut self, _: server::host::who::Pass) {}

    fn accept(&mut self) -> io::Result<Option<(Counted, Vec<u8>)>> {
        let mut shared = self.0.borrow_mut();
        assert!(!shared.is_to_break, "the harness breaks it");
        let Some(number) = shared.arrives.take() else {
            return Ok(None);
        };
        let from = shared.connections[number].stream.peer_addr().unwrap().ip();
        let line = Counted {
            shared: Rc::clone(&self.0),
            number,
        };
        Ok(Some((line, from.to_string().into_bytes())))
    }

    fn lookup(&mut self, _: &[u8]) -> Option<NameReply> {
        // The same reply as in interpose/lockstep.c, already waiting.
        let (reply, result) = std::sync::mpsc::channel();
        reply
            .send(Some(
                b"caller.example.east.west.south.north.central.marketplace.sanctuary.example"
                    .to_vec(),
            ))
            .unwrap();
        Some(NameReply::new(result))
    }
}

impl Line for Counted {
    fn read(&mut self, most: usize) -> Read {
        let connection = &mut self.shared.borrow_mut().connections[self.number];
        let read = Line::read(&mut connection.stream, most);
        if let Read::Bytes(bytes) = &read {
            connection.read += bytes.len() as u64;
        }
        read
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let connection = &mut self.shared.borrow_mut().connections[self.number];
        let written = Line::write(&mut connection.stream, bytes)?;
        connection.written += written as u64;
        Ok(written)
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let connection = &mut self.shared.borrow_mut().connections[self.number];
        connection.is_open = false;
        let _ = connection.stream.shutdown(std::net::Shutdown::Both);
    }
}

/// The other end, and what it has been told.
struct Harness {
    channel: BufReader<UnixStream>,
    port: TcpListener,
    shared: Rc<RefCell<Shared>>,
    /// How many numbers had been asked for at the last stop.
    told: usize,
}

impl Harness {
    fn number(name: &str) -> i64 {
        let text = env::var(name).unwrap_or_else(|_| panic!("{name} is not there"));
        text.parse().unwrap()
    }

    /// What has happened since the last stop.
    fn report(&mut self, server: &Server<Held>, last: &str) {
        let random = server.random();
        let mut text = String::new();
        for Asked { between, given } in &random.asked()[self.told..] {
            writeln!(text, "between {} {}", between.0, between.1).unwrap();
            match given {
                Given::Bits(bits) => writeln!(text, "draw {bits:x}").unwrap(),
                Given::Number(number) => writeln!(text, "drew {number:x}").unwrap(),
            }
        }
        self.told = random.asked().len();
        for connection in &self.shared.borrow().connections {
            let (written, read) = (connection.written, connection.read);
            writeln!(
                text,
                "connection {written} {read} {}",
                i32::from(connection.is_open)
            )
            .unwrap();
        }
        writeln!(text, "second {:016x}", state(&random.second)).unwrap();
        writeln!(text, "{last}").unwrap();
        self.channel.get_mut().write_all(text.as_bytes()).unwrap();
    }

    /// What has been done in all this time, before the last report.
    fn tells_all(&mut self, server: &Server<Held>) {
        let mut text = String::new();
        let (called, missing) = server.seen();
        for what in called {
            writeln!(text, "called {what:?}").unwrap();
        }
        for (what, _) in missing.iter() {
            writeln!(text, "missing {what:?}").unwrap();
        }
        self.channel.get_mut().write_all(text.as_bytes()).unwrap();
    }

    /// The server is stopped until the harness lets it go, and all that the clients have sent by then
    /// is there. False when the harness is gone.
    fn waits(&mut self) -> bool {
        let mut line = String::new();
        if self.channel.read_line(&mut line).unwrap() == 0 {
            return false;
        }
        if line == "crash\n" {
            self.shared.borrow_mut().is_to_break = true;
            return true;
        }
        let mut words = line.split_whitespace();
        assert_eq!(words.next(), Some("go"), "{line:?}");
        for (number, client) in words.enumerate() {
            let (port, sent) = client.split_once(':').unwrap();
            let (sent, gone) = match sent.strip_suffix('!') {
                Some(sent) => (sent, true),
                None => (sent, false),
            };
            let (port, sent): (u16, u64) = (port.parse().unwrap(), sent.parse().unwrap());
            if number == self.shared.borrow().connections.len() {
                self.takes(port, number);
            }
            let shared = self.shared.borrow();
            let connection = &shared.connections[number];
            if connection.is_open {
                if gone && sent == connection.read {
                    wait_for_end(&connection.stream);
                } else {
                    has_come(&connection.stream, sent - connection.read);
                }
            }
        }
        true
    }

    /// Somebody else may connect as well, such as a test that looks for a free port. The server does
    /// not see them.
    fn takes(&mut self, port: u16, number: usize) {
        let stream = until("a client does not connect", || {
            let (stream, from) = self.port.accept().ok()?;
            (from.port() == port).then_some(stream)
        });
        stream.set_nonblocking(true).unwrap();
        stream.set_nodelay(true).unwrap();
        let mut shared = self.shared.borrow_mut();
        shared.arrives = Some(number);
        shared.connections.push(Connection {
            stream,
            written: 0,
            read: 0,
            is_open: true,
        });
    }
}

fn until<T>(why: &str, mut done: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(done) = done() {
            return done;
        }
        assert!(start.elapsed() < PATIENCE, "{why}");
        sleep(Duration::from_millis(1));
    }
}

/// The close travels separately from the harness's go. Leave EOF for the game to read.
fn wait_for_end(stream: &TcpStream) {
    use io::ErrorKind::{Interrupted, WouldBlock};
    until("a client did not hang up", || match stream.peek(&mut [0]) {
        Ok(0) => Some(()),
        Err(e) if matches!(e.kind(), WouldBlock | Interrupted) => None,
        other => panic!("expected the end of the client's input, got {other:?}"),
    });
}

/// Waits until so many bytes can be read there.
fn has_come(stream: &TcpStream, bytes: u64) {
    until("what a client sent did not come", || {
        let mut waits: libc::c_int = 0;
        // SAFETY: FIONREAD writes one int, on a socket that is open.
        let asked = unsafe { libc::ioctl(stream.as_raw_fd(), libc::FIONREAD, &raw mut waits) };
        assert_eq!(asked, 0, "{}", io::Error::last_os_error());
        (waits as u64 >= bytes).then_some(())
    });
}

/// The hash that `interpose/lockstep.c` makes of `rgiState`.
fn state(random: &MitchellMoore) -> u64 {
    random
        .state()
        .fold(14_695_981_039_346_656_037, |hash, number| {
            (hash ^ u64::from(number)).wrapping_mul(1_099_511_628_211)
        })
}

/// Runs the server for the harness that listens at this socket.
pub fn run(options: &Options, socket: &OsStr) -> Result<End, String> {
    machine::hears_signals()?;
    let start = Harness::number("LOCKSTEP_TIME");
    let library = Library::seeded(Harness::number("LOCKSTEP_SEED") as u32);
    let random = Generators::new(library, MitchellMoore::at(UnixTime(start))).keeping_all();
    let port = TcpListener::bind((options.address, options.port)).unwrap();
    port.set_nonblocking(true).unwrap();
    let shared = Rc::default();
    let mut harness = Harness {
        channel: BufReader::new(UnixStream::connect(socket).unwrap()),
        port,
        shared: Rc::clone(&shared),
        told: 0,
    };
    let mut server = Server::start(Held(shared), options, UnixTime(start), random)?;
    let mut pulse = 0;
    while machine::closing() == server::host::Closing::Game && !server.is_over() {
        server.before_wait(UnixTime(start + pulse / PULSES_PER_SECOND as i64));
        harness.report(&server, "stop");
        if !harness.waits() {
            return Err("the harness is gone".to_owned());
        }
        if harness.shared.borrow().is_to_break {
            // There is no report after this pulse.
            harness.tells_all(&server);
        }
        pulse += 1;
        let now = UnixTime(start + pulse / PULSES_PER_SECOND as i64);
        (server, ()) = server.or_crashes(|server| server.pulse(now));
    }
    let how = server.ends(machine::closing());
    harness.tells_all(&server);
    harness.report(&server, "end");
    Ok(how)
}
