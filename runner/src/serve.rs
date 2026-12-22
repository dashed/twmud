//! `tw serve`: build the server, prepare the runtime directory, then run the server
//! and restart it the way src/autorun did:
//!
//! - exit 0: the game was shut down (or refused to start); stop.
//! - exit 52: a reboot from inside the game; start it again.
//! - anything else, including death by signal: a crash; start it again after a
//!   pause, unless it has crashed [`MAX_CRASHES`] times within [`CRASH_WINDOW`].
//!
//! The server runs in its own process group so the terminal's Ctrl-C reaches only
//! `tw`, which then sends SIGTERM and waits: the server saves every connected
//! character before it exits. A second Ctrl-C kills it outright.

use std::collections::VecDeque;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{Context, Error, Result};
use crate::runtime::{self, Runtime};
use crate::{repo, signals};

/// The server logs this once it has loaded the world and accepts players.
const READY_MARKER: &[u8] = b"Entering game loop";
const REBOOT_EXIT_CODE: i32 = 52;
const REBOOT_DELAY: Duration = Duration::from_secs(1);
const CRASH_DELAY: Duration = Duration::from_secs(5);
const CRASH_WINDOW: Duration = Duration::from_secs(10 * 60);
const MAX_CRASHES: usize = 5;
const POLL: Duration = Duration::from_millis(100);
const DEFAULT_PORT: u16 = 6000;

/// A status line on stderr. Write errors are ignored rather than panicking as
/// `eprintln!` would, so a closed terminal cannot stop `tw` while it stops the server.
macro_rules! status {
    ($($arg:tt)*) => {{
        let _ = writeln!(io::stderr(), "tw: {}", format_args!($($arg)*));
    }};
}

pub fn run(port: u16, bind: Ipv4Addr, dir: Option<PathBuf>) -> Result<ExitCode> {
    let repo = repo::root()?;
    let dir = dir.unwrap_or_else(|| repo.join("run"));
    ensure_ports_free(bind, port)?;
    let logs = dir.join("logs");
    fs::create_dir_all(&logs).context(format_args!("creating {}", logs.display()))?;

    // TW_SERVER runs a given binary instead of building src/thievesworld (for tests).
    let server = match env::var_os("TW_SERVER") {
        Some(path) => {
            status!(
                "using {} from TW_SERVER instead of building",
                Path::new(&path).display()
            );
            PathBuf::from(path)
        }
        None => build(&repo, &logs)?,
    };
    let server =
        fs::canonicalize(&server).context(format_args!("server binary {}", server.display()))?;

    let rt = runtime::prepare(&repo.join("lib"), &dir)?;
    if rt.created {
        status!("copied the game data to {}", rt.lib.display());
    }
    status!(
        "characters are saved in {}",
        rt.lib.join("players.d").display()
    );
    if rt.stale_removed > 0 {
        status!(
            "removed {} half-written save file(s) left by a crash",
            rt.stale_removed
        );
    }
    if !bind.is_loopback() {
        status!("listening on {bind}: other machines that can reach this one can connect");
    }

    signals::install(&[signals::SIGINT, signals::SIGTERM, signals::SIGHUP])
        .context("installing signal handlers")?;
    Supervisor {
        log_path: rt.logs.join("server.log"),
        server,
        rt,
        bind,
        port,
    }
    .run()
}

/// Fail early with a clear message instead of letting the server retry bind(2)
/// for a minute and exit. Connecting also catches a server bound to 0.0.0.0,
/// which a test bind to 127.0.0.1 would not.
fn ensure_ports_free(bind: Ipv4Addr, port: u16) -> Result<()> {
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

fn build(repo: &Path, logs: &Path) -> Result<PathBuf> {
    let jobs = thread::available_parallelism().map_or(4, |n| n.get());
    let log_path = logs.join("build.log");
    let log = File::create(&log_path).context(format_args!("creating {}", log_path.display()))?;
    status!(
        "building the server: make -C src -j{jobs} thievesworld (output in {})",
        log_path.display()
    );
    let started = Instant::now();
    let result = Command::new("make")
        .arg("-C")
        .arg(repo.join("src"))
        .arg(format!("-j{jobs}"))
        .arg("thievesworld")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()
        .context("running make")?;
    if !result.success() {
        print_tail(&log_path, 0, 25);
        return Err(Error::msg(format!(
            "building the server failed ({result}); full output in {}",
            log_path.display()
        )));
    }
    status!("server is built ({:.1?})", started.elapsed());
    Ok(repo.join("src/thievesworld"))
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
    /// The server exited after we asked it to stop.
    Stopped(ExitStatus),
}

struct Supervisor {
    server: PathBuf,
    rt: Runtime,
    bind: Ipv4Addr,
    port: u16,
    log_path: PathBuf,
}

impl Supervisor {
    fn run(&self) -> Result<ExitCode> {
        let mut policy = RestartPolicy::new(CRASH_WINDOW, MAX_CRASHES);
        let mut run = 0;
        loop {
            if signals::received() > 0 {
                status!("stopped");
                return Ok(ExitCode::SUCCESS);
            }
            run += 1;
            let (mut child, log_from) = self.start(run)?;
            match self.watch(&mut child, log_from)? {
                RunEnd::Stopped(status) => {
                    // A reboot that raced the stop request saved everyone too.
                    let clean = classify(status.code()) != ServerExit::Crash;
                    return Ok(if clean {
                        status!("server stopped; characters are saved");
                        ExitCode::SUCCESS
                    } else {
                        status!(
                            "server ended with {status} while stopping; see {}",
                            self.log_path.display()
                        );
                        ExitCode::FAILURE
                    });
                }
                RunEnd::Exited { status, ready } => {
                    match policy.on_exit(classify(status.code()), Instant::now()) {
                        Action::Stop if ready => {
                            status!("server shut down from inside the game (exit status 0)");
                            return Ok(ExitCode::SUCCESS);
                        }
                        Action::Stop => {
                            status!("server exited with status 0 before it was ready:");
                            print_tail(&self.log_path, log_from, 15);
                            return Ok(ExitCode::FAILURE);
                        }
                        Action::Restart(delay) => {
                            if classify(status.code()) == ServerExit::Reboot {
                                status!("server rebooted from inside the game; starting it again");
                            } else {
                                status!("server crashed ({status}); last lines of its log:");
                                print_tail(&self.log_path, log_from, 15);
                                status!("restarting in {} s", delay.as_secs());
                            }
                            if !sleep_unless_signalled(delay) {
                                status!("stopped");
                                return Ok(ExitCode::SUCCESS);
                            }
                        }
                        Action::GiveUp => {
                            status!("server crashed ({status}); last lines of its log:");
                            print_tail(&self.log_path, log_from, 15);
                            status!(
                                "giving up: {MAX_CRASHES} crashes within {} minutes. Full log: {}",
                                CRASH_WINDOW.as_secs() / 60,
                                self.log_path.display()
                            );
                            return Ok(ExitCode::FAILURE);
                        }
                    }
                }
            }
        }
    }

    /// Start the server with its output appended to the log; returns where this run's
    /// output begins in the log.
    fn start(&self, run: u32) -> Result<(Child, u64)> {
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)
            .context(format_args!("opening {}", self.log_path.display()))?;
        writeln!(
            log,
            "\n==== tw: server run {run}, started {} ====",
            timestamp()
        )?;
        let log_from = log.metadata()?.len();
        let child = Command::new(&self.server)
            .arg("-a")
            .arg("-b")
            .arg(self.bind.to_string())
            .arg("-d")
            .arg(&self.rt.lib)
            .arg(self.port.to_string())
            // The server opens stat.log before it changes into the -d directory.
            .current_dir(&self.rt.logs)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .process_group(0)
            .spawn()
            .context(format_args!("starting {}", self.server.display()))?;
        if run == 1 {
            status!("starting the server (log: {})", self.log_path.display());
        } else {
            status!("starting the server (run {run})");
        }
        Ok((child, log_from))
    }

    fn watch(&self, child: &mut Child, log_from: u64) -> Result<RunEnd> {
        let mut log = LogScan::open(&self.log_path, log_from);
        let mut ready = false;
        // Signal count when we last acted on one: the first sends SIGTERM, later ones SIGKILL.
        let mut acted_on: Option<usize> = None;
        loop {
            if let Some(status) = child.try_wait().context("waiting for the server")? {
                return Ok(match acted_on {
                    Some(_) => RunEnd::Stopped(status),
                    None => RunEnd::Exited { status, ready },
                });
            }
            let received = signals::received();
            if received > acted_on.unwrap_or(0) {
                // The child has not been reaped (try_wait said it is running), so its
                // pid cannot have been reused.
                let pid = child.id() as libc::pid_t;
                if acted_on.is_none() {
                    // SAFETY: kill(2) on our own unreaped child.
                    unsafe { libc::kill(pid, libc::SIGTERM) };
                    status!(
                        "stopping the server; it saves every character first (Ctrl-C again to kill it now)"
                    );
                } else {
                    // SAFETY: as above.
                    unsafe { libc::kill(pid, libc::SIGKILL) };
                    status!("killing the server; play since each character's last save is lost");
                }
                acted_on = Some(received);
            }
            if !ready && log.as_mut().is_some_and(|l| l.saw(READY_MARKER)) {
                ready = true;
                status!(
                    "server is ready on {}:{}. In another terminal: {}",
                    self.bind,
                    self.port,
                    connect_hint(self.bind, self.port)
                );
                status!("Ctrl-C here stops the server and saves characters.");
            }
            thread::sleep(POLL);
        }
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
        let _ = writeln!(io::stderr(), "  | {line}");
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
