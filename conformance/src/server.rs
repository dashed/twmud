//! Starts real servers on throwaway data and plays on them through real connections.
//!
//! The data is the repository's `lib/` without `players.d` and `gods.d`, so no real
//! character is ever loaded, copied or logged in. At most [`PARALLEL`] servers run at once.

#[path = "../../runner/tests/support/fresh_world.rs"]
mod fresh_world;

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::compile::{self, Build};
use crate::repo;
use tw::telnet::{Parser, encode_input, page};

/// In the log: somebody who has left the game would do something still, or something would be done
/// to them. Whoever has left stays in memory until the pulse is over, for whoever has a pointer to
/// them, and the server refuses this.
pub const WOULD: &str = " has left the game, and would ";
const PARALLEL: usize = 8;
const PORTS: std::ops::Range<u16> = 6800..6900;
const HOST: Ipv4Addr = Ipv4Addr::LOCALHOST;
/// Far longer than anything here takes; reaching it means the server hangs.
const PATIENCE: Duration = Duration::from_secs(20);
/// Microseconds. The 300 pulses of an hour of the game are then still 24 seconds. How many of them are
/// over when a server starts, the clock says: see [`Hour`](crate::hour::Hour).
pub const QUICK: u32 = 80_000;
/// How long a client waits for text before it looks at the time again.
const POLL: Duration = Duration::from_millis(50);

/// What valgrind left in `lib/` when a server crashed in 2004 or so: two thirds of all that is there, which no
/// server reads and every world would have a copy of.
const CORE_DUMP: &str = "vgcore.1539";

/// The repository's game data without characters or their addresses, copied once per test process.
fn template() -> &'static Path {
    static TEMPLATE: OnceLock<PathBuf> = OnceLock::new();
    TEMPLATE.get_or_init(|| {
        let lib = crate::scratch_for_process("template").join("lib");
        fs::create_dir(&lib).unwrap();
        for entry in fs::read_dir(repo().join("lib")).expect("read the repository's lib/") {
            let entry = entry.unwrap();
            let name = entry.file_name();
            if !["players.d", "gods.d", "trackchar.list", "CVS", CORE_DUMP]
                .contains(&&*name.to_string_lossy())
            {
                clone(&entry.path(), &lib.join(name));
            }
        }
        fresh_world::players(&lib);
        lib
    })
}

/// Only the world, texts and empty player folders. Share the immutable
/// template between the two games and the cache of initial file hashes.
pub(crate) fn client_template() -> &'static Path {
    static TEMPLATE: OnceLock<PathBuf> = OnceLock::new();
    TEMPLATE.get_or_init(|| {
        let lib = crate::scratch_for_process("client-template").join("lib");
        fresh_world::create(&lib);
        lib
    })
}

fn clone(from: &Path, to: &Path) {
    // -c clones each file on macOS; GNU cp has no such option.
    let status = Command::new("cp")
        .arg(if cfg!(target_os = "macos") {
            "-Rc"
        } else {
            "-R"
        })
        .args([from, to])
        .status()
        .expect("run cp");
    assert!(status.success(), "could not copy {}", from.display());
}

/// One of the [`PARALLEL`] places for a running server.
struct Slot;

static RUNNING: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

impl Slot {
    fn take() -> Slot {
        let mut running = RUNNING.0.lock().unwrap();
        while *running >= PARALLEL {
            running = RUNNING.1.wait(running).unwrap();
        }
        *running += 1;
        Slot
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        *RUNNING.0.lock().unwrap() -= 1;
        RUNNING.1.notify_one();
    }
}

/// A server directory: `lib/`, `logs/` and room for test files. It outlives the servers
/// that run in it, so a test can kill one and start another.
pub struct World {
    pub root: PathBuf,
}

impl World {
    pub fn new(label: &str) -> World {
        Self::with_files(label, |lib| clone(template(), lib))
    }

    /// The same initial files as the standalone client comparisons.
    pub fn for_client(label: &str) -> World {
        Self::with_files(label, |lib| clone(client_template(), lib))
    }

    fn with_files(label: &str, fill: impl FnOnce(&Path)) -> World {
        let root = crate::scratch(label);
        fill(&root.join("lib"));
        fs::create_dir(root.join("logs")).unwrap();
        World { root }
    }

    pub fn lib(&self) -> PathBuf {
        self.root.join("lib")
    }

    /// Where the server keeps the character `name`, which must be lower case.
    pub fn save_path(&self, name: &str) -> PathBuf {
        self.lib().join("players.d").join(&name[..1]).join(name)
    }

    /// The file that has a server crash, for `interpose/pace.c`.
    fn wants_a_crash(&self) -> PathBuf {
        self.root.join("crash")
    }

    /// What the last server has printed. The next one begins this anew.
    pub(crate) fn output(&self) -> String {
        let text = fs::read(self.root.join("output")).unwrap_or_default();
        String::from_utf8_lossy(&text).into_owned()
    }

    /// Everything the server has logged or printed.
    pub fn log(&self) -> String {
        let mut text = self.output();
        for file in fs::read_dir(self.root.join("logs")).unwrap() {
            let logged = fs::read(file.unwrap().path()).unwrap_or_default();
            text += &String::from_utf8_lossy(&logged);
        }
        text
    }

    /// The game used by [`World::start`]. Linux watches the ordinary command
    /// table. On macOS the test copy records each entry at the call itself.
    pub const START_BUILD: Build = if cfg!(target_os = "macos") {
        Build::Observed
    } else {
        Build::Normal
    };

    /// Start a server whose pulses take [`QUICK`] and which is [watched](World::watch), and
    /// wait until it takes connections.
    pub fn start(&self) -> Server<'_> {
        let mut server = self.launch(Self::START_BUILD, |command| {
            World::hurry(command, QUICK);
            self.watch(command, Self::START_BUILD);
            if Self::START_BUILD == Build::Observed {
                command.env("INVENTORY_ONLY", "1");
            }
        });
        assert!(
            server.wait_until_ready(),
            "the server did not start:\n{}",
            tail(&self.log(), 30)
        );
        server
    }

    /// Run a server, after `adjust` has changed the command, without waiting for it.
    pub fn launch(&self, build: Build, adjust: impl FnOnce(&mut Command)) -> Server<'_> {
        self.launch_with(build, &[], adjust)
    }

    /// [`World::launch`] with more `options` for the server, which come after the usual ones
    /// and so win over them.
    pub fn launch_with(
        &self,
        build: Build,
        options: &[&str],
        adjust: impl FnOnce(&mut Command),
    ) -> Server<'_> {
        let slot = Slot::take();
        let ports = Ports::reserve();
        let output = fs::File::create(self.root.join("output")).unwrap();
        let mut command = Command::new(compile::server(build));
        // -a accepts new characters without a god to approve them.
        command
            .args(["-a", "-b", &HOST.to_string(), "-d"])
            .arg(self.lib())
            .args(options)
            .arg(ports.first.to_string())
            .current_dir(self.lib())
            .env("PACE_CRASH", self.wants_a_crash())
            .stdin(Stdio::null())
            .stderr(output.try_clone().unwrap())
            .stdout(output);
        if build.sanitizes() {
            // Go on after an error, to report as many as possible. Leaks are `tw sandbox`'s job.
            // Undefined behaviour is reported with its line; looking up the stack takes seconds.
            command
                .env("ASAN_OPTIONS", "halt_on_error=0:detect_leaks=0")
                .env("UBSAN_OPTIONS", "print_stacktrace=0");
        }
        adjust(&mut command);
        if build.sanitizes() && cfg!(not(target_os = "macos")) {
            // ASan's library would stop the server for coming after the one that hurry loads.
            // Mob programs free with `delete` what they made with `new[]` (mobprog2.c,
            // varfunc.h); ASan on macOS does not look for that, and here it would at every boot.
            let options = command.get_envs().find(|(k, _)| *k == "ASAN_OPTIONS");
            let mut options = options.and_then(|(_, v)| v).unwrap_or_default().to_owned();
            options.push(":verify_asan_link_order=0:alloc_dealloc_mismatch=0");
            command.env("ASAN_OPTIONS", options);
        }
        let child = command.spawn().expect("start the server");
        Server {
            world: self,
            child,
            ports,
            connecting: Mutex::new(()),
            _slot: slot,
        }
    }

    /// Run `command` where it can only write in this world, connect to nobody, signal only
    /// itself, and start only what a save needs: some commands of gods hand what they are
    /// given to a shell.
    pub fn confine(&self, command: &mut Command) {
        let quote = |path: &Path| format!("\"{}\"", path.display());
        let binary = Path::new(command.get_program()).to_owned();
        let mut programs = vec![binary.clone()];
        for program in ["/usr/bin/env", "/bin/sh", "/bin/bash", "/bin/cp", "/bin/mv"] {
            programs.push(program.into());
        }
        // The sanitizer runs this, through a terminal, to name the lines in its report.
        let atos = Command::new("xcrun").args(["-f", "atos"]).output().unwrap();
        let atos = String::from_utf8(atos.stdout).unwrap();
        programs.extend([atos.trim().into(), "/usr/bin/atos".into()]);
        let programs: Vec<String> = programs
            .iter()
            .map(|p| format!("(literal {})", quote(p)))
            .collect();
        let root = fs::canonicalize(&self.root).unwrap();
        let profile = format!(
            "(version 1)(allow default)\
             (deny file-write*)(allow file-write* (subpath {}) (literal \"/dev/null\")\
             (literal \"/dev/ptmx\") (regex #\"^/dev/ttys\"))\
             (deny network-outbound)\
             (deny signal)(allow signal (target self) (target children))\
             (deny process-exec)(allow process-exec {})",
            quote(&root),
            programs.join(" ")
        );
        let inner = std::mem::replace(command, Command::new("/usr/bin/sandbox-exec"));
        // macOS takes the DYLD_ variables away from sandbox-exec, so `env` sets them after it.
        command.args(["-p", &profile, "/usr/bin/env"]);
        for (name, value) in inner.get_envs() {
            let mut setting = name.to_owned();
            setting.push("=");
            setting.push(value.expect("only sets variables"));
            command.arg(setting);
        }
        command.arg(binary).args(inner.get_args());
        command.current_dir(inner.get_current_dir().unwrap());
    }

    /// Shorten the server's pulses from 250,000 `microseconds`. It reads one line from each
    /// player per pulse, so a test spends most of its time waiting for them. Game time runs
    /// faster too: every 300 pulses characters get hungry and heal, for the first time when the
    /// clock says so, which can be in the first pulse. See [`Hour`](crate::hour::Hour).
    pub fn hurry(command: &mut Command, microseconds: u32) {
        static LIBRARY: OnceLock<PathBuf> = OnceLock::new();
        crate::insert(command, LIBRARY.get_or_init(|| crate::interposer("pace")));
        command.env("PACE_US", microseconds.to_string());
    }

    /// The first line of each sanitizer report so far, without addresses, each kind once. With them
    /// what the log says of old pointers, which the sanitizers do not see: see [`WOULD`].
    pub fn sanitizer_reports(&self) -> Vec<String> {
        let mut reports: Vec<String> = self
            .log()
            .lines()
            .filter(|l| {
                l.starts_with("SUMMARY: ") || l.contains(": runtime error: ") || l.contains(WOULD)
            })
            .map(|l| {
                let line = l.rsplit('/').next().unwrap();
                line.rsplit(" :: ").next().unwrap().to_owned()
            })
            .collect();
        reports.sort();
        reports.dedup();
        reports
    }

    /// Delete the directory. Not done on drop, so that a failed test leaves it to look at.
    pub fn delete(self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

/// A free port and the next one, which the server's `whod` listens on. They stay ours, also
/// against other test processes, whatever their TMPDIR, until this is dropped.
pub struct Ports {
    pub first: u16,
    _lock: fs::File,
}

impl Ports {
    pub fn reserve() -> Ports {
        static NEXT: AtomicU16 = AtomicU16::new(0);
        let locks = Path::new("/tmp/tw-conf-ports");
        fs::create_dir_all(locks).unwrap();
        // Processes start at different places, so that they seldom want the same pair.
        let start = std::process::id() as u16 % 50 + NEXT.fetch_add(1, Ordering::Relaxed);
        for i in 0..50 {
            let first = PORTS.start + (start + i) % 50 * 2;
            let lock = fs::File::create(locks.join(first.to_string())).unwrap();
            // SAFETY: flock(2) on a file we have open. The lock ends when the file is closed.
            let locked = unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if locked == 0 && [first, first + 1].into_iter().all(is_free) {
                return Ports { first, _lock: lock };
            }
        }
        panic!("setup: no two neighbouring ports are free in {PORTS:?}");
    }
}

/// Nobody answers there, and we could listen ourselves. A listener on all addresses answers,
/// but does not stop us from listening on one.
fn is_free(port: u16) -> bool {
    TcpStream::connect((HOST, port)).is_err() && TcpListener::bind((HOST, port)).is_ok()
}

pub fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

pub struct Server<'w> {
    pub world: &'w World,
    child: Child,
    ports: Ports,
    connecting: Mutex<()>,
    _slot: Slot,
}

impl Server<'_> {
    /// False when the server ends before it takes connections.
    pub fn wait_until_ready(&mut self) -> bool {
        let start = Instant::now();
        // A sanitizer build takes several times as long to load the world.
        while start.elapsed() < Duration::from_secs(90) {
            if self.world.log().contains("Entering game loop") {
                return true;
            }
            if self.child.try_wait().unwrap().is_some() {
                return false;
            }
            sleep(Duration::from_millis(50));
        }
        false
    }

    pub fn pid(&self) -> i32 {
        self.child.id() as i32
    }

    /// How the server ended, if it has.
    pub fn ended(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().unwrap()
    }

    pub fn wait(&mut self, patience: Duration) -> Option<ExitStatus> {
        let start = Instant::now();
        while start.elapsed() < patience {
            if let Some(status) = self.ended() {
                return Some(status);
            }
            sleep(Duration::from_millis(20));
        }
        None
    }

    pub fn signal(&self, signal: i32) {
        // SAFETY: plain kill(2) on our own child, which has not been waited for.
        unsafe { libc::kill(self.pid(), signal) };
    }

    /// Has a [hurried](World::hurry) server crash as a bug in the game would make it, and waits
    /// until it has saved its players and ended.
    ///
    /// It crashes in the sleep between two pulses. A signal from outside comes anywhere: in the
    /// middle of a save, which then is not made, or while a lock is held.
    pub fn crash(&mut self) {
        let wanted = self.world.wants_a_crash();
        fs::write(&wanted, "").unwrap();
        let status = self.wait(PATIENCE);
        fs::remove_file(wanted).unwrap();
        let ended = status.and_then(|status| status.signal());
        assert_eq!(
            ended,
            Some(libc::SIGABRT),
            "{status:?} after a crash:\n{}",
            tail(&self.world.log(), 30)
        );
    }

    /// Ask for a shutdown, which saves everyone, and check that it ends well.
    pub fn stop(mut self) {
        self.signal(libc::SIGTERM);
        let status = self.wait(PATIENCE).expect("the server ignored SIGTERM");
        assert_eq!(
            status.signal(),
            None,
            "died while stopping:\n{}",
            tail(&self.world.log(), 30)
        );
        assert_eq!(status.code(), Some(0));
    }

    /// Connect and wait for the greeting. One at a time, because the server takes one new
    /// connection per pulse and lets only five wait (`listen` in comm.c).
    pub fn connect(&self) -> Client {
        self.connect_as(Parser::new())
    }

    /// None when nothing answers.
    pub fn try_connect(&self) -> Option<Client> {
        self.open(Parser::new()).ok()
    }

    /// [`Server::connect`] with a client that takes GMCP: see [`Client::gmcp`].
    pub fn connect_gmcp(&self) -> Client {
        self.connect_as(Parser::with_gmcp())
    }

    fn connect_as(&self, parser: Parser) -> Client {
        self.open(parser)
            .unwrap_or_else(|why| panic!("{why}\n{}", tail(&self.world.log(), 40)))
    }

    /// Or why there is no greeting.
    fn open(&self, parser: Parser) -> Result<Client, String> {
        self.greeting(|port| Client::open(port, parser))
    }

    /// Take plain text and check separately that the game respected the choice.
    pub fn watching_refusal(&self) -> Result<Client, String> {
        self.greeting(Client::watching_refusal)
    }

    fn greeting(&self, open: impl FnOnce(u16) -> Result<Client, String>) -> Result<Client, String> {
        let _turn = self.connecting.lock().unwrap_or_else(|e| e.into_inner());
        open(self.ports.first)
    }

    /// Connect without waiting for the greeting, which a server that is held does not send.
    pub fn dial(&self, gmcp: bool) -> Client {
        let parser = if gmcp {
            Parser::with_gmcp()
        } else {
            Parser::new()
        };
        let mut client = Client::dial(self.ports.first, parser).expect("connect");
        // A terminal that declines discards every panel. As in watching_refusal,
        // listen separately so the comparison still sees any the game sends.
        if !gmcp {
            client.observer = Some(Parser::with_gmcp());
        }
        client
    }
}

impl Drop for Server<'_> {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A page attached to one client. Each call returns what it sent back to the relay.
pub trait Page: Send + Sync {
    fn receives(&mut self, messages: Vec<String>) -> Vec<String>;
    fn types(&mut self, line: &str) -> String;
}

/// A telnet client, using the parser of `tw connect`.
pub struct Client {
    stream: TcpStream,
    parser: Parser,
    /// Listens only. Every reply still comes from the actual client.
    observer: Option<Parser>,
    unread: Vec<u8>,
    pub(crate) page: Option<Box<dyn Page>>,
    transcript: Vec<u8>,
    /// GMCP messages heard by the client or its passive observer.
    pub gmcp: Vec<Vec<u8>>,
    /// The server has asked for typing not to be shown.
    pub hidden: bool,
    pub closed: bool,
    /// All bytes so far, with the telnet commands: what arrived here, and what went out.
    pub taken: u64,
    pub sent: u64,
}

impl Client {
    /// The bytes of a message from a page take the same path as in tw web.
    fn relay(&mut self, text: &str) {
        let mut bytes = Vec::new();
        page::from_page(text, self.parser.gmcp_on(), &mut bytes).unwrap();
        self.send_raw(&bytes);
    }

    pub(crate) fn typed(&mut self, line: &str) {
        if let Some(page) = &mut self.page {
            let text = page.types(line);
            self.relay(&text);
        } else {
            self.send(line);
        }
    }

    /// Connect and wait for the greeting. None when nothing answers.
    pub fn connect(port: u16) -> Option<Client> {
        Client::open(port, Parser::new()).ok()
    }

    /// Use the same greeting for the supervised server and a child of the test.
    pub fn open(port: u16, parser: Parser) -> Result<Client, String> {
        Self::greeting(port, parser, None)
    }

    /// Decline GMCP. A second parser sees the offer and would decode
    /// any panels the server sent in spite of the refusal.
    pub fn watching_refusal(port: u16) -> Result<Client, String> {
        Self::greeting(port, Parser::new(), Some(Parser::with_gmcp()))
    }

    /// Both games offer GMCP before the greeting. Neither sends WONT
    /// for the first refusal, so the observer must still be listening.
    pub fn heard_no_panels(&self) -> bool {
        self.observer.as_ref().is_some_and(Parser::gmcp_on) && self.gmcp.is_empty()
    }

    fn greeting(port: u16, parser: Parser, observer: Option<Parser>) -> Result<Client, String> {
        let client = Client::dial(port, parser);
        let mut client = client.map_err(|e| format!("cannot connect: {e}"))?;
        client.observer = observer;
        if client.wait_for(&["wish to be known? "], PATIENCE).is_some() {
            return Ok(client);
        }
        let end = if client.closed { ", and hung up" } else { "" };
        let said = String::from_utf8_lossy(&client.transcript);
        Err(format!("no greeting. The server said {said:?}{end}"))
    }

    fn dial(port: u16, parser: Parser) -> std::io::Result<Client> {
        let address = SocketAddr::from((HOST, port));
        let stream = TcpStream::connect_timeout(&address, PATIENCE)?;
        stream.set_read_timeout(Some(POLL)).unwrap();
        stream.set_nodelay(true).unwrap();
        Ok(Client {
            stream,
            parser,
            observer: None,
            unread: Vec::new(),
            page: None,
            transcript: Vec::new(),
            gmcp: Vec::new(),
            hidden: false,
            closed: false,
            taken: 0,
            sent: 0,
        })
    }

    /// Another connection to the same server.
    pub fn again(&self) -> Client {
        Client::connect(self.stream.peer_addr().unwrap().port()).expect("connect")
    }

    /// Our end's port, by which the server's side can tell this client from others.
    pub fn port(&self) -> u16 {
        self.stream.local_addr().unwrap().port()
    }

    pub fn send(&mut self, line: impl AsRef<[u8]>) {
        let mut line = line.as_ref().to_vec();
        line.push(b'\n');
        self.send_raw(&encode_input(&line));
    }

    pub fn send_raw(&mut self, bytes: &[u8]) {
        match self.stream.write_all(bytes) {
            Ok(()) => self.sent += bytes.len() as u64,
            Err(e) if matches!(e.kind(), ErrorKind::BrokenPipe | ErrorKind::ConnectionReset) => {
                self.closed = true;
            }
            Err(e) => panic!("send: {e}"),
        }
    }

    /// Take in what has arrived, waiting up to [`POLL`]. True when something did.
    pub fn poll(&mut self) -> bool {
        let mut buf = [0; 8192];
        match self.stream.read(&mut buf) {
            Ok(0) => self.closed = true,
            Ok(n) => {
                self.taken += n as u64;
                let out = self.parser.feed(&buf[..n]);
                if let Some(observer) = &mut self.observer {
                    self.gmcp.extend(observer.feed(&buf[..n]).gmcp);
                }
                self.unread.extend(&out.data);
                self.transcript.extend(&out.data);
                if let Some(echo) = out.local_echo {
                    self.hidden = !echo;
                }
                self.send_raw(&out.reply);
                if let Some(page) = &mut self.page {
                    let mut messages = Vec::new();
                    page::to_page(&out, |kind, body| {
                        messages.push(page::message(kind, body));
                        true
                    });
                    if !messages.is_empty() {
                        for text in page.receives(messages) {
                            self.relay(&text);
                        }
                    }
                }
                self.gmcp.extend(out.gmcp);
                return true;
            }
            // Interrupted: a read with a time limit ends so when this process is stopped and
            // goes on, for example. Nothing has arrived, and the caller knows how long to wait.
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(e) if e.kind() == ErrorKind::ConnectionReset => self.closed = true,
            Err(e) => panic!("receive: {e}"),
        }
        false
    }

    /// Take in everything that has arrived, and wait `patience` for more. False when the server
    /// has closed the connection.
    pub fn is_open(&mut self, patience: Duration) -> bool {
        // macOS refuses this for a connection that the other side has closed. What it sent
        // before that can still be read, without waiting.
        let open = self.stream.set_read_timeout(Some(patience)).is_ok();
        while !self.closed && self.poll() {}
        self.closed |= !open || self.stream.set_read_timeout(Some(POLL)).is_err();
        !self.closed
    }

    /// Read until one of `texts` appears, and return its index and everything up to it.
    /// `None` when the server closes the connection or nothing comes in time.
    pub fn wait_for(&mut self, texts: &[&str], patience: Duration) -> Option<(usize, String)> {
        let start = Instant::now();
        loop {
            let found = texts
                .iter()
                .enumerate()
                .filter_map(|(i, t)| {
                    let at = self
                        .unread
                        .windows(t.len())
                        .position(|w| w == t.as_bytes())?;
                    Some((at + t.len(), i))
                })
                .min();
            if let Some((end, i)) = found {
                let seen: Vec<u8> = self.unread.drain(..end).collect();
                return Some((i, String::from_utf8_lossy(&seen).into_owned()));
            }
            if self.closed || start.elapsed() > patience {
                return None;
            }
            self.poll();
        }
    }

    pub fn expect(&mut self, text: &str) -> String {
        match self.wait_for(&[text], PATIENCE) {
            Some((_, seen)) => seen,
            None => panic!(
                "no {text:?} ({}); the session ended with:\n{}",
                if self.closed {
                    "connection closed"
                } else {
                    "timed out"
                },
                tail(&self.transcript(), 25)
            ),
        }
    }

    /// Close the connection, as a player whose line drops.
    pub fn hang_up(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
        self.closed = true;
    }

    /// Close the connection as a line that drops does: at once, with a reset, so that the
    /// server reads what was sent, and its writes after that fail.
    pub fn reset(self) {
        let at_once = libc::linger {
            l_onoff: 1,
            l_linger: 0,
        };
        // SAFETY: setsockopt(2) on a socket we have open, with a linger the size it says.
        let set = unsafe {
            libc::setsockopt(
                self.stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_LINGER,
                (&at_once as *const libc::linger).cast(),
                size_of::<libc::linger>() as libc::socklen_t,
            )
        };
        assert_eq!(set, 0, "{}", std::io::Error::last_os_error());
    }

    /// What has arrived, without the telnet commands.
    pub fn received(&self) -> &[u8] {
        &self.transcript
    }

    pub fn transcript(&self) -> String {
        String::from_utf8_lossy(&self.transcript).into_owned()
    }

    /// From the greeting to the menu, as a character that exists.
    pub fn log_in(&mut self, name: &str, password: &str) {
        self.send(name);
        self.expect("Password: ");
        self.send(password);
        self.expect("PRESS RETURN: ");
        self.send("");
        self.expect("Pick one: ");
    }

    /// From the menu into the game. The echo of a command shows that play has begun.
    pub fn enter_game(&mut self) {
        self.send("1");
        self.send("save");
        self.expect("Saving.");
    }

    /// Leave the game, which saves the character, and close the connection.
    pub fn leave(&mut self) {
        self.quit();
        self.leave_menu();
    }

    /// From the game to the menu, where the character is in no room but still in memory.
    pub fn quit(&mut self) {
        self.send("quit");
        self.expect("Pick one: ");
    }

    pub fn leave_menu(&mut self) {
        self.send("0");
        let start = Instant::now();
        while !self.closed && start.elapsed() < PATIENCE {
            self.poll();
        }
        assert!(self.closed, "still connected after leaving the menu");
    }

    /// Make a new character, up to the menu.
    pub fn create(&mut self, name: &str, password: &str) {
        self.send(name);
        self.expect("(Y/N)? ");
        self.send("y");
        self.expect("Give me a password for ");
        self.send(password);
        self.expect("retype password: ");
        self.send(password);
        self.expect("1) ");
        self.make();
    }

    /// Answer the questions for a new character with the first race, class and behaviour on
    /// offer, up to the menu.
    pub fn make(&mut self) {
        self.send("1");
        self.expect("ale");
        self.send("m");
        self.expect("Class:  ");
        self.send("1");
        self.expect("Behavior:");
        self.send("1");
        self.expect("Hit Enter");
        self.send("");
        self.expect("PRESS RETURN: ");
        self.send("");
        self.expect("Pick one: ");
    }
}
