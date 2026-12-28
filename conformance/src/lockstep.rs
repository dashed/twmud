//! A server that does one pulse at a time, with a clock and random numbers of our own, so that
//! two runs with the same input are the same: the other end of `interpose/lockstep.c`, which
//! says what goes over the channel between them, and of [`held`](crate::held), which is in the server
//! in Rust.
//!
//! The order is always this. The server is stopped, just before it looks at its connections.
//! Clients connect and type. [`Held::pulse`] tells the server how much each has sent, and lets
//! it go. It does one pulse, stops again and says how much it has written to each. The clients
//! read until they have all of that. So what a client sends belongs to one pulse, and what it
//! reads comes from one pulse, however slow the machine is.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use game::random::generators::{Given, Library};
use rules_bridge::KEPT;

use crate::compile::{self, Build};
use crate::server::{Client, Server, World, tail};

/// `PULSE_PER_REAL_SEC` in src/structs.h.
pub const PULSES_PER_SECOND: u64 = 4;
/// Longer than the server waits for what a client has sent, so that it says what is wrong.
const PATIENCE: Duration = Duration::from_secs(30);

/// What a server would otherwise take from the machine.
#[derive(Clone, Copy, Debug)]
pub struct Outside {
    /// The Unix time at which it starts. `xrand.c` starts its random numbers from it.
    pub time: u64,
    /// Where `random()` and `rand()` start from.
    pub seed: u32,
}

/// A defect that the library makes in the server on purpose: once, at the first chance from
/// this pulse on.
#[derive(Clone, Debug)]
pub struct Fault {
    pub pulse: u64,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub enum Kind {
    /// A random number is drawn twice.
    ExtraDraw,
    /// A write with `text` in it to one connection goes to another. Connections count from 1.
    WrongRecipient {
        from: u32,
        to: u32,
        text: String,
    },
    /// One bit of a save of `who` is not as the server wrote it.
    SavedBit {
        who: String,
        offset: usize,
    },
    /// A save of `who` is gone as soon as it is made.
    LostSave {
        who: String,
    },
    Crash,
    /// Not a defect, and it must change nothing: somebody who is not a player connects just
    /// before each player does, and hangs up. Test processes that look for a free port do.
    Stranger,
}

/// As the library reads it.
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // As the server names the file, from its own directory.
        let path = |who: &str| format!("players.d/{}/{who}", &who[..1]);
        let pulse = self.pulse;
        match &self.kind {
            Kind::ExtraDraw => write!(f, "draw {pulse}"),
            Kind::WrongRecipient { from, to, text } => {
                write!(f, "deliver {pulse} {from} {to} {text}")
            }
            Kind::SavedBit { who, offset } => write!(f, "save {pulse} {} {offset}", path(who)),
            Kind::LostSave { who } => write!(f, "lose {pulse} {}", path(who)),
            Kind::Crash => write!(f, "crash {pulse}"),
            Kind::Stranger => write!(f, "stranger {pulse}"), // `connect` makes it, below
        }
    }
}

/// A number that the server drew.
#[derive(Clone, Debug)]
pub struct Draw {
    pub given: Given,
    /// The bounds, both of them included, if the server named any: `number` and `dice` do, and
    /// `random() % 3` does not.
    pub between: Option<(i32, i32)>,
    /// Where: addresses in its program, the innermost first.
    pub callers: [u64; 2],
    /// In the observed test build a bare draw says its caller by name.
    named: Option<Box<str>>,
}

/// What one client received in a pulse.
#[derive(Clone, Debug)]
pub struct Heard {
    pub text: Vec<u8>,
    pub gmcp: Vec<String>,
    /// What the client types is not to be shown, as for a password.
    pub hidden: bool,
    pub closed: bool,
}

/// How often the rule for a character's position ran in a server since its start, in each of
/// the two languages. None: that rule is not in the program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Calls {
    pub cpp: Option<u64>,
    /// By its answer, as `rules_bridge` counts them.
    pub rust: Option<[u64; KEPT + 1]>,
}

/// What the server has seen from an accepted connection, across all pulses.
pub struct Received {
    pub bytes: u64,
    pub closed: bool,
}

/// What happened in a pulse.
pub struct Report {
    pub draws: Vec<Draw>,
    /// The state of the generator in `xrand.c`.
    pub second: Result<String, String>,
    pub calls: Calls,
    /// For each connection, or why we cannot know.
    pub heard: Vec<Result<Heard, String>>,
    /// Includes the server's view of a close, independent of the client's.
    pub read: Vec<Received>,
    /// What the server in Rust says of itself as it ends.
    pub seen: Seen,
    /// How the server ended, if it did.
    pub ended: Option<String>,
}

/// How much of the game somebody has seen who has played on the server in Rust.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// The commands and procedures that have been done.
    pub called: BTreeSet<String>,
    /// What was wanted and is not ported yet.
    pub missing: BTreeSet<String>,
}

struct Connection {
    client: Client,
    /// Its own, by which the server's side knows it.
    port: u16,
    /// How much of what it received was in earlier reports.
    text: usize,
    gmcp: usize,
    /// Why nothing more can be known of it.
    lost: Option<String>,
    /// The player has hung up, and reads nothing any more.
    is_gone: bool,
}

/// A C++ game on another system will not get the same numbers from its C
/// library. Supply only the raw draws. The choice of when and between which
/// bounds to draw remains the game's, as does the whole second generator.
struct Input {
    seed: u32,
    library: Option<Library>,
}

impl Input {
    fn give(&mut self, stream: &mut UnixStream, first: bool, words: usize) {
        assert!((1..=1024).contains(&words));
        if first {
            self.library = Some(Library::seeded(self.seed));
        }
        let library = self
            .library
            .as_mut()
            .expect("a seed before the first block");
        let mut block = Vec::with_capacity(words * 4);
        for _ in 0..words {
            block.extend_from_slice(&library.draw().to_ne_bytes());
        }
        stream.write_all(&block).expect("a block of random draws");
    }
}

pub struct Held<'w> {
    server: Server<'w>,
    strangers: bool,
    channel: BufReader<UnixStream>,
    connections: Vec<Connection>,
    /// Which counts the server reports.
    counts: Vec<Count>,
    input: Option<Input>,
}

#[derive(Clone, Copy, PartialEq)]
enum Count {
    Cpp,
    Rust,
}

/// The counts that the server's program has, each with its address and how many numbers it is.
fn counts_in(build: Build) -> Vec<(Count, u64, usize)> {
    if matches!(build, Build::Port | Build::Observed) {
        return Vec::new();
    }
    let all = [
        (Count::Cpp, "cpp_position_calls", 1),
        (Count::Rust, "RULES_POSITION_ANSWERS", KEPT + 1),
    ];
    let there = |(count, name, length)| Some((count, address(build, name)?, length));
    all.into_iter().filter_map(there).collect()
}

impl<'w> Held<'w> {
    /// Start a server, and stop it before its first pulse. The report is about its start.
    pub fn start(
        world: &'w World,
        build: Build,
        outside: Outside,
        fault: Option<&Fault>,
    ) -> (Held<'w>, Report) {
        Self::with_options(world, build, outside, fault, &[])
    }

    pub(crate) fn with_options(
        world: &'w World,
        build: Build,
        outside: Outside,
        fault: Option<&Fault>,
        options: &[&str],
    ) -> (Held<'w>, Report) {
        static LIBRARY: OnceLock<PathBuf> = OnceLock::new();
        // Long history names and the Mac temporary directory can exhaust sun_path.
        let socket = if cfg!(target_os = "macos") {
            crate::scratch_for_process("pulse").join("s")
        } else {
            world.root.join("lockstep")
        };
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        let counts = counts_in(build);
        listener.set_nonblocking(true).unwrap();
        let mut server = world.launch_with(build, options, |command| {
            if build != Build::Port {
                world.watch(command, build);
            }
            if !matches!(build, Build::Port | Build::Observed) {
                crate::insert(
                    command,
                    LIBRARY.get_or_init(|| crate::interposer("lockstep")),
                );
            }
            command
                .env("LOCKSTEP_SOCKET", &socket)
                .env("LOCKSTEP_TIME", outside.time.to_string())
                .env("LOCKSTEP_SEED", outside.seed.to_string())
                .env("TZ", "UTC");
            if !matches!(build, Build::Port | Build::Observed) {
                names_bounds(command, build);
                // The other builds report the second generator themselves.
                if let Some(address) = address(build, "rgiState") {
                    command.env("LOCKSTEP_SECOND", format!("{address:x}"));
                }
                let places = counts
                    .iter()
                    .map(|(_, at, length)| format!("{at:x}:{length} "));
                command.env("LOCKSTEP_COUNTS", places.collect::<String>());
            }
            if let Some(fault) = fault {
                command.env("LOCKSTEP_FAULT", fault.to_string());
            }
        });
        let start = Instant::now();
        let channel = loop {
            match listener.accept() {
                Ok((channel, _)) => break channel,
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => panic!("the channel to the server: {e}"),
            }
            assert!(
                server.ended().is_none() && start.elapsed() < PATIENCE,
                "the server did not start in lockstep:\n{}",
                tail(&world.log(), 30)
            );
            sleep(Duration::from_millis(1));
        };
        channel.set_nonblocking(false).unwrap();
        channel.set_read_timeout(Some(PATIENCE)).unwrap();
        let mut held = Held {
            server,
            strangers: fault.is_some_and(|f| matches!(f.kind, Kind::Stranger)),
            channel: BufReader::new(channel),
            connections: Vec::new(),
            counts: if build == Build::Observed {
                vec![Count::Cpp]
            } else {
                counts.iter().map(|(count, ..)| *count).collect()
            },
            input: (build == Build::Observed).then_some(Input {
                seed: outside.seed,
                library: None,
            }),
        };
        let report = held.report();
        (held, report)
    }

    /// The server takes one connection in a pulse, so let it do one before the next.
    pub fn connect(&mut self, gmcp: bool) {
        self.with_page(gmcp, None);
    }

    pub(crate) fn with_page(&mut self, gmcp: bool, page: Option<Box<dyn crate::server::Page>>) {
        if self.strangers {
            self.stranger();
        }
        let mut client = self.server.dial(gmcp);
        client.page = page;
        self.connections.push(Connection {
            port: client.port(),
            client,
            text: 0,
            gmcp: 0,
            lost: None,
            is_gone: false,
        });
    }

    /// Somebody who is not a player connects, and hangs up.
    pub fn stranger(&self) {
        drop(self.server.dial(false));
    }

    /// How many bytes this connection has sent in all, with what its client says by itself.
    pub fn sent(&self, connection: usize) -> u64 {
        self.connections[connection].client.sent
    }

    /// Connections count from 0 here, in the order in which they were made.
    pub fn send(&mut self, connection: usize, line: &str) {
        self.connections[connection].client.typed(line);
    }

    /// The player hangs up, which the server notices in its next pulse.
    pub fn hang_up(&mut self, connection: usize) {
        let connection = &mut self.connections[connection];
        connection.client.hang_up();
        connection.is_gone = true;
    }

    /// Let the server do one pulse.
    pub fn pulse(&mut self) -> Report {
        let mut line = "go".to_owned();
        for connection in &self.connections {
            let end = if connection.is_gone { "!" } else { "" };
            line += &format!(" {}:{}{end}", connection.port, connection.client.sent);
        }
        line.push('\n');
        // When the server is gone, the report says so.
        let _ = self.channel.get_mut().write_all(line.as_bytes());
        self.report()
    }

    /// Ask for a shutdown, which the server notices in its next pulse.
    pub fn stop(mut self) -> Report {
        self.server.signal(libc::SIGTERM);
        self.pulse()
    }

    /// In its next pulse something breaks: a signal in C++, and a panic in Rust. No server says anything
    /// after that, also not what numbers would come next.
    pub fn crash(mut self) -> Report {
        let _ = self.channel.get_mut().write_all(b"crash\n");
        Report {
            second: Ok("not known after a crash".to_owned()),
            ..self.report()
        }
    }

    fn report(&mut self) -> Report {
        let mut draws = Vec::new();
        let mut between = None;
        let mut second = Err("the server has no such generator".to_owned());
        let mut calls = Calls::default();
        let mut written: Vec<(u64, bool)> = Vec::new();
        let mut read = Vec::new();
        let mut seen = Seen::default();
        let mut stopped = false;
        let mut exited = false;
        let mut line = String::new();
        while !stopped && !exited {
            line.clear();
            match self.channel.read_line(&mut line) {
                Ok(0) => break,
                Err(e) if e.kind() == ErrorKind::ConnectionReset => break,
                Err(e) => panic!(
                    "the server does not end its pulse ({e}):\n{}",
                    tail(&self.server.world.log(), 30)
                ),
                Ok(_) => {}
            }
            let mut words = line.split_whitespace();
            match words.next() {
                Some(request @ ("seed" | "more")) => {
                    let input = self.input.as_mut().expect("only the observed C++ game");
                    let count = words.next().unwrap().parse().unwrap();
                    assert!(words.next().is_none());
                    input.give(self.channel.get_mut(), request == "seed", count);
                }
                Some("direct") => {
                    assert!(self.input.is_some() && between.is_none());
                    let bits = u32::from_str_radix(words.next().unwrap(), 16).unwrap();
                    let name = words.next().unwrap();
                    assert!(words.next().is_none());
                    draws.push(Draw {
                        given: Given::Bits(bits),
                        between: None,
                        callers: [0; 2],
                        named: Some(name.into()),
                    });
                }
                Some("between") => {
                    let mut numbers = words.map(|w| w.parse().unwrap());
                    between = numbers.next().zip(numbers.next());
                }
                Some(how @ ("draw" | "drew")) => {
                    let mut numbers = words.map(|w| u64::from_str_radix(w, 16).unwrap());
                    let mut next = || numbers.next().unwrap_or(0);
                    let value = next();
                    draws.push(Draw {
                        given: match how {
                            "draw" => Given::Bits(value as u32),
                            _ => Given::Number(value as i32),
                        },
                        between: between.take(),
                        callers: [next(), next()],
                        named: None,
                    });
                }
                Some("connection") => {
                    let numbers: Vec<u64> = words.map(|w| w.parse().unwrap()).collect();
                    let open = numbers[2] == 1;
                    written.push((numbers[0], open));
                    read.push(Received {
                        bytes: numbers[1],
                        closed: !open,
                    });
                }
                Some("second") => second = Ok(words.next().unwrap().to_owned()),
                Some("counts") => {
                    let mut numbers = words.map(|w| w.parse::<u64>().unwrap());
                    let mut next = || numbers.next().expect("as many counts as were asked for");
                    for count in &self.counts {
                        match count {
                            Count::Cpp => calls.cpp = Some(next()),
                            Count::Rust => calls.rust = Some(std::array::from_fn(|_| next())),
                        }
                    }
                }
                // "great sight" is a single registered command.
                Some("called") => {
                    let what = line.trim_end().strip_prefix("called ");
                    seen.called.extend(what.map(str::to_owned));
                }
                Some("missing") => seen.missing.extend(words.next().map(str::to_owned)),
                Some("stop") => stopped = true,
                Some("end") => exited = true,
                _ => panic!("not a report: {line:?}"),
            }
        }
        let ended = (!stopped).then(|| match self.server.wait(PATIENCE) {
            Some(status) => status.to_string(),
            None => "no longer stops, and does not end".to_owned(),
        });
        if !stopped && !exited {
            second = Err("the server ended without a report".to_owned());
        }
        let heard = self
            .connections
            .iter_mut()
            .enumerate()
            .map(|(i, connection)| match written.get(i) {
                // It closes them all as it ends.
                Some((bytes, open)) => connection.hear(*bytes, *open && stopped),
                None if stopped => Err("the server has not taken the connection".to_owned()),
                None => connection.hear(0, false),
            })
            .collect();
        Report {
            draws,
            second,
            calls,
            heard,
            read,
            seen,
            ended,
        }
    }
}

impl Connection {
    /// Read until `bytes` have come in all, and to the end if the server has closed it.
    fn hear(&mut self, bytes: u64, open: bool) -> Result<Heard, String> {
        if let Some(why) = &self.lost {
            return Err(why.clone());
        }
        if self.is_gone {
            return Ok(Heard {
                text: Vec::new(),
                gmcp: Vec::new(),
                hidden: false,
                closed: true,
            });
        }
        let client = &mut self.client;
        let start = Instant::now();
        while client.taken < bytes || !(open || client.closed) {
            if start.elapsed() > PATIENCE || (client.closed && client.taken < bytes) {
                let why = format!("only {} of {bytes} bytes came", client.taken);
                self.lost = Some(why.clone());
                return Err(why);
            }
            client.poll();
        }
        let heard = Heard {
            text: client.received()[self.text..].to_vec(),
            gmcp: client.gmcp[self.gmcp..]
                .iter()
                .map(|m| String::from_utf8_lossy(m).into_owned())
                .collect(),
            hidden: client.hidden,
            closed: client.closed,
        };
        self.text = client.received().len();
        self.gmcp = client.gmcp.len();
        Ok(heard)
    }
}

/// Begins a line of the C++ server's output, before a line that somebody types. Without one it is over.
pub const TYPES: &str = "types: ";
/// Before a name by which a person is found while that is carried out.
pub const FINDS: &str = "finds: ";
/// And before one by which anybody looked for a person, whenever that was.
pub const FINDS_NOBODY: &str = "finds nobody: ";
/// Whether the C++ server says these on this machine.
pub const SAYS_WHOM: bool = cfg!(target_arch = "x86_64");

/// Have the C++ server say between which bounds it wants each number, and who is not found:
/// `interpose/asked.cc`.
fn names_bounds(command: &mut Command, build: Build) {
    static LIBRARIES: Mutex<BTreeMap<Build, PathBuf>> = Mutex::new(BTreeMap::new());
    const WHERE: [&str; 12] = [
        "_Z6numberii",
        "_Z4diceii",
        "_Z12number_rangeii",
        "_Z14number_percentv",
        "rgiState",
        "_Z17get_char_room_visP9char_dataPc",
        "_Z18get_char_vis_worldP9char_dataPcPi",
        "_Z12get_char_visP9char_dataPc",
        "_Z15get_char_linearP9char_dataPKcPiS3_",
        "_Z8get_charPc",
        "_Z13get_char_roomPci",
        "_Z10typed_lineP9char_dataPc",
    ];
    if build == Build::Port || !SAYS_WHOM {
        return;
    }
    let mut libraries = LIBRARIES.lock().unwrap_or_else(|e| e.into_inner());
    let library = libraries
        .entry(build)
        .or_insert_with(|| crate::interposer_with_sources("asked", build));
    crate::insert(command, library);
    let at = WHERE.map(|name| address(build, name).unwrap_or_else(|| panic!("no {name}")));
    command.env("ASKED", at.map(|at| format!("{at:x} ")).concat());
}

fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(output.status.success(), "{command:?} failed");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Where the program has the variable with this name, if it does. One that is `static` has more in
/// front of its name. So has a mark that ASan keeps beside each variable (`__odr_asan.`), and which
/// of the two `nm` lists first depends on the locale: only the whole name tells them apart.
fn address(build: Build, name: &str) -> Option<u64> {
    static KNOWN: Mutex<BTreeMap<Build, String>> = Mutex::new(BTreeMap::new());
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let symbols = known
        .entry(build)
        .or_insert_with(|| run(Command::new("nm").arg(compile::server(build))));
    let internal = format!("_ZL{}{name}", name.len());
    let line = symbols.lines().find(|line| {
        let symbol = line.rsplit(' ').next();
        symbol == Some(name) || symbol == Some(&internal)
    })?;
    u64::from_str_radix(line.split(' ').next()?, 16).ok()
}

/// Where a number was drawn: the first caller outside util_num.c, which has `number` and `dice`.
#[derive(Clone, Debug)]
pub struct Place {
    pub function: String,
    /// The file and the line.
    pub line: String,
}

impl Place {
    /// The server in Rust does not say who draws, and has 0 for each caller.
    fn unknown() -> Place {
        Place {
            function: "?".to_owned(),
            line: "?".to_owned(),
        }
    }

    /// The line does not count, because any change above it moves it.
    pub fn may_be(&self, other: &Place) -> bool {
        let is_unknown = |place: &Place| place.function == "?";
        self.function == other.function || is_unknown(self) || is_unknown(other)
    }
}

/// Names for the callers of these numbers, from what the compiler wrote about the program.
pub fn places(build: Build, draws: &[&Draw]) -> HashMap<u64, Arc<Place>> {
    let addresses: BTreeSet<u64> = draws.iter().flat_map(|d| &d.callers).copied().collect();
    let addresses: Vec<u64> = addresses.into_iter().filter(|at| *at != 0).collect();
    let mut places = HashMap::from([(0, Arc::new(Place::unknown()))]);
    // As many as fit in the arguments of one program.
    for some in addresses.chunks(5_000) {
        let text = run(Command::new("addr2line")
            .args(["-f", "-C", "-e"])
            .arg(compile::server(build))
            .args(some.iter().map(|a| format!("{a:x}"))));
        // The function with its parameters, then the file and the line.
        let lines: Vec<&str> = text.lines().collect();
        for (address, lines) in some.iter().zip(lines.chunks(2)) {
            let line = lines[1].split(" (disc").next().unwrap();
            let line = Path::new(line).file_name().unwrap_or_default();
            let place = Place {
                function: lines[0].split('(').next().unwrap().to_owned(),
                line: line.to_string_lossy().into_owned(),
            };
            places.insert(*address, Arc::new(place));
        }
    }
    places
}

impl Draw {
    pub fn place(&self, places: &HashMap<u64, Arc<Place>>) -> Arc<Place> {
        if let Some(function) = &self.named {
            return Arc::new(Place {
                function: function.to_string(),
                line: "?".to_owned(),
            });
        }
        let mut callers = self.callers.iter().map(|a| &places[a]);
        let outside = callers.find(|p| !p.line.starts_with("util_num.c:"));
        outside
            .cloned()
            .unwrap_or_else(|| Arc::new(Place::unknown()))
    }
}
