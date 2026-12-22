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

use std::fmt::Write as _;
use std::fs::{self, DirBuilder, File};
use std::io::{self, IsTerminal, Read};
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
    fn start(run: &Path, whole: &[u8], scratch: &Path, stop: Option<u64>) -> Result<Replay> {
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
        let fd = theirs.as_raw_fd();
        // SAFETY: runs between fork and exec, and calls only fcntl(2).
        unsafe {
            command.pre_exec(move || match libc::fcntl(fd, libc::F_SETFD, 0) {
                -1 => Err(io::Error::last_os_error()),
                _ => Ok(()),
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
        self.from_server
            .set_read_timeout(Some(Duration::from_millis(50)))?;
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
    let stop = match stop {
        Stop::End => None,
        // Pulse 0 would mean not to stop.
        Stop::Before(before) => Some(session.before_end(before).max(1)),
        Stop::Pulse(pulse) if pulse > session.pulses() => {
            return Err(Error::msg(format!(
                "the recording ends at pulse {}",
                session.pulses()
            )));
        }
        Stop::Pulse(pulse) => Some(pulse.max(1)),
    };
    status!(
        "replaying {} of play from {}",
        format_ago(session.length()),
        part.display()
    );
    let scratch = dir.join("replay");
    let started = Instant::now();
    let mut replay = Replay::start(&run, &whole, &scratch, stop)?;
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
        Outcome::End => {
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
