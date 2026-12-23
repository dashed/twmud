//! Recordings of the server's runs, and replaying one up to a chosen moment.
//!
//! A recording holds everything that reached the game from outside: the clock, connections
//! and what players typed (runner/native/timetravel.c describes the format). With the files
//! as they were at the start, and the same server binary, a replay does exactly what the
//! server did then, without players and without waiting: an hour takes seconds. So a crash
//! can be approached again and again, and a debugger attached just before it.
//!
//! `DIR/recordings/N/` holds run N: `1.rec`, a further part for each time the game was
//! rewound, and copies of `lib/` at the start and of the binary. These files contain
//! passwords as players typed them, so only their owner can read them.
//!
//! `TW_REPLAY_INSERT=LIBRARY` loads one more library into the replay, to look at something
//! that the recording does not have. With conformance/interpose/fileops.c, which logs what
//! the server does to a character's files, `spock trace` can check a recorded game against
//! spec/save.spock afterwards. The log has the pulse of each step, so `--at` goes to just
//! before the first one that the spec does not allow.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, DirBuilder, File};
use std::io::{self, IsTerminal, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::confine::{self, Confinement};
use crate::error::{Context, Error, Result};
use crate::signals;
use crate::telnet;
use crate::timeline::{Process, format_ago, needs_macos};

/// Runs to keep, the new one included.
const KEEP: usize = 5;
const MAGIC: &[u8] = b"TWREC1\n";

// ---- Making a recording -------------------------------------------------------------------

/// The recording of one run of the server.
#[derive(Clone)]
pub struct Recording {
    dir: PathBuf,
}

impl Recording {
    /// Prepare to record the server that is about to start in `dir` with the files in `lib`.
    /// Older recordings are deleted, except for the last few.
    pub fn begin(dir: &Path, lib: &Path, binary: &Path) -> Result<Recording> {
        needs_macos()?;
        let all = dir.join("recordings");
        private_dir(&all)?;
        let mut runs = runs(&all);
        let run = runs.last().map_or(1, |last| last + 1);
        while runs.len() >= KEEP {
            let oldest = all.join(runs.remove(0).to_string());
            fs::remove_dir_all(&oldest).context(format_args!("deleting {}", oldest.display()))?;
        }
        let dir = all.join(run.to_string());
        private_dir(&dir)?;
        clone_tree(lib, &dir.join("lib"))?;
        let beside = binary.parent().unwrap_or(Path::new("."));
        for (from, to) in [
            (binary.to_owned(), "server"),
            (beside.join(LIBRARY), LIBRARY),
        ] {
            fs::copy(&from, dir.join(to)).context(format_args!("copying {}", from.display()))?;
        }
        Ok(Recording { dir })
    }

    /// Make the server that `command` starts record itself.
    pub fn attach(&self, command: &mut Command) {
        command.env("TW_RECORD", self.dir.join("1.rec"));
    }

    /// Where the server goes on recording after it has been rewound.
    pub fn next_part(&self) -> PathBuf {
        (2..)
            .map(|n| self.dir.join(format!("{n}.rec")))
            .find(|part| !part.exists())
            .expect("an unused number")
    }
}

/// The library's file name, beside the server binary.
pub const LIBRARY: &str = "libtwtime.dylib";

pub(crate) fn private_dir(dir: &Path) -> Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .context(format_args!("creating {}", dir.display()))
}

/// Copy a directory in one call. The files share their blocks until one of them changes.
#[cfg(target_os = "macos")]
fn clone_tree(from: &Path, to: &Path) -> Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let name =
        |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let (source, target) = (name(from)?, name(to)?);
    // SAFETY: both are valid C strings for the length of the call.
    match unsafe { libc::clonefile(source.as_ptr(), target.as_ptr(), 0) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()).context(format_args!(
            "copying {} to {}",
            from.display(),
            to.display()
        )),
    }
}

#[cfg(not(target_os = "macos"))]
fn clone_tree(_from: &Path, _to: &Path) -> Result<()> {
    needs_macos()
}

/// The numbered entries of `dir`, in order.
fn runs(dir: &Path) -> Vec<u32> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut runs: Vec<u32> = entries
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect();
    runs.sort_unstable();
    runs
}

// ---- Reading one --------------------------------------------------------------------------

/// What a recording says about time: the clock (in microseconds) at the start, and after
/// each pulse.
#[derive(Debug, PartialEq)]
struct Session {
    clock: Vec<u64>,
    connections: usize,
}

impl Session {
    fn pulses(&self) -> u64 {
        self.clock.len() as u64 - 1
    }

    fn length(&self) -> Duration {
        self.since(0)
    }

    /// From pulse `n` to the end.
    fn since(&self, n: u64) -> Duration {
        let last = self.clock[self.clock.len() - 1];
        Duration::from_micros(last - self.clock[n.min(self.pulses()) as usize])
    }

    /// The last pulse that is at least `before` the end.
    fn before_end(&self, before: Duration) -> u64 {
        (0..=self.pulses())
            .rev()
            .find(|&n| self.since(n) >= before)
            .unwrap_or(0)
    }
}

/// Reads LEB128 numbers and bytes. `None` at the end, which may cut an entry short.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (now, later) = self.0.split_at_checked(n)?;
        self.0 = later;
        Some(now)
    }

    fn number(&mut self) -> Option<u64> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.bytes(1)?[0];
            n |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(n);
            }
        }
        None
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let n = self.number()?;
        self.bytes(usize::try_from(n).ok()?)
    }
}

struct Header<'a> {
    clock: u64,
    /// The part that this one continues, and how much of it: empty for the first part.
    parent: &'a [u8],
    parent_length: u64,
    entries: &'a [u8],
}

fn header(bytes: &[u8]) -> Option<Header<'_>> {
    let mut reader = Reader(bytes.strip_prefix(MAGIC)?);
    Some(Header {
        clock: reader.number()?,
        parent: reader.text()?,
        parent_length: reader.number()?,
        entries: reader.0,
    })
}

/// The whole recording that ends with `part`: the parts that it continues, up to where it
/// left each of them, and then its own entries.
fn join(part: &Path) -> Result<Vec<u8>> {
    let not_ours = || Error::msg(format!("{} is not a recording", part.display()));
    let bytes = fs::read(part).context(format_args!("reading {}", part.display()))?;
    let own = header(&bytes).ok_or_else(not_ours)?;
    if own.parent.is_empty() {
        return Ok(bytes);
    }
    let name = PathBuf::from(String::from_utf8_lossy(own.parent).into_owned());
    let parent = part.with_file_name(name.file_name().ok_or_else(not_ours)?);
    if parent == part {
        return Err(not_ours());
    }
    let parent_bytes = fs::read(&parent).context(format_args!("reading {}", parent.display()))?;
    let unused = (parent_bytes.len() as u64)
        .checked_sub(own.parent_length)
        .ok_or_else(not_ours)?;
    let mut whole = join(&parent)?;
    whole.truncate(whole.len() - unused as usize);
    whole.extend_from_slice(own.entries);
    Ok(whole)
}

/// Where a recording's pulses are in time. A server that was killed may have left half an
/// entry at the end.
fn read(whole: &[u8]) -> Option<Session> {
    let header = header(whole)?;
    let mut session = Session {
        clock: vec![header.clock],
        connections: 0,
    };
    let mut reader = Reader(header.entries);
    let mut entry = || -> Option<(u8, u64)> {
        let tag = reader.bytes(1)?[0];
        let mut value = 0;
        match tag {
            b'p' => {}
            b'P' => {
                for _ in 0..3 {
                    reader.text()?;
                }
            }
            b'T' | b'S' | b'W' | b'X' | b'E' | b'H' => value = reader.number()?,
            b'A' => {
                reader.number()?;
                reader.bytes(16)?;
            }
            b'R' => {
                reader.number()?;
                reader.text()?;
            }
            b'N' => {
                reader.bytes(16)?;
            }
            b'G' => {
                reader.text()?;
            }
            _ => return None,
        }
        Some((tag, value))
    };
    while let Some((tag, value)) = entry() {
        match tag {
            b'T' => session
                .clock
                .push(session.clock[session.clock.len() - 1] + value),
            b'A' => session.connections += 1,
            _ => {}
        }
    }
    Some(session)
}

// ---- Replaying ----------------------------------------------------------------------------

/// Where to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Nowhere: go on to the end, or to the crash.
    End,
    /// This long before the end.
    Before(Duration),
    /// Before this pulse.
    Pulse(u64),
}

#[derive(Debug)]
enum Outcome {
    /// Stopped before this pulse. The process waits, stopped, for a debugger.
    Stopped(u64),
    /// Every entry was used.
    End,
    /// The game did something else than in the recording.
    Diverged(String),
    /// It ended by itself, as it may have done in the recording.
    Ended(ExitStatus),
}

struct Replay {
    server: Child,
    /// While a debugger is attached, the server is the debugger's child and not ours, and
    /// only this can tell whether it has ended.
    process: Process,
    from_server: UnixStream,
}

impl Replay {
    /// Start replaying `whole` in `scratch`, with the files and server of the run in `run`.
    /// The server sends what it sends to players to `watch`, if there is one.
    fn start(
        run: &Path,
        whole: &[u8],
        scratch: &Path,
        stop: Option<u64>,
        watch: Option<&UnixStream>,
    ) -> Result<Replay> {
        if scratch.exists() {
            fs::remove_dir_all(scratch).context(format_args!("clearing {}", scratch.display()))?;
        }
        private_dir(scratch)?;
        let (lib, logs) = (scratch.join("lib"), scratch.join("logs"));
        clone_tree(&run.join("lib"), &lib)?;
        private_dir(&logs)?;
        let session = scratch.join("session.rec");
        fs::write(&session, whole).context(format_args!("writing {}", session.display()))?;
        let log = File::create(logs.join("server.log"))?;

        let binary = run.join("server");
        let insert = std::env::var_os("TW_REPLAY_INSERT");
        let mut command = if let Some(library) = &insert {
            // sandbox-exec would drop this variable.
            status!("the replay runs unconfined, because of TW_REPLAY_INSERT");
            let mut command = Command::new(&binary);
            command.env("DYLD_INSERT_LIBRARIES", library);
            command
        } else if confine::available() {
            // No port is ever opened: a replay has no players.
            let mut confinement = Confinement::new(scratch, &binary, true, 1);
            confinement.extra_read.push(run.to_owned()); // the library beside the server
            confinement.command()
        } else {
            Command::new(&binary)
        };
        let (ours, theirs) = UnixStream::pair()?;
        // Here: macOS refuses it once the other end has closed.
        ours.set_read_timeout(Some(Duration::from_millis(50)))?;
        let fd = theirs.as_raw_fd();
        let watch = watch.map_or(-1, AsRawFd::as_raw_fd);
        if watch >= 0 {
            command.env("TW_WATCH", watch.to_string());
        }
        // SAFETY: runs between fork and exec, and calls only fcntl(2).
        unsafe {
            command.pre_exec(move || {
                for fd in [fd, watch].into_iter().filter(|fd| *fd >= 0) {
                    if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        command
            .args(["-a", "-b", "127.0.0.1", "-d"])
            .arg(&lib)
            .arg("6000") // only printed
            .env("TW_REPLAY", &session)
            .env("TW_TIMELINE", fd.to_string())
            .current_dir(&logs)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .process_group(0);
        if let Some(pulse) = stop {
            command.env("TW_STOP_AT", pulse.to_string());
        }
        let server = command
            .spawn()
            .context(format_args!("starting {}", binary.display()))?;
        let process = Process::watch(server.id()).context("watching the server")?;
        Ok(Replay {
            server,
            process,
            from_server: ours,
        })
    }

    /// Wait until it stops, one way or another.
    fn wait(&mut self) -> Result<Outcome> {
        let mut said = String::new();
        loop {
            let mut buffer = [0u8; 512];
            match self.from_server.read(&mut buffer) {
                Ok(n) if n > 0 => said += &String::from_utf8_lossy(&buffer[..n]),
                _ => {}
            }
            if let Some(line) = said.strip_suffix('\n') {
                let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
                return Ok(match word {
                    "stopped" => Outcome::Stopped(rest.trim().parse().unwrap_or(0)),
                    "end" => Outcome::End,
                    _ => Outcome::Diverged(format!("at pulse {}", rest.trim())),
                });
            }
            if let Some(status) = self.process.try_wait()? {
                return Ok(Outcome::Ended(status));
            }
            if signals::received() > 0 {
                return Err(Error::msg("interrupted"));
            }
        }
    }
}

impl Drop for Replay {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

/// `tw replay --list`.
pub fn list(dir: &Path) -> Result<ExitCode> {
    needs_macos()?;
    let all = dir.join("recordings");
    let runs = runs(&all);
    if runs.is_empty() {
        println!("no recordings in {}", all.display());
    }
    for run in runs {
        for part in parts(&all.join(run.to_string())) {
            let session = join(&part).map(|whole| read(&whole));
            let name = match part.file_stem().and_then(|s| s.to_str()) {
                Some("1") | None => format!("{run}"),
                Some(n) => format!("{run}.{n}"),
            };
            let mut line = format!("{name:>6}  ");
            let _ = match session {
                Ok(Some(s)) => write!(
                    line,
                    "{:>14}  {:>8} pulses  {} connections",
                    format_ago(s.length()),
                    s.pulses(),
                    s.connections
                ),
                _ => write!(line, "cannot be read"),
            };
            println!("{line}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The parts of a run: 1.rec, and one for each rewind.
fn parts(run: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(run).into_iter().flatten().flatten();
    let mut parts: Vec<(u32, PathBuf)> = entries
        .filter_map(|e| {
            let name = e.file_name();
            let n = name.to_str()?.strip_suffix(".rec")?.parse().ok()?;
            Some((n, e.path()))
        })
        .collect();
    parts.sort();
    parts.into_iter().map(|(_, path)| path).collect()
}

/// Find `RUN` or `RUN.PART`. Without either, the run is the last one and the part is the one
/// that the server wrote to last.
fn find(dir: &Path, which: Option<&str>) -> Result<(PathBuf, PathBuf)> {
    let all = dir.join("recordings");
    let (run, part) = match which {
        None => (None, None),
        Some(text) => {
            let (run, part) = match text.split_once('.') {
                Some((run, part)) => (run, Some(part)),
                None => (text, None),
            };
            let number = |t: &str| {
                t.parse::<u32>().map_err(|_| {
                    Error::msg(format!("{text:?} is not a recording such as 3 or 3.2"))
                })
            };
            (Some(number(run)?), part.map(number).transpose()?)
        }
    };
    let run = match run.or_else(|| runs(&all).last().copied()) {
        Some(run) => all.join(run.to_string()),
        None => return Err(Error::msg(format!("no recordings in {}", all.display()))),
    };
    let part = match part {
        Some(part) => Some(run.join(format!("{part}.rec"))),
        None => parts(&run)
            .into_iter()
            .max_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok()),
    };
    match part {
        Some(part) if part.exists() => Ok((run, part)),
        _ => Err(Error::msg(format!(
            "no such recording in {}",
            all.display()
        ))),
    }
}

/// `tw replay`: replay a recording made in `dir`, and stop it for a debugger at `stop`.
pub fn run(dir: &Path, which: Option<&str>, stop: Stop, debug: bool) -> Result<ExitCode> {
    needs_macos()?;
    signals::install(&[signals::SIGINT, signals::SIGTERM, signals::SIGHUP])
        .context("installing signal handlers")?;
    let (run, part) = find(dir, which)?;
    let whole = join(&part)?;
    let session =
        read(&whole).ok_or_else(|| Error::msg(format!("{} is not a recording", part.display())))?;
    let stop = pulse_of(&session, stop)?;
    status!(
        "replaying {} of play from {}",
        format_ago(session.length()),
        part.display()
    );
    let scratch = dir.join("replay");
    let started = Instant::now();
    let mut replay = Replay::start(&run, &whole, &scratch, stop, None)?;
    let outcome = replay.wait()?;
    let took = started.elapsed();
    let log = scratch.join("logs/server.log");
    match outcome {
        Outcome::Stopped(pulse) => {
            let pid = replay.server.id();
            status!(
                "stopped before pulse {pulse}, {} before the end of the recording ({took:.1?})",
                format_ago(session.since(pulse))
            );
            if debug {
                let status = Command::new("lldb")
                    .args(["-p", &pid.to_string()])
                    .status()
                    .context("starting lldb")?;
                return Ok(ExitCode::from(status.code().unwrap_or(1) as u8));
            }
            status!("the server waits as process {pid}: lldb -p {pid}");
            if io::stderr().is_terminal() {
                status!("Ctrl-C ends it");
            }
            while signals::received() == 0 && replay.process.try_wait()?.is_none() {
                thread::sleep(Duration::from_millis(100));
            }
            Ok(ExitCode::SUCCESS)
        }
        outcome => reported(outcome, took, &log, which),
    }
}

/// The pulse that `stop` names, if any.
fn pulse_of(session: &Session, stop: Stop) -> Result<Option<u64>> {
    match stop {
        Stop::End => Ok(None),
        // Pulse 0 would mean not to stop.
        Stop::Before(before) => Ok(Some(session.before_end(before).max(1))),
        Stop::Pulse(pulse) if pulse > session.pulses() => Err(Error::msg(format!(
            "the recording ends at pulse {}",
            session.pulses()
        ))),
        Stop::Pulse(pulse) => Ok(Some(pulse.max(1))),
    }
}

/// Say how a replay that did not stop on the way ended.
fn reported(outcome: Outcome, took: Duration, log: &Path, which: Option<&str>) -> Result<ExitCode> {
    match outcome {
        Outcome::Stopped(_) | Outcome::End => {
            status!(
                "the replay reached the end of the recording ({took:.1?}); log: {}",
                log.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Diverged(how) => Err(Error::msg(format!(
            "the replay did something else than the recording {how}; log: {}",
            log.display()
        ))),
        Outcome::Ended(status) => {
            let clean =
                status.signal().is_none() && status.code().is_some_and(|c| c == 0 || c == 52);
            status!(
                "the server ended in the replay as well ({status}, {took:.1?}); log: {}",
                log.display()
            );
            if !clean {
                let which = which.map_or(String::new(), |which| format!(" {which}"));
                status!("to look at it just before that: tw replay{which} --back 1s --debug");
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

// ---- Watching a replay --------------------------------------------------------------------

/// `tw replay --watch`: whose screen, and how fast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watch {
    /// A connection: 1 is the first that the game took. Every connection if `None`.
    pub who: Option<u64>,
    /// How many times as fast as it was played.
    pub speed: f64,
}

/// `--speed`: how many times as fast, more than 0.
pub fn parse_speed(text: &str) -> std::result::Result<f64, String> {
    match text.parse::<f64>() {
        Ok(times) if times.is_finite() && times > 0.0 => Ok(times),
        _ => Err(format!("{text:?} is not a speed such as 4 or 0.5")),
    }
}

/// `tw replay --watch`: replay a recording made in `dir`, and show what the game sent to its
/// players as they saw it, from `from` on, at the speed it was played or `speed` times that.
/// Nothing that they typed is shown, apart from what the game itself sent back.
pub fn watch(dir: &Path, which: Option<&str>, from: Stop, how: Watch) -> Result<ExitCode> {
    needs_macos()?;
    signals::install(&[signals::SIGINT, signals::SIGTERM, signals::SIGHUP])
        .context("installing signal handlers")?;
    let (run, part) = find(dir, which)?;
    let whole = join(&part)?;
    let session =
        read(&whole).ok_or_else(|| Error::msg(format!("{} is not a recording", part.display())))?;
    let from = pulse_of(&session, from)?.unwrap_or(0);
    let whom = how
        .who
        .map_or("every connection".into(), |n| format!("connection {n}"));
    status!(
        "watching {whom} in {}, from pulse {from} ({} before the end), {}x as fast as it was \
         played; Ctrl-C ends it",
        part.display(),
        format_ago(session.since(from)),
        how.speed
    );
    let (ours, theirs) = UnixStream::pair()?;
    ours.set_read_timeout(Some(Duration::from_millis(100)))?;
    let scratch = dir.join("replay");
    let started = Instant::now();
    let mut replay = Replay::start(&run, &whole, &scratch, None, Some(&theirs))?;
    drop(theirs); // so that the end of the server is the end of the stream
    let mut records = Records {
        stream: ours,
        buffer: Vec::new(),
    };
    let mut screen = Screen::new(io::stdout().lock(), how.who, from == 0);
    let watched = follow(
        &mut records,
        &mut screen,
        &mut replay.process,
        from,
        how.speed,
    );
    let finished = screen.finish();
    let gone = |e: &io::Error| e.kind() == io::ErrorKind::BrokenPipe;
    match (watched, finished) {
        // Whoever reads the output stopped reading.
        (Err(e), _) | (Ok(_), Err(e)) if gone(&e) => Ok(ExitCode::SUCCESS),
        (Err(e), _) | (Ok(_), Err(e)) => Err(e).context("showing the replay"),
        (Ok(Watched::Interrupted(pulse)), _) => {
            let which = which.map_or(String::new(), |w| format!(" {w}"));
            let who = how.who.map_or(String::new(), |n| format!(" {n}"));
            status!(
                "stopped at pulse {pulse}; `tw replay{which} --watch{who} --at {pulse}` goes on \
                 from there"
            );
            Ok(ExitCode::SUCCESS)
        }
        (Ok(Watched::End { hello: false }), _) => Err(Error::msg(format!(
            "{} was recorded before `tw replay --watch` could show it; `tw replay` without \
             --watch still replays it",
            part.display()
        ))),
        (Ok(Watched::End { hello: true }), _) => {
            let outcome = replay.wait()?;
            let log = scratch.join("logs/server.log");
            reported(outcome, started.elapsed(), &log, which)
        }
    }
}

enum Watched {
    /// The server has ended. `hello`: it said that it could be watched.
    End { hello: bool },
    /// By a signal, such as Ctrl-C, at this pulse.
    Interrupted(u64),
}

/// Show what the replay sends, at its pace.
fn follow<W: Write>(
    records: &mut Records,
    screen: &mut Screen<W>,
    server: &mut Process,
    from: u64,
    speed: f64,
) -> io::Result<Watched> {
    let mut hello = false;
    let mut pulse = 0;
    // When the clock of the game read `clock`: from then on, it sets the pace.
    let mut since: Option<(Instant, u64)> = None;
    loop {
        if signals::received() > 0 {
            return Ok(Watched::Interrupted(pulse));
        }
        let record = match records.next()? {
            Next::Record(record) => record,
            // A program that the server started may hold the socket open after it has ended.
            Next::Nothing if server.try_wait()?.is_some() => return Ok(Watched::End { hello }),
            Next::Nothing => continue,
            Next::End => return Ok(Watched::End { hello }),
        };
        match record {
            Record::Hello => hello = true,
            Record::Opens(n) => screen.opens(n, pulse)?,
            Record::Sent(n, bytes) => screen.sent(n, &bytes)?,
            Record::Closes(n) => screen.closes(n, pulse)?,
            Record::Pulse(n, clock) => {
                screen.pulse_ends()?;
                pulse = n;
                if n < from {
                    continue;
                }
                screen.showing = true;
                // While nobody is there to watch, time does not count.
                if !screen.watched_is_open() {
                    since = None;
                    continue;
                }
                let (start, start_clock) = *since.get_or_insert((Instant::now(), clock));
                let due =
                    start + Duration::from_micros(clock.saturating_sub(start_clock)).div_f64(speed);
                while let Some(left) = due.checked_duration_since(Instant::now()) {
                    if signals::received() > 0 {
                        return Ok(Watched::Interrupted(pulse));
                    }
                    thread::sleep(left.min(Duration::from_millis(50)));
                }
            }
            Record::Other => {}
        }
    }
}

/// What a replay sends while it is watched; runner/native/timetravel.c describes it.
#[derive(Debug, PartialEq)]
enum Record {
    Hello,
    Opens(u64),
    Sent(u64, Vec<u8>),
    Closes(u64),
    /// A pulse begins, at this clock of the game, in microseconds.
    Pulse(u64, u64),
    /// From a later library.
    Other,
}

enum Next {
    Record(Record),
    /// Not within a tenth of a second.
    Nothing,
    End,
}

struct Records {
    stream: UnixStream,
    buffer: Vec<u8>,
}

impl Records {
    fn next(&mut self) -> io::Result<Next> {
        loop {
            if let Some((record, length)) = record(&self.buffer) {
                self.buffer.drain(..length);
                return Ok(Next::Record(record));
            }
            let mut more = [0u8; 16384];
            match self.stream.read(&mut more) {
                Ok(0) => return Ok(Next::End),
                Ok(n) => self.buffer.extend_from_slice(&more[..n]),
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Ok(Next::End),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    return Ok(Next::Nothing);
                }
                Err(e) => return Err(e),
            }
        }
    }
}

/// The first record in `bytes`, and its length, if it is all there.
fn record(bytes: &[u8]) -> Option<(Record, usize)> {
    let number = u64::from_ne_bytes(bytes.get(1..9)?.try_into().ok()?);
    let n = u32::from_ne_bytes(bytes.get(9..13)?.try_into().ok()?) as usize;
    let data = bytes.get(13..13 + n)?;
    let clock = || {
        data.get(..8)
            .map_or(0, |c| u64::from_ne_bytes(c.try_into().unwrap()))
    };
    let record = match bytes[0] {
        b'H' => Record::Hello,
        b'O' => Record::Opens(number),
        b'W' => Record::Sent(number, data.to_vec()),
        b'C' => Record::Closes(number),
        b'T' => Record::Pulse(number, clock()),
        _ => Record::Other,
    };
    Some((record, 13 + n))
}

/// What players saw: the text that the game sent them, as `tw connect` shows it. With several
/// connections, each line starts with the number of its connection.
struct Screen<W: Write> {
    out: W,
    who: Option<u64>,
    /// False while the replay has not reached the moment to show from.
    showing: bool,
    connections: BTreeMap<u64, Connection>,
    /// Whose text was shown last, and whether its line is unfinished, such as a prompt.
    last: Option<u64>,
    unfinished: bool,
    /// The line has an escape sequence, such as a colour.
    coloured: bool,
}

struct Connection {
    telnet: telnet::Parser,
    open: bool,
    /// At the start of a line.
    fresh: bool,
    /// A line that may be a command that a god snoops, held back until it ends.
    held: Vec<u8>,
}

impl<W: Write> Screen<W> {
    fn new(out: W, who: Option<u64>, showing: bool) -> Screen<W> {
        Screen {
            out,
            who,
            showing,
            connections: BTreeMap::new(),
            last: None,
            unfinished: false,
            coloured: false,
        }
    }

    fn connection(&mut self, n: u64) -> &mut Connection {
        self.connections.entry(n).or_insert_with(|| Connection {
            telnet: telnet::Parser::new(),
            open: false,
            fresh: true,
            held: Vec::new(),
        })
    }

    fn watched(&self, n: u64) -> bool {
        self.who.is_none_or(|who| who == n)
    }

    fn watched_is_open(&self) -> bool {
        let open = |(n, c): (&u64, &Connection)| c.open && self.watched(*n);
        self.connections.iter().any(open)
    }

    fn opens(&mut self, n: u64, pulse: u64) -> io::Result<()> {
        self.connection(n).open = true;
        self.note(n, &format!("connection {n} opens, at pulse {pulse}"))
    }

    fn closes(&mut self, n: u64, pulse: u64) -> io::Result<()> {
        self.connection(n).open = false;
        self.release(n)?;
        self.note(n, &format!("connection {n} closes, at pulse {pulse}"))
    }

    fn sent(&mut self, n: u64, bytes: &[u8]) -> io::Result<()> {
        let connection = self.connection(n);
        let mut shown = Vec::new();
        // Lines end in "\n\r" in the game and in "\r\n" in telnet: here in "\n".
        for byte in connection.telnet.feed(bytes).data {
            if byte == b'\r' {
                continue;
            }
            if !connection.held.is_empty() || (connection.fresh && byte == b'%') {
                connection.held.push(byte);
                if byte == b'\n' {
                    shown.extend(masked(std::mem::take(&mut connection.held)));
                }
            } else {
                shown.push(byte);
            }
            connection.fresh = byte == b'\n';
        }
        self.show(n, &shown)
    }

    /// A god sees what the player that they snoop typed, in the same pulse: by its end, a line
    /// that was held back is shown.
    fn pulse_ends(&mut self) -> io::Result<()> {
        let held: Vec<u64> = self.connections.keys().copied().collect();
        held.into_iter().try_for_each(|n| self.release(n))
    }

    fn release(&mut self, n: u64) -> io::Result<()> {
        let held = std::mem::take(&mut self.connection(n).held);
        self.show(n, &masked(held))
    }

    fn show(&mut self, n: u64, text: &[u8]) -> io::Result<()> {
        if !self.showing || !self.watched(n) || text.is_empty() {
            return Ok(());
        }
        for line in text.split_inclusive(|b| *b == b'\n') {
            if self.last != Some(n) {
                self.end_line()?;
            }
            if !self.unfinished && self.who.is_none() {
                write!(self.out, "{n}| ")?;
            }
            let (part, end) = match line.strip_suffix(b"\n") {
                Some(part) => (part, true),
                None => (line, false),
            };
            self.out.write_all(part)?;
            self.coloured |= part.contains(&0x1b);
            self.last = Some(n);
            self.unfinished = true;
            if end {
                self.end_line()?;
            }
        }
        self.out.flush()
    }

    /// With several connections, a line ends with the colour that it set, which would go on
    /// in the next line, of another connection, after its number.
    fn end_line(&mut self) -> io::Result<()> {
        if self.coloured && self.who.is_none() {
            self.out.write_all(b"\x1b[0m")?;
        }
        self.coloured = false;
        if self.unfinished {
            self.out.write_all(b"\n")?;
            self.unfinished = false;
        }
        Ok(())
    }

    /// A line from `tw`, on stderr, about connection `n`.
    fn note(&mut self, n: u64, text: &str) -> io::Result<()> {
        if !self.showing || !self.watched(n) {
            return Ok(());
        }
        self.end_line()?;
        self.last = None;
        self.out.flush()?;
        status!("{text}");
        Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
        self.pulse_ends()?;
        self.end_line()?;
        self.out.flush()
    }
}

/// A god who snoops a player sees what the player typed, after "% ". Hide the password in
/// `chpwd NAME PASSWORD`, and in each abbreviation of it.
fn masked(line: Vec<u8>) -> Vec<u8> {
    let Some(typed) = line.strip_prefix(b"% ") else {
        return line;
    };
    let words: Vec<(usize, &[u8])> = typed
        .split(|b| b.is_ascii_whitespace())
        .scan(0, |at, word| {
            let start = *at;
            *at += word.len() + 1;
            Some((start, word))
        })
        .filter(|(_, word)| !word.is_empty())
        .collect();
    let command = words.first().map(|(_, w)| w.to_ascii_lowercase());
    let changes_password = command.is_some_and(|c| c.len() >= 2 && b"chpwd".starts_with(&c));
    match words.get(2) {
        Some((at, _)) if changes_password => {
            let mut out = b"% ".to_vec();
            out.extend_from_slice(&typed[..*at]);
            out.extend_from_slice(b"********");
            if line.ends_with(b"\n") {
                out.push(b'\n');
            }
            out
        }
        _ => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn number(mut n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = (n & 0x7f) as u8;
            n >>= 7;
            out.push(if n > 0 { byte | 0x80 } else { byte });
            if n == 0 {
                return out;
            }
        }
    }

    fn file(parent: &str, parent_length: usize, entries: &[u8]) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(number(1_000_000));
        out.extend(number(parent.len() as u64));
        out.extend(parent.as_bytes());
        out.extend(number(parent_length as u64));
        out.extend(entries);
        out
    }

    /// `n` pulses of a quarter of a second.
    fn pulses(n: usize) -> Vec<u8> {
        let one = [b"pT".as_slice(), &number(250_000)].concat();
        one.repeat(n)
    }

    #[test]
    fn joins_the_parts_that_a_rewind_leaves() {
        let tmp = TempDir::new("replay-join");
        let at = |name: &str| tmp.path().join(name);
        let typed = b"R\x05\x03hi\n";
        // Ten pulses; rewound to pulse 4, then 3 more; rewound to 2 after that, then 1 more.
        let first = file("", 0, &[pulses(4), typed.to_vec(), pulses(6)].concat());
        let cut = file("", 0, &pulses(4)).len();
        fs::write(at("1.rec"), &first).unwrap();
        let second = file("/old/place/1.rec", cut, &pulses(3));
        let cut = file("/old/place/1.rec", cut, &pulses(2)).len();
        fs::write(at("2.rec"), &second).unwrap();
        fs::write(at("3.rec"), file("/old/place/2.rec", cut, &pulses(1))).unwrap();

        let count = |name: &str| read(&join(&at(name)).unwrap()).unwrap().pulses();
        assert_eq!((count("1.rec"), count("2.rec"), count("3.rec")), (10, 7, 7));
        assert_eq!(join(&at("3.rec")).unwrap(), file("", 0, &pulses(7)));

        // A part that claims more of its parent than there is, or continues itself.
        fs::write(at("4.rec"), file("1.rec", first.len() + 1, b"")).unwrap();
        fs::write(at("5.rec"), file("5.rec", 1, b"")).unwrap();
        fs::write(at("6.rec"), b"something else").unwrap();
        for bad in ["4.rec", "5.rec", "6.rec"] {
            assert!(join(&at(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn finds_moments_by_time() {
        let session = read(&file("", 0, &pulses(40))).unwrap();
        assert_eq!(session.pulses(), 40);
        assert_eq!(session.length(), Duration::from_secs(10));
        assert_eq!(session.before_end(Duration::from_secs(1)), 36);
        assert_eq!(session.before_end(Duration::ZERO), 40);
        assert_eq!(session.before_end(Duration::from_secs(60)), 0);
    }

    /// A killed server may leave half an entry; everything before it counts.
    #[test]
    fn reads_every_kind_of_entry_and_stops_at_half_of_one() {
        let address = [7u8; 16];
        let one_of_each = [
            b"p".to_vec(),
            b"P\x01\x05\x00\x02\x06\x07".to_vec(),
            [b"A\x05".as_slice(), &address].concat(),
            [b"N".as_slice(), &address].concat(),
            b"G\x09localhost".to_vec(),
            b"E\x23".to_vec(),
            b"R\x05\x06say hi".to_vec(),
            b"W\x03".to_vec(),
            b"X\x20".to_vec(),
            [b"H".as_slice(), &number(u64::MAX)].concat(),
            [b"T".as_slice(), &number(250_000)].concat(),
            b"S\x0f".to_vec(),
        ]
        .concat();
        let whole = file("", 0, &[one_of_each.clone(), one_of_each].concat());
        let session = read(&whole).unwrap();
        assert_eq!((session.pulses(), session.connections), (2, 2));
        let mut last = 0;
        for end in file("", 0, b"").len()..whole.len() {
            let pulses = read(&whole[..end]).unwrap().pulses();
            assert!(pulses == last || pulses == last + 1);
            last = pulses;
        }
    }

    fn record_bytes(tag: u8, number: u64, data: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        out.extend(number.to_ne_bytes());
        out.extend((data.len() as u32).to_ne_bytes());
        out.extend(data);
        out
    }

    #[test]
    fn reads_what_a_watched_replay_sends() {
        let clock = 1_234_567u64.to_ne_bytes();
        let all = [
            record_bytes(b'H', 1, b""),
            record_bytes(b'O', 2, b""),
            record_bytes(b'W', 2, b"hello\n\r"),
            record_bytes(b'C', 2, b""),
            record_bytes(b'T', 7, &clock),
            record_bytes(b'Z', 9, b"later"),
        ]
        .concat();
        let mut at = 0;
        let mut seen = Vec::new();
        while let Some((record, length)) = record(&all[at..]) {
            seen.push(record);
            at += length;
        }
        assert_eq!(at, all.len());
        assert_eq!(
            seen,
            [
                Record::Hello,
                Record::Opens(2),
                Record::Sent(2, b"hello\n\r".to_vec()),
                Record::Closes(2),
                Record::Pulse(7, 1_234_567),
                Record::Other,
            ]
        );
        // Not all there yet.
        for cut in [1, 12, 13, 19] {
            assert_eq!(record(&record_bytes(b'W', 2, b"hello\n\r")[..cut]), None);
        }
    }

    #[test]
    fn hides_a_password_that_a_snooping_god_sees() {
        let hide = |line: &str| String::from_utf8(masked(line.as_bytes().to_vec())).unwrap();
        assert_eq!(hide("% chpwd anna s3cret\n"), "% chpwd anna ********\n");
        assert_eq!(hide("% chp Anna s3cret"), "% chp Anna ********");
        assert_eq!(
            hide("%  CHPWD  anna  s3 cr3t\n"),
            "%  CHPWD  anna  ********\n"
        );
        for same in [
            "% chat with you\n",
            "% c anna s3cret\n",
            "% chpwd anna\n",
            "chpwd a b\n",
        ] {
            assert_eq!(hide(same), same);
        }
    }

    fn screen(who: Option<u64>) -> Screen<Vec<u8>> {
        Screen::new(Vec::new(), who, true)
    }

    fn shown(screen: &mut Screen<Vec<u8>>) -> String {
        screen.finish().unwrap();
        String::from_utf8(std::mem::take(&mut screen.out)).unwrap()
    }

    #[test]
    fn shows_one_connection_as_tw_connect_would() {
        let mut one = screen(Some(1));
        one.opens(1, 0).unwrap();
        one.sent(1, b"Password: \xff\xfb\x01").unwrap();
        one.sent(2, b"for another\n\r").unwrap();
        one.sent(1, b"\xff\xfc\x01\r\n\0Wrong password.\n\r")
            .unwrap();
        // What a snooped player typed comes in parts, within one pulse.
        one.sent(1, b"% ").unwrap();
        one.sent(1, b"chpwd anna s3cret").unwrap();
        one.sent(1, b"\n\r> ").unwrap();
        one.sent(1, b"% Ok. ").unwrap();
        one.pulse_ends().unwrap();
        one.sent(1, b"\x1b[31mred\x1b[0m").unwrap();
        assert_eq!(
            shown(&mut one),
            "Password: \nWrong password.\n% chpwd anna ********\n> % Ok. \x1b[31mred\x1b[0m\n"
        );
    }

    #[test]
    fn marks_each_line_with_its_connection() {
        let mut all = screen(None);
        all.sent(1, b"Password: ").unwrap();
        all.sent(2, b"Welcome\n\rto \x1b[1mTW").unwrap();
        all.sent(1, b"\n\rWrong password.\n\r").unwrap();
        assert_eq!(
            shown(&mut all),
            "1| Password: \n2| Welcome\n2| to \x1b[1mTW\x1b[0m\n1| \n1| Wrong password.\n"
        );
    }

    #[test]
    fn shows_nothing_before_the_moment_to_start() {
        let mut later = Screen::new(Vec::new(), None, false);
        later.sent(1, b"% chpwd anna s3cret").unwrap();
        later.sent(1, b"Password: \xff\xfb").unwrap();
        later.pulse_ends().unwrap();
        later.showing = true;
        later.sent(1, b"\x01Now\n\r").unwrap();
        assert_eq!(shown(&mut later), "1| Now\n");
    }

    #[test]
    fn a_speed_is_a_number_of_times() {
        assert_eq!(parse_speed("4"), Ok(4.0));
        assert_eq!(parse_speed("0.5"), Ok(0.5));
        for wrong in ["0", "-2", "fast", "inf", "NaN"] {
            assert!(parse_speed(wrong).is_err(), "{wrong}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn keeps_the_last_few_runs() {
        let tmp = TempDir::new("replay-keep");
        let dir = tmp.path();
        fs::create_dir_all(dir.join("lib/players.d")).unwrap();
        fs::write(dir.join("server"), "").unwrap();
        fs::write(dir.join(LIBRARY), "").unwrap();
        for _ in 0..7 {
            let made = Recording::begin(dir, &dir.join("lib"), &dir.join("server")).unwrap();
            fs::write(made.dir.join("1.rec"), file("", 0, b"")).unwrap();
            assert_eq!(made.next_part(), made.dir.join("2.rec"));
        }
        assert_eq!(runs(&dir.join("recordings")), [3, 4, 5, 6, 7]);
        let (run, part) = find(dir, None).unwrap();
        assert!(run.ends_with("7") && part.ends_with("7/1.rec"));
        assert!(find(dir, Some("4")).unwrap().1.ends_with("4/1.rec"));
        for bad in ["1", "4.2", "x", "4.x"] {
            assert!(find(dir, Some(bad)).is_err(), "{bad}");
        }
    }
}
