//! `tw serve`: build the server, prepare the runtime directory, then run the server
//! and restart it the way src/autorun did:
//!
//! - exit 0: the game was shut down (or refused to start); stop.
//! - exit 52: a reboot from inside the game; start it again.
//! - anything else, including death by signal: a crash; start it again after a
//!   pause, unless it has crashed [`MAX_CRASHES`] times within [`CRASH_WINDOW`].
//! - over the memory ceiling: stopped with SIGTERM, which saves every character
//!   (SIGKILL if it is still running [`MEMORY_GRACE`] later), and counted as a crash.
//!
//! The server runs in its own process group so the terminal's Ctrl-C reaches only
//! `tw`, which then sends SIGTERM and waits: the server saves every connected
//! character before it exits. A second Ctrl-C kills it outright.
//!
//! [`supervise`] is shared with `tw sandbox`.

use std::collections::VecDeque;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use machine::install::timeline::Origin;
use machine::recording::launch::History;
use machine::signals;
use savefile::Note;

use crate::compile::{self, Toolchain, Variant};
use crate::confine::{self, Confinement};
use crate::error::{Context, Error, Result};
use crate::events::{self, V};
use crate::memory::{self, Ceiling, FootprintLog};
use crate::replay::{Program, Recording};
use crate::repo;
use crate::rules::Rules;
use crate::runtime::{self, DirLock, Recovery, Runtime};
use crate::timeline::{self, Process, Timeline};

pub(crate) const DEFAULT_MIB: u64 = 256;

/// The server logs this once it has loaded the world and accepts players.
const READY_MARKER: &[u8] = b"Entering game loop";
const REBOOT_EXIT_CODE: i32 = 52;
const REBOOT_DELAY: Duration = Duration::from_secs(1);
const CRASH_DELAY: Duration = Duration::from_secs(5);
const CRASH_WINDOW: Duration = Duration::from_secs(10 * 60);
const MAX_CRASHES: usize = 5;
const POLL: Duration = Duration::from_millis(100);
/// How often the memory footprint is checked against the ceiling.
const MEMORY_CHECK: Duration = Duration::from_secs(1);
/// How often the footprint is written to logs/footprint.tsv.
const FOOTPRINT_LOG_EVERY: Duration = Duration::from_secs(10);
/// How long a server over the memory ceiling gets to save and exit after SIGTERM.
pub const MEMORY_GRACE: Duration = Duration::from_secs(10);
/// How long a server asked to stop (Ctrl-C, SIGTERM, SIGHUP) gets before SIGKILL.
/// Saving every player takes well under a second; a server still running after
/// this is stuck, and nobody may be there to press Ctrl-C again (a closed terminal).
pub const STOP_DEADLINE: Duration = Duration::from_secs(30);
pub const DEFAULT_PORT: u16 = 6000;

pub fn run(
    port: u16,
    bind: Ipv4Addr,
    dir: Option<PathBuf>,
    rules: Rules,
    access: Access,
    max_memory: Ceiling,
    travel: Travel,
) -> Result<ExitCode> {
    if !access.passwords && !bind.is_loopback() {
        return Err(Error::msg(format!(
            "--no-passwords would let any machine that reaches {bind} play every character; \
             leave out --bind or --no-passwords"
        )));
    }
    let travel = travel.check()?;
    let repo = repo::root()?;
    let dir = dir.unwrap_or_else(|| repo.join("run"));
    runtime::check_use(&dir, runtime::Use::Serve)?;
    let lock = DirLock::acquire(&dir)?;
    ensure_ports_free(bind, port)?;
    let (binary, _) = server_binary(&repo, Variant::Normal, rules)?;
    let travel = travel.check_binary(&binary)?;

    let rt = runtime::prepare(&repo.join("lib"), &dir, runtime::Use::Serve)?;
    if rt.created {
        status!("copied the game data to {}", rt.lib.display());
    }
    status!(
        "characters are saved in {}",
        rt.lib.join("players.d").display()
    );
    report_recovery(&rt.recovery);
    if !bind.is_loopback() {
        status!("listening on {bind}: other machines that can reach this one can connect");
    }
    let confinement = confinement(access.confine, &dir, &binary, bind, port, Vec::new());
    announce_ceiling(max_memory);
    access.announce();
    travel.announce(&rt.dir);

    let (code, _) = supervise(&Server {
        binary,
        rt,
        bind,
        port,
        lock,
        confinement,
        passwords: access.passwords,
        max_memory: max_memory.0,
        env: Vec::new(),
        travel,
    })?;
    Ok(code)
}

/// Say what save recovery did: character names and file paths, never their contents.
pub fn report_recovery(recovery: &Recovery) {
    if let Some(name) = recovery.change_of_name {
        let which = match name {
            rules::rename::Name::Former => "former",
            rules::rename::Name::Latter => "new",
        };
        status!("settled an interrupted change of name. The player and mail have the {which} name");
    }
    for (name, suffix) in &recovery.restored {
        status!(
            "restored players.d/{name} from {name}{suffix}: the server was stopped in the middle of saving it"
        );
    }
    for (name, previous) in &recovery.crash_saves {
        status!(
            "players.d/{name} now holds the save the server made as it crashed. A crash can \
             damage what is saved: if the character is not as it should be, stop the server \
             and copy {} over lib/players.d/{name}",
            previous.display()
        );
    }
    for (file, kept) in &recovery.set_aside {
        status!("moved {file}, which was not needed, to {}", kept.display());
    }
    if recovery.removed > 0 {
        status!(
            "deleted {} unfinished .tmp file(s) beside readable saves",
            recovery.removed
        );
    }
    for m in &recovery.mended {
        status!(
            "mended players.d/{}, whose file had been cut off: {}. The damaged file is kept as {}",
            m.character,
            m.cut,
            m.kept.display()
        );
        report_notes(&format!("players.d/{}", m.character), &m.notes);
    }
    for name in &recovery.not_mended {
        status!(
            "WARNING: players.d/{name} was cut off and cannot be played, and is left as it is: \
             mended it would be longer than any save can be"
        );
    }
    for (name, kept) in &recovery.gods_copies {
        status!(
            "WARNING: players.d/{name} was cut off and cannot be played, but gods.d/{name} is \
             readable, so both are left for you to choose: copy gods.d/{name} over \
             players.d/{name} to play from it, or delete gods.d/{name} to have the save mended \
             at the next start. A copy of gods.d/{name} is kept as {}",
            kept.display()
        );
    }
    for name in &recovery.unreadable {
        status!(
            "WARNING: players.d/{name} has no readable save, and no copy of one was found. \
             `tw check-saves` shows what is wrong; character-backups has any copies moved aside."
        );
    }
}

/// Say what a file had that no server would keep, and so is gone from the one in its place.
pub fn report_notes(file: &str, notes: &[Note]) {
    for note in notes {
        status!("{file} no longer has what no server keeps: {note}");
    }
}

pub fn announce_ceiling(max_memory: Ceiling) {
    match max_memory.0 {
        Some(bytes) => status!(
            "memory ceiling {}: above it the server is stopped (characters saved) and restarted",
            memory::format_size(bytes)
        ),
        None => status!("no memory ceiling (--max-memory off)"),
    }
}

/// The server binary: built from src/ plus compat/ patches, or TW_SERVER (for tests, and for
/// the container image, which has no compiler), with the toolchain that built it.
pub fn server_binary(
    repo: &Path,
    variant: Variant,
    rules: Rules,
) -> Result<(PathBuf, Option<Toolchain>)> {
    let (path, toolchain) = match env::var_os("TW_SERVER") {
        // It would run whatever that server was built with, and seem to have done as asked.
        Some(path) if rules != Rules::default() => {
            return Err(Error::msg(format!(
                "--rules {} is for a server that tw builds, and TW_SERVER names one that is \
                 there already ({}). Leave out one of them.",
                rules.name(),
                Path::new(&path).display()
            )));
        }
        Some(path) => {
            status!(
                "using {} from TW_SERVER instead of building",
                Path::new(&path).display()
            );
            (PathBuf::from(path), None)
        }
        None => {
            let toolchain = Toolchain::detect(variant)?;
            let built = compile::build(repo, variant, rules, &toolchain, &|s| status!("{s}"))?;
            if !built.rebuilt {
                status!(
                    "server is up to date ({} compatibility patch(es) applied)",
                    built.patches
                );
            }
            match rules {
                Rules::Cpp => {}
                Rules::Rust => status!("the rules in rules/ decide, instead of the C++ ones"),
                Rules::Both => status!(
                    "the C++ rules and those in rules/ both run, and the server stops when \
                     they do not agree"
                ),
            }
            (built.binary, Some(toolchain))
        }
    };
    let path = fs::canonicalize(&path).context(format_args!("server binary {}", path.display()))?;
    Ok((path, toolchain))
}

/// The confinement to use, or `None`, saying which.
pub fn confinement(
    wanted: bool,
    dir: &Path,
    binary: &Path,
    bind: Ipv4Addr,
    port: u16,
    extra_read: Vec<PathBuf>,
) -> Option<Confinement> {
    if !wanted {
        status!("the server runs unconfined (--no-confine)");
        return None;
    }
    if !confine::available() {
        status!(
            "the server runs UNCONFINED: confinement uses sandbox-exec, which only macOS has, \
             so nothing limits what the server can read, write or connect to"
        );
        return None;
    }
    let mut c = Confinement::new(dir, binary, bind.is_loopback(), port);
    c.extra_read.extend(extra_read);
    status!(
        "the server is confined: it writes only in {} and makes no outbound connections",
        c.runtime_dir.display()
    );
    Some(c)
}

/// Fail early with a clear message instead of letting the server retry bind(2)
/// for a minute and exit. Connecting also catches a server bound to 0.0.0.0,
/// which a test bind to 127.0.0.1 would not.
pub fn ensure_ports_free(bind: Ipv4Addr, port: u16) -> Result<()> {
    let host = if bind.is_unspecified() {
        Ipv4Addr::LOCALHOST
    } else {
        bind
    };
    for (p, what) in [(port, "game port"), (port + 1, "whod port (PORT+1)")] {
        let addr = SocketAddr::from((host, p));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok() {
            return Err(Error::msg(format!(
                "something is already listening on {addr}, the {what}. Is another `tw serve` running? Choose another --port."
            )));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerExit {
    Shutdown,
    Reboot,
    Crash,
}

/// `code` is `None` when the server was killed by a signal.
pub fn classify(code: Option<i32>) -> ServerExit {
    match code {
        Some(0) => ServerExit::Shutdown,
        Some(REBOOT_EXIT_CODE) => ServerExit::Reboot,
        _ => ServerExit::Crash,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Stop,
    Restart(Duration),
    GiveUp,
}

/// Restart after reboots and crashes, but not after the server has crashed
/// `max_crashes` times within `window`, which means it cannot stay up.
pub struct RestartPolicy {
    window: Duration,
    max_crashes: usize,
    crashes: VecDeque<Instant>,
}

impl RestartPolicy {
    pub fn new(window: Duration, max_crashes: usize) -> Self {
        RestartPolicy {
            window,
            max_crashes,
            crashes: VecDeque::new(),
        }
    }

    pub fn on_exit(&mut self, exit: ServerExit, now: Instant) -> Action {
        match exit {
            ServerExit::Shutdown => Action::Stop,
            ServerExit::Reboot => Action::Restart(REBOOT_DELAY),
            ServerExit::Crash => {
                while self
                    .crashes
                    .front()
                    .is_some_and(|&t| now.duration_since(t) >= self.window)
                {
                    self.crashes.pop_front();
                }
                self.crashes.push_back(now);
                if self.crashes.len() >= self.max_crashes {
                    Action::GiveUp
                } else {
                    Action::Restart(CRASH_DELAY)
                }
            }
        }
    }
}

enum RunEnd {
    /// The server exited by itself.
    Exited { status: ExitStatus, ready: bool },
    /// The server exited after we asked it to stop. `deadline`: tw killed it because
    /// it had not exited [`STOP_DEADLINE`] after the request.
    Stopped { status: ExitStatus, deadline: bool },
    /// The server exited after going over the memory ceiling.
    OverMemory { status: ExitStatus, footprint: u64 },
}

/// Everything needed to run, and restart, one server.
pub struct Server {
    pub binary: PathBuf,
    pub rt: Runtime,
    pub bind: Ipv4Addr,
    pub port: u16,
    /// Held while the server may run, and inherited by it.
    pub lock: DirLock,
    pub confinement: Option<Confinement>,
    /// Ask players for their passwords.
    pub passwords: bool,
    pub max_memory: Option<u64>,
    /// Extra environment, such as sanitizer options.
    pub env: Vec<(String, String)>,
    pub travel: Travel,
}

/// What the server may reach, and who may reach a character.
#[derive(Clone, Copy, Debug)]
pub struct Access {
    /// Run the server confined to its directory (macOS).
    pub confine: bool,
    /// Ask players for their passwords.
    pub passwords: bool,
}

impl Access {
    pub fn announce(self) {
        if !self.passwords {
            status!("passwords are not asked for: type a character's name to play it");
        }
    }
}

/// Time travel and recording, both macOS only: see [`crate::timeline`] and
/// [`crate::replay`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Travel {
    /// Keep frozen copies of the server, so that `tw rewind` can go back.
    pub timeline: bool,
    /// Record everything that reaches the server, for `tw replay`.
    pub record: bool,
}

impl Travel {
    fn any(self) -> bool {
        self.timeline || self.record
    }

    /// Refuse what this platform cannot do, before anything is built.
    pub fn check(self) -> Result<Travel> {
        if cfg!(not(target_os = "macos")) && self.any() {
            return Err(Error::msg(
                "time travel and recording need macOS (--time-travel, --record)",
            ));
        }
        Ok(self)
    }

    /// The automatic setting requires support for both operations.
    pub fn available(binary: &Path) -> bool {
        Program::of(binary).is_some()
    }

    /// Refuse an unsupported program before preparing the world.
    pub fn check_binary(self, binary: &Path) -> Result<Travel> {
        if self.any() && !Self::available(binary) {
            return Err(Error::msg(format!(
                "{} does not support the requested recording or time travel",
                binary.display()
            )));
        }
        Ok(self)
    }

    /// Say what is on, once.
    pub fn announce(self, dir: &Path) {
        if self.timeline {
            status!(
                "time travel: a moment every {} s; `cargo run -- rewind 30s --dir {}` \
                 takes the game back, and `cargo run -- timeline --dir {}` lists the moments",
                timeline::EVERY.as_secs(),
                dir.display(),
                dir.display()
            );
        }
        if self.record {
            status!(
                "recording everything that reaches the server, passwords too, in {}",
                dir.join("recordings").display()
            );
        }
    }
}

/// How one run of the server ended.
pub struct RunRecord {
    pub run: u32,
    pub pid: u32,
    pub ended: String,
    /// The server exited by itself (exit(3) ran its atexit handlers, such as the
    /// leak check), rather than being killed by a signal.
    pub exited: bool,
    /// The server crashed: it ended with neither a shutdown nor a reboot status, and
    /// not because tw killed it (over the memory ceiling, or stuck while stopping).
    pub crashed: bool,
}

/// Run the server until it is stopped, restarting it after reboots and crashes.
pub fn supervise(server: &Server) -> Result<(ExitCode, Vec<RunRecord>)> {
    let mut runs = Vec::new();
    let code = supervise_runs(server, &mut runs)?;
    Ok((code, runs))
}

fn supervise_runs(server: &Server, runs: &mut Vec<RunRecord>) -> Result<ExitCode> {
    signals::install(&[signals::SIGINT, signals::SIGTERM, signals::SIGHUP])
        .context("installing signal handlers")?;
    let log_path = server.rt.logs.join("server.log");
    let footprint_path = server.rt.logs.join("footprint.tsv");
    let mut footprints = FootprintLog::open(&footprint_path)
        .map_err(|e| {
            status!(
                "not recording memory use in {}: {e}",
                footprint_path.display()
            )
        })
        .ok();
    let mut timeline = match server.travel.timeline {
        true => Some(Timeline::new(
            &server.rt.dir,
            &server.rt.lib,
            timeline::EVERY,
        )?),
        false => None,
    };
    let mut policy = RestartPolicy::new(CRASH_WINDOW, MAX_CRASHES);
    let mut run = 0;
    loop {
        if signals::received() > 0 {
            events::emit("tw_stops_in_pause", true, &[]);
            status!("stopped");
            return Ok(ExitCode::SUCCESS);
        }
        run += 1;
        let (mut live, start) = server.start(run, &log_path, timeline.as_mut())?;
        let log_from = start.log_from;
        let end = server.watch(
            &mut live,
            timeline.as_mut(),
            run,
            start,
            &log_path,
            footprints.as_mut(),
        )?;
        // After a rewind the server that ended is not the one that started.
        let pid = live.pid();
        let (status, ended) = match &end {
            RunEnd::Stopped { status, .. } => (status, "stopped by tw"),
            RunEnd::OverMemory { status, .. } => (status, "stopped over the memory ceiling"),
            RunEnd::Exited { status, .. } => (
                status,
                match classify(status.code()) {
                    ServerExit::Shutdown => "shut down",
                    ServerExit::Reboot => "rebooted",
                    ServerExit::Crash => "crashed",
                },
            ),
        };
        let crashed = match &end {
            RunEnd::Exited { status, .. } => classify(status.code()) == ServerExit::Crash,
            // SIGKILL here is tw's: a second Ctrl-C.
            RunEnd::Stopped { status, deadline } => {
                !deadline
                    && classify(status.code()) == ServerExit::Crash
                    && status.signal() != Some(libc::SIGKILL)
            }
            RunEnd::OverMemory { .. } => false,
        };
        runs.push(RunRecord {
            run,
            pid,
            ended: format!("{ended} ({status})"),
            exited: status.code().is_some(),
            crashed,
        });
        let (exit, status) = match end {
            RunEnd::Stopped { status, deadline } => {
                // A reboot that raced the stop request saved everyone too.
                let clean = !deadline && classify(status.code()) != ServerExit::Crash;
                return Ok(if deadline {
                    status!(
                        "the server did not stop within {} s, so tw killed it: play since each \
                         character's last save is lost. See {}",
                        STOP_DEADLINE.as_secs(),
                        log_path.display()
                    );
                    ExitCode::FAILURE
                } else if clean {
                    status!("server stopped; characters are saved");
                    ExitCode::SUCCESS
                } else {
                    status!(
                        "server ended with {status} while stopping; see {}",
                        log_path.display()
                    );
                    ExitCode::FAILURE
                });
            }
            RunEnd::OverMemory { status, footprint } => {
                status!(
                    "server stopped ({status}) after going over the memory ceiling ({} used)",
                    memory::format_size(footprint)
                );
                (ServerExit::Crash, status)
            }
            RunEnd::Exited { status, ready } => {
                let exit = classify(status.code());
                match exit {
                    ServerExit::Shutdown if ready => {
                        status!("server shut down from inside the game (exit status 0)")
                    }
                    ServerExit::Shutdown => {
                        status!("server exited with status 0 before it was ready:");
                        print_tail(&log_path, log_from, 15);
                        return Ok(ExitCode::FAILURE);
                    }
                    ServerExit::Reboot => {
                        status!("server rebooted from inside the game; starting it again")
                    }
                    ServerExit::Crash => {
                        status!("server crashed ({status}); last lines of its log:");
                        print_tail(&log_path, log_from, 15);
                    }
                }
                (exit, status)
            }
        };
        match policy.on_exit(exit, Instant::now()) {
            Action::Stop => return Ok(ExitCode::SUCCESS),
            Action::Restart(delay) => {
                if exit == ServerExit::Crash {
                    status!("restarting in {} s", delay.as_secs());
                }
                events::emit(
                    "tw_restarts",
                    true,
                    &[
                        ("delay_ms", V::I(delay.as_millis() as i64)),
                        ("crash", V::B(exit == ServerExit::Crash)),
                    ],
                );
                if !sleep_unless_signalled(delay) {
                    events::emit("tw_stops_in_pause", true, &[]);
                    status!("stopped");
                    return Ok(ExitCode::SUCCESS);
                }
            }
            Action::GiveUp => {
                events::emit(
                    "tw_gives_up",
                    true,
                    &[("crashes", V::I(MAX_CRASHES as i64))],
                );
                status!(
                    "giving up: {MAX_CRASHES} crashes within {} minutes (last: {status}). Full log: {}",
                    CRASH_WINDOW.as_secs() / 60,
                    log_path.display()
                );
                return Ok(ExitCode::FAILURE);
            }
        }
    }
}

struct Start {
    log_from: u64,
    recording: Option<Recording>,
    origin: Option<PathBuf>,
    failed: Option<Error>,
}

impl Start {
    /// This also runs when a game writes its marker just before exiting.
    fn ready(&mut self, log: &mut Option<LogScan>) -> bool {
        if self.failed.is_some() || !log.as_mut().is_some_and(|scan| scan.saw(READY_MARKER)) {
            return false;
        }
        if let Some(origin) = &self.origin
            && !origin.is_dir()
        {
            let why = Error::msg("the game did not prepare a copy for rewinding");
            status!("{why}");
            self.failed = Some(why);
            return false;
        }
        if let Some(recording) = &self.recording
            && let Err(why) = recording.confirm()
        {
            status!("{why}");
            self.failed = Some(why);
            return false;
        }
        true
    }
}

impl Server {
    /// Start the server with its output appended to the log; returns where this run's
    /// output begins in the log.
    fn start(
        &self,
        run: u32,
        log_path: &Path,
        timeline: Option<&mut Timeline>,
    ) -> Result<(Process, Start)> {
        // `prepare` recovered saves before the first run; a restart follows a crash
        // or a kill, which may have stopped a save halfway.
        if run > 1 {
            report_recovery(&runtime::recover_saves(&self.rt.dir)?);
        }
        // A child need not understand interruption receipts. Under the
        // inherited lock, require a settled directory before taking a
        // recording or starting either server.
        machine::install::ready(&self.rt.lib).context("checking the library before startup")?;
        // The server's options that change what the game does. A recording keeps them, so
        // that its replay runs the same game; where the server listens and its directory do
        // not change the game.
        let options: Vec<&str> = ["-a"]
            .into_iter()
            .chain((!self.passwords).then_some("-n"))
            .collect();
        // After recovery: it copies lib/ as the run starts.
        let recording = match self.travel.record {
            true => Some(Recording::begin(
                &self.rt.dir,
                &self.rt.lib,
                &self.binary,
                &options,
            )?),
            false => None,
        };
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
            .context(format_args!("opening {}", log_path.display()))?;
        writeln!(
            log,
            "\n==== tw: server run {run}, started {} ====",
            timestamp()
        )?;
        let log_from = log.metadata()?.len();
        // sandbox-exec applies the profile and then execs the server in the same
        // process, so the pid below is the server's either way.
        let mut command = match &self.confinement {
            Some(c) => {
                // For reading only: the profile is passed inline, so the server cannot
                // loosen its next run by editing this copy.
                let _ = fs::write(
                    self.rt.logs.join("confinement.sb"),
                    format!(
                        ";; What the server may do (written by tw for reference; editing it changes nothing).\n{}",
                        c.profile()
                    ),
                );
                c.command()
            }
            None => Command::new(&self.binary),
        };
        command
            .args(&options)
            .arg("-b")
            .arg(self.bind.to_string())
            .arg("-d")
            .arg(&self.rt.lib)
            .arg(self.port.to_string())
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            // The server opens stat.log before it changes into the -d directory.
            .current_dir(&self.rt.logs)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .process_group(0);
        self.lock.pass_to(&mut command);
        if let Some(recording) = &recording {
            recording.attach(&mut command);
        }
        let mut origin = None;
        let mut timeline = timeline;
        if let Some(t) = timeline.as_deref_mut() {
            match Program::of(&self.binary) {
                Some(Program::Linked) => t.attach(&mut command, recording.clone())?,
                Some(Program::Host) => {
                    let history = if let Some(recording) = &recording {
                        History::Archive(recording.first())
                    } else {
                        let ceiling = self.max_memory.unwrap_or(DEFAULT_MIB << 20);
                        let bytes = usize::try_from(ceiling)
                            .ok()
                            .and_then(std::num::NonZeroUsize::new)
                            .ok_or_else(|| {
                                Error::msg("invalid memory allowance for time travel")
                            })?;
                        History::Memory(bytes)
                    };
                    t.attach_host(&mut command, &history)?;
                    origin = Some(Origin::first(&self.rt.dir));
                }
                None => return Err(Error::msg("the selected server cannot be rewound")),
            }
        }
        // Last, so that nothing but the exec can still fail.
        events::emit_from(
            &mut command,
            "server_starts",
            true,
            &[("run", V::I(run.into()))],
            "server",
        );
        let child = command
            .spawn()
            .context(format_args!("starting {}", self.binary.display()))?;
        if let Some(t) = timeline {
            t.spawned();
        }
        if run == 1 {
            status!("starting the server (log: {})", log_path.display());
        } else {
            status!("starting the server (run {run})");
        }
        Ok((
            Process::started(child),
            Start {
                log_from,
                recording,
                origin,
                failed: None,
            },
        ))
    }

    fn watch(
        &self,
        live: &mut Process,
        mut timeline: Option<&mut Timeline>,
        run: u32,
        mut start: Start,
        log_path: &Path,
        mut footprints: Option<&mut FootprintLog>,
    ) -> Result<RunEnd> {
        let mut log = LogScan::open(log_path, start.log_from);
        let mut ready = false;
        // Signal count when we last acted on one: the first sends SIGTERM, later ones SIGKILL.
        let mut acted_on: Option<usize> = None;
        // When the first stop signal arrived, and whether the deadline then killed it.
        let mut stop_asked: Option<Instant> = None;
        let mut deadline_killed = false;
        // Footprint and time when the server was found over the ceiling.
        let mut over: Option<(u64, Instant)> = None;
        let mut memory_killed = false;
        let started = Instant::now();
        // Not at once: until sandbox-exec has exec'd the server, the pid is sandbox-exec.
        let (mut next_check, mut next_log) = (started + MEMORY_CHECK, started + MEMORY_CHECK);
        if let Some(f) = footprints.as_deref_mut() {
            f.restart_clock();
        }
        // A rewind changes the live process within the group we started.
        let group = live.pid();
        let mut known_pid = group;
        loop {
            if let Some(status) = live.try_wait().context("waiting for the server")? {
                // It may have logged the marker just before exiting.
                // Inspect the initial copy before clearing this timeline.
                if !ready && start.ready(&mut log) {
                    ready = true;
                    events::emit("server_ready", true, &[("server", V::I(live.pid().into()))]);
                }
                // Before anything restarts: frozen copies hold the ports and the lock.
                if let Some(t) = timeline.as_deref_mut() {
                    t.end(live, group)?;
                }
                let how = match (status.code(), status.signal()) {
                    (Some(code), _) => ("exit", code),
                    (None, signal) => ("signal", signal.unwrap_or(0)),
                };
                events::emit(
                    "tw_reaps",
                    true,
                    &[
                        ("run", V::I(run.into())),
                        ("server", V::I(live.pid().into())),
                        (how.0, V::I(how.1.into())),
                    ],
                );
                if let Some(why) = start.failed {
                    return Err(why);
                }
                return Ok(match (acted_on, over) {
                    (Some(_), _) => RunEnd::Stopped {
                        status,
                        deadline: deadline_killed,
                    },
                    (None, Some((footprint, _))) => RunEnd::OverMemory { status, footprint },
                    (None, None) => RunEnd::Exited { status, ready },
                });
            }
            // Copies, `tw rewind` and `tw timeline`, while nothing is being stopped.
            if let Some(t) = timeline.as_deref_mut()
                && acted_on.is_none()
                && over.is_none()
            {
                t.tick(live);
            }
            // A rewind makes another process the live server.
            let pid = live.pid();
            if pid != known_pid {
                known_pid = pid;
                let _ = self.lock.record(Some(pid));
            }
            let received = signals::received();
            // The same shutdown path also handles an unconfirmed recording.
            // Never drop a live child because a file was absent or unreadable.
            if received > acted_on.unwrap_or(0)
                || (start.failed.is_some() && acted_on.is_none() && over.is_none())
            {
                if acted_on.is_none() {
                    // No more ticks: the server must not wait for an answer while it stops.
                    if let Some(t) = timeline.as_deref_mut() {
                        t.stop();
                    }
                    live.signal(libc::SIGTERM);
                    events::emit("tw_sends_term", true, &[("server", V::I(pid.into()))]);
                    stop_asked = Some(Instant::now());
                    status!(
                        "stopping the server; it saves every character first (Ctrl-C again to kill it \
                         now; it is killed anyway if it has not stopped in {} s)",
                        STOP_DEADLINE.as_secs()
                    );
                } else {
                    live.signal(libc::SIGKILL);
                    events::emit("tw_sends_kill", true, &[("server", V::I(pid.into()))]);
                    status!("killing the server; play since each character's last save is lost");
                }
                acted_on = Some(received);
            }

            let now = Instant::now();
            if let Some(asked) = stop_asked
                && !deadline_killed
                && now.duration_since(asked) >= STOP_DEADLINE
            {
                let message = format!(
                    "server still running {} s after it was asked to stop; killing it (SIGKILL)",
                    STOP_DEADLINE.as_secs()
                );
                note_in_log(log_path, &message);
                status!("{message}");
                live.signal(libc::SIGKILL);
                events::emit(
                    "deadline",
                    true,
                    &[("server", V::I(pid.into())), ("reason", V::S("stop"))],
                );
                deadline_killed = true;
            }
            if now >= next_check {
                next_check = now + MEMORY_CHECK;
                // The frozen copies count too: their memory is not shared with the server.
                let copies = timeline.as_deref().map_or(0, Timeline::footprint);
                let footprint = memory::footprint(pid).map(|bytes| bytes + copies);
                if let (Some(bytes), true) = (footprint, now >= next_log) {
                    next_log = now + FOOTPRINT_LOG_EVERY;
                    if let Some(f) = footprints.as_deref_mut() {
                        f.record(run, bytes);
                    }
                }
                if let (Some(limit), Some(bytes), Some(t)) =
                    (self.max_memory, footprint, timeline.as_deref_mut())
                    && bytes <= limit
                {
                    t.room_again();
                }
                let shed = |timeline: &mut Option<&mut Timeline>| {
                    timeline.as_deref_mut().is_some_and(Timeline::shed)
                };
                match (self.max_memory, footprint, over) {
                    // Over, with a frozen copy to let go: the next check sees if that was enough.
                    (Some(limit), Some(bytes), None)
                        if bytes > limit && acted_on.is_none() && shed(&mut timeline) =>
                    {
                        status!(
                            "{} used, over the memory ceiling of {}: released rewind state",
                            memory::format_size(bytes),
                            memory::format_size(limit)
                        );
                    }
                    (Some(limit), Some(bytes), None) if bytes > limit && acted_on.is_none() => {
                        let message = format!(
                            "server uses {}, over the memory ceiling of {}; stopping it with SIGTERM so it saves every character",
                            memory::format_size(bytes),
                            memory::format_size(limit)
                        );
                        note_in_log(log_path, &message);
                        status!("{message}");
                        if let Some(f) = footprints.as_deref_mut() {
                            f.record(run, bytes);
                        }
                        if let Some(t) = timeline.as_deref_mut() {
                            t.stop();
                        }
                        live.signal(libc::SIGTERM);
                        events::emit(
                            "over_limit",
                            true,
                            &[
                                ("server", V::I(pid.into())),
                                ("footprint", V::I(bytes as i64)),
                                ("limit", V::I(limit as i64)),
                            ],
                        );
                        over = Some((bytes, now));
                    }
                    (_, _, Some((_, since)))
                        if !memory_killed && now.duration_since(since) >= MEMORY_GRACE =>
                    {
                        let message = format!(
                            "server still running {} s after SIGTERM; killing it (SIGKILL)",
                            MEMORY_GRACE.as_secs()
                        );
                        note_in_log(log_path, &message);
                        status!("{message}");
                        live.signal(libc::SIGKILL);
                        events::emit(
                            "deadline",
                            true,
                            &[("server", V::I(pid.into())), ("reason", V::S("limit"))],
                        );
                        memory_killed = true;
                    }
                    _ => {}
                }
            }

            if !ready && start.ready(&mut log) {
                ready = true;
                events::emit("server_ready", true, &[("server", V::I(pid.into()))]);
                // Not announced once a stop is under way.
                if acted_on.is_none() {
                    status!(
                        "server is ready on {}:{}. In another terminal: {}",
                        self.bind,
                        self.port,
                        connect_hint(self.bind, self.port)
                    );
                    status!("Ctrl-C here stops the server and saves characters.");
                }
            }
            thread::sleep(POLL);
        }
    }
}

/// Add a line to the server log, so that the reason for a stop sits beside the
/// server's own messages.
fn note_in_log(log_path: &Path, message: &str) {
    if let Ok(mut log) = OpenOptions::new().append(true).open(log_path) {
        let _ = writeln!(log, "{} :: tw: {message}", timestamp());
    }
}

/// Watches a growing log file for a marker, including one split across reads.
struct LogScan {
    file: File,
    carry: Vec<u8>,
}

impl LogScan {
    fn open(path: &Path, from: u64) -> Option<LogScan> {
        let mut file = File::open(path).ok()?;
        file.seek(SeekFrom::Start(from)).ok()?;
        Some(LogScan {
            file,
            carry: Vec::new(),
        })
    }

    fn saw(&mut self, marker: &[u8]) -> bool {
        let mut buf = std::mem::take(&mut self.carry);
        if self.file.read_to_end(&mut buf).is_err() {
            return false;
        }
        if buf.windows(marker.len()).any(|w| w == marker) {
            return true;
        }
        let keep_from = buf.len().saturating_sub(marker.len() - 1);
        self.carry = buf.split_off(keep_from);
        false
    }
}

/// How to connect, phrased for however this binary was started.
fn connect_hint(bind: Ipv4Addr, port: u16) -> String {
    let via_cargo =
        env::current_exe().is_ok_and(|exe| exe.components().any(|c| c.as_os_str() == "target"));
    let mut hint = String::from(if via_cargo {
        "cargo run -- connect"
    } else {
        "tw connect"
    });
    if !bind.is_loopback() && !bind.is_unspecified() {
        hint += &format!(" --host {bind}");
    }
    if port != DEFAULT_PORT {
        hint += &format!(" --port {port}");
    }
    hint
}

/// Sleep, but return `false` early if a stop signal arrives.
fn sleep_unless_signalled(delay: Duration) -> bool {
    let until = Instant::now() + delay;
    while Instant::now() < until {
        if signals::received() > 0 {
            return false;
        }
        thread::sleep(POLL);
    }
    signals::received() == 0
}

/// Print the last `lines` lines of the log written since `from`.
fn print_tail(path: &Path, from: u64, lines: usize) {
    let read = || -> io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(from.max(len.saturating_sub(64 * 1024))))?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)?;
        Ok(buf)
    };
    let Ok(buf) = read() else { return };
    let text = String::from_utf8_lossy(&buf);
    let all: Vec<&str> = text.lines().collect();
    for line in &all[all.len().saturating_sub(lines)..] {
        crate::write_line(io::stderr(), format_args!("  | {line}"));
    }
}

fn timestamp() -> String {
    let mut buf = [0u8; 32];
    // SAFETY: tm is plain data filled by localtime_r; strftime writes at most buf.len()
    // bytes and returns how many it wrote.
    let n = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        libc::strftime(
            buf.as_mut_ptr().cast(),
            buf.len(),
            c"%Y-%m-%d %H:%M:%S".as_ptr(),
            &tm,
        )
    };
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn a_child_never_inherits_a_pending_transfer() {
        let scratch = TempDir::new("admission");
        let dir = scratch.path();
        let lock = DirLock::acquire(dir).unwrap();
        let lib = dir.join("lib");
        fs::create_dir(&lib).unwrap();
        let rt = runtime::prepare(&lib, dir, runtime::Use::Serve).unwrap();
        let server = Server {
            binary: dir.join("absent"),
            rt,
            bind: Ipv4Addr::LOCALHOST,
            port: 0,
            lock,
            confinement: None,
            passwords: true,
            max_memory: None,
            env: Vec::new(),
            travel: Travel::default(),
        };
        // Put a receipt back after preparation without releasing the lock.
        // Reaching the log or attempting to run even the absent executable
        // is already too late.
        let log = dir.join("attempted");
        for (name, reason) in [
            (
                "players.d/.giving-kept-save-ann-ben",
                "a delivery needs recovery before startup",
            ),
            (
                "players.d/.giving-owed-empty-ann",
                "a delivery needs recovery before startup",
            ),
            (
                "players.d/.receiving-ann",
                "a collection needs recovery before startup",
            ),
            ("players.d/.deleting", "unexpected delivery receipt"),
            ("corpsedata.leaving", "unexpected delivery receipt"),
            (".name-change", "unexpected files during a name change"),
        ] {
            let file = lib.join(name);
            fs::write(&file, b"").unwrap();
            let Err(why) = server.start(1, &log, None) else {
                panic!("started with {name}")
            };
            assert_eq!(
                why.to_string(),
                format!("checking the library before startup: {reason}"),
                "{name}"
            );
            assert_eq!(fs::read(&file).unwrap(), b"");
            assert!(!log.try_exists().unwrap());
            fs::remove_file(file).unwrap();
        }
    }

    #[test]
    fn exit_codes_follow_autorun() {
        assert_eq!(classify(Some(0)), ServerExit::Shutdown);
        assert_eq!(classify(Some(52)), ServerExit::Reboot);
        assert_eq!(classify(Some(1)), ServerExit::Crash);
        assert_eq!(classify(None), ServerExit::Crash);
    }

    #[test]
    fn gives_up_after_rapid_crashes_only() {
        let start = Instant::now();
        let at = |secs| start + Duration::from_secs(secs);
        let mut policy = RestartPolicy::new(Duration::from_secs(600), 3);
        assert_eq!(
            policy.on_exit(ServerExit::Crash, at(0)),
            Action::Restart(CRASH_DELAY)
        );
        assert_eq!(
            policy.on_exit(ServerExit::Crash, at(10)),
            Action::Restart(CRASH_DELAY)
        );
        // Reboots and shutdowns neither count as crashes nor reset the count.
        assert_eq!(
            policy.on_exit(ServerExit::Reboot, at(20)),
            Action::Restart(REBOOT_DELAY)
        );
        assert_eq!(policy.on_exit(ServerExit::Crash, at(30)), Action::GiveUp);

        // Crashes spread out more than the window apart never add up.
        let mut policy = RestartPolicy::new(Duration::from_secs(600), 3);
        for i in 0..10 {
            assert_eq!(
                policy.on_exit(ServerExit::Crash, at(i * 301)),
                Action::Restart(CRASH_DELAY),
                "crash {i}"
            );
        }
        assert_eq!(policy.on_exit(ServerExit::Shutdown, at(5000)), Action::Stop);
    }

    #[test]
    fn ready_marker_found_across_reads() {
        let tmp = TempDir::new("logscan");
        let path = tmp.path().join("server.log");
        fs::write(&path, "LOG: Entering game loop. (previous run)\n").unwrap();
        let from = fs::metadata(&path).unwrap().len();
        let mut scan = LogScan::open(&path, from).unwrap();
        assert!(!scan.saw(READY_MARKER), "marker from an earlier run counts");

        let mut log = OpenOptions::new().append(true).open(&path).unwrap();
        write!(log, "LOG: Booting zones.\nLOG: Entering ga").unwrap();
        assert!(!scan.saw(READY_MARKER));
        writeln!(log, "me loop.").unwrap();
        assert!(scan.saw(READY_MARKER));
    }
}
