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
use std::ops::Range;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use machine::recording::{
    Format as RecordingFormat, Original as Format, launch::Replay as HostReplay,
};
use machine::signals;

use crate::confine::{self, Confinement};
use crate::error::{Context, Error, Result};
use crate::telnet;
use crate::timeline::{Process, format_ago, needs_macos};

/// Runs to keep, the new one included.
const KEEP: usize = 5;
#[cfg(test)]
const MAGIC: &[u8] = RecordingFormat::Original(Format::Two).magic();
#[cfg(test)]
const MAGIC_1: &[u8] = RecordingFormat::Original(Format::One).magic();
/// The server's options that change what the game does, one to a line, beside a recording.
const OPTIONS: &str = "options";
/// What `tw serve` gave every server before recordings kept their options, and what it added
/// for --no-passwords.
const OPTIONS_BEFORE: &[&str] = &["-a"];
const NO_PASSWORDS_BEFORE: &str = "-n";

// ---- Making a recording -------------------------------------------------------------------

/// A Mac server either loads the original recorder or declares its
/// own stream in its executable. A file left beside it proves neither.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Program {
    Linked,
    Host,
}

impl Program {
    pub(crate) fn of(binary: &Path) -> Option<Self> {
        if !cfg!(target_os = "macos") {
            return None;
        }
        Self::declared(
            File::open(binary).ok()?,
            binary.with_file_name(LIBRARY).is_file(),
        )
    }

    /// The recorder is chosen before play and from a confined launcher too.
    /// Read the load commands in this process, without running a developer tool.
    fn declared(binary: impl Read + io::Seek, library: bool) -> Option<Self> {
        use object::read::macho::{MachOFatFile32, MachOFatFile64};
        use object::{FileKind, ReadCache};

        let file = ReadCache::new(binary);
        match FileKind::parse(&file).ok()? {
            FileKind::MachOFat32 => {
                let all = MachOFatFile32::parse(&file).ok()?;
                Self::universal(&file, all.arches(), library)
            }
            FileKind::MachOFat64 => {
                let all = MachOFatFile64::parse(&file).ok()?;
                Self::universal(&file, all.arches(), library)
            }
            _ => Self::one(&file, library),
        }
    }

    /// Whichever architecture the Mac selects must use the same recorder.
    fn universal(
        file: &object::ReadCache<impl object::ReadCacheOps>,
        arches: &[impl object::read::macho::FatArch],
        library: bool,
    ) -> Option<Self> {
        let mut choices = arches.iter().map(|arch| {
            let (start, size) = arch.file_range();
            Self::one(file.range(start, size), library)
        });
        let first = choices.next()??;
        choices.all(|choice| choice == Some(first)).then_some(first)
    }

    fn one<'data>(file: impl object::ReadRef<'data>, library: bool) -> Option<Self> {
        use object::macho::{MH_EXECUTE, MachHeader64};
        use object::read::macho::{MachHeader, Section, Segment};

        let header = MachHeader64::<object::Endianness>::parse(file, 0).ok()?;
        let endian = header.endian().ok()?;
        if header.filetype(endian) != MH_EXECUTE {
            return None;
        }
        let mut commands = header.load_commands(endian, file, 0).ok()?;
        let mut host = false;
        let mut linked = false;
        while let Some(command) = commands.next().ok()? {
            if let Some((segment, rest)) = command.segment_64().ok()? {
                host |= segment.sections(endian, rest).ok()?.iter().any(|section| {
                    section.name() == b"__twhost1" && section.segment_name() == b"__TEXT"
                });
            } else if let Some(load) = command.dylib().ok()? {
                let path = command.string(endian, load.dylib.name).ok()?;
                linked |= ["@loader_path/", "@executable_path/"]
                    .iter()
                    .any(|base| path.strip_prefix(base.as_bytes()) == Some(LIBRARY.as_bytes()));
            }
        }
        match (host, linked) {
            (true, false) => Some(Self::Host),
            (false, true) if library => Some(Self::Linked),
            _ => None,
        }
    }

    /// The game flushes this before announcing that it is ready.
    fn confirms(self, mut file: impl Read) -> io::Result<bool> {
        use machine::recording::host::{Header, Tag};
        let mut header = [0; 7];
        file.read_exact(&mut header)?;
        let Some((format, _)) = RecordingFormat::split(&header) else {
            return Ok(false);
        };
        match (self, format) {
            (Self::Linked, RecordingFormat::Original(_)) => Ok(true),
            (Self::Host, RecordingFormat::HostV1) => {
                let first = Header::read(&mut file)?;
                if first.ordinal != 0
                    || first.tag != Tag::Started
                    || first.line != 0
                    || first.length != 8
                {
                    return Ok(false);
                }
                file.read_exact(&mut [0; 8])?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

/// The recording of one run of the server.
#[derive(Clone)]
pub struct Recording {
    program: Program,
    dir: PathBuf,
}

impl Recording {
    /// Prepare to record the server that is about to start in `dir` with the files in `lib` and
    /// `options`, those of its options that change what the game does: a replay starts the
    /// server with them. Older recordings are deleted, except for the last few.
    pub fn begin(dir: &Path, lib: &Path, binary: &Path, options: &[&str]) -> Result<Recording> {
        needs_macos()?;
        let program = Program::of(binary)
            .ok_or_else(|| Error::msg(format!("{} cannot record a game", binary.display())))?;
        Self::prepare(dir, lib, binary, options, program)
    }

    fn prepare(
        dir: &Path,
        lib: &Path,
        binary: &Path,
        options: &[&str],
        program: Program,
    ) -> Result<Self> {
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
        fs::copy(binary, dir.join("server"))
            .context(format_args!("copying {}", binary.display()))?;
        if program == Program::Linked {
            let from = binary.with_file_name(LIBRARY);
            fs::copy(&from, dir.join(LIBRARY))
                .context(format_args!("copying {}", from.display()))?;
        }
        let kept: String = options.iter().map(|o| format!("{o}\n")).collect();
        fs::write(dir.join(OPTIONS), kept).context("keeping the server's options")?;
        Ok(Recording { program, dir })
    }

    pub(crate) fn first(&self) -> PathBuf {
        self.dir.join("1.rec")
    }

    pub(crate) fn confirm(&self) -> Result<()> {
        let path = self.first();
        let matches = File::open(&path)
            .and_then(|file| self.program.confirms(file))
            .context(format_args!("checking {}", path.display()))?;
        if !matches {
            return Err(Error::msg(format!(
                "{} is not a recording by the selected server",
                path.display()
            )));
        }
        Ok(())
    }

    /// Make the server that `command` starts record itself.
    pub fn attach(&self, command: &mut Command) {
        command.env("TW_RECORD", self.first());
    }

    /// Where the server goes on recording after it has been rewound.
    pub fn next_part(&self) -> Result<PathBuf> {
        machine::install::timeline::next_part(&self.dir).context("choosing a recording part")
    }
}

/// The library's file name, beside the server binary.
pub const LIBRARY: &str = crate::compile::TIMETRAVEL_LIB;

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
    machine::install::timeline::clone_tree(from, to).context(format_args!(
        "copying {} to {}",
        from.display(),
        to.display()
    ))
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
    format: RecordingFormat,
    /// Where the last whole entry ends. A replay that has used this much has used it all.
    complete: usize,
    /// In TWREC1, the pulses with a write that failed or was cut short. A replay may give that
    /// to another write of the pulse.
    unsure: Vec<u64>,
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

    /// Numbers that only TWREC2 has.
    fn numbers_of(&mut self, format: Format, n: usize) -> Option<()> {
        if format == Format::Two {
            for _ in 0..n {
                self.number()?;
            }
        }
        Some(())
    }

    /// The next entry's letter and main number. `None` at the end, at an entry cut short, and
    /// at one that the format does not have.
    fn entry(&mut self, format: Format) -> Option<(u8, u64)> {
        let tag = self.bytes(1)?[0];
        let value = match tag {
            b'p' => 0,
            b'P' => {
                for _ in 0..3 {
                    self.text()?;
                }
                0
            }
            b'T' | b'S' | b'H' => self.number()?,
            // The descriptor, and for a write how many came before it.
            b'E' => self.numbers_of(format, 1).and_then(|()| self.number())?,
            b'W' | b'X' => self.numbers_of(format, 2).and_then(|()| self.number())?,
            b'A' => {
                self.numbers_of(format, 1)?;
                self.number()?;
                self.bytes(16)?;
                0
            }
            b'R' => {
                self.number()?;
                self.text()?;
                0
            }
            b'N' => {
                self.numbers_of(format, 1)?;
                self.bytes(16)?;
                0
            }
            b'G' => {
                self.text()?;
                0
            }
            _ => return None,
        };
        Some((tag, value))
    }
}

struct Header<'a> {
    format: Format,
    clock: u64,
    /// The part that this one continues, and how much of it: empty for the first part.
    parent: &'a [u8],
    parent_length: u64,
    entries: &'a [u8],
}

fn header(bytes: &[u8]) -> Option<Header<'_>> {
    let (RecordingFormat::Original(format), rest) = RecordingFormat::split(bytes)? else {
        return None;
    };
    let mut reader = Reader(rest);
    Some(Header {
        format,
        clock: reader.number()?,
        parent: reader.text()?,
        parent_length: reader.number()?,
        entries: reader.0,
    })
}

/// One entry of a recording (runner/native/timetravel.c describes them): its letter, its main
/// number, and where it is. The number is the fingerprint of H, the microseconds of T, the
/// signal of S, the errno of E and X, the length of W, and 0 for the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub tag: u8,
    pub value: u64,
    pub at: Range<usize>,
}

/// The entries of a recording of either format, up to one that is cut short; `None` if it is
/// not a recording.
pub fn entries(recording: &[u8]) -> Option<Vec<Entry>> {
    let header = header(recording)?;
    let mut reader = Reader(header.entries);
    let mut found = Vec::new();
    loop {
        let start = recording.len() - reader.0.len();
        let Some((tag, value)) = reader.entry(header.format) else {
            return Some(found);
        };
        let at = start..recording.len() - reader.0.len();
        found.push(Entry { tag, value, at });
    }
}

/// The whole recording that ends with `part`: the parts that it continues, up to where it
/// left each of them, and then its own entries.
fn join(part: &Path) -> Result<Vec<u8>> {
    let bytes = fs::read(part).context(format_args!("reading {}", part.display()))?;
    join_bytes(part, bytes)
}

fn join_bytes(part: &Path, bytes: Vec<u8>) -> Result<Vec<u8>> {
    let not_ours = || Error::msg(format!("{} is not a recording", part.display()));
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
        format: RecordingFormat::Original(header.format),
        complete: whole.len() - header.entries.len(),
        unsure: Vec::new(),
    };
    for entry in entries(whole)? {
        match entry.tag {
            b'T' => session
                .clock
                .push(session.clock[session.clock.len() - 1] + entry.value),
            b'A' => session.connections += 1,
            b'W' | b'X' if session.format == RecordingFormat::Original(Format::One) => {
                let pulse = session.pulses();
                if session.unsure.last() != Some(&pulse) {
                    session.unsure.push(pulse);
                }
            }
            _ => {}
        }
        session.complete = entry.at.end;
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
    /// The game did something else than in the recording, at this pulse.
    Diverged { pulse: u64, detail: String },
    /// It ended by itself, after it got this far, if the library says.
    Ended {
        status: ExitStatus,
        at: Option<Progress>,
    },
}

/// How far a replay got: bytes of the recording used, and the pulse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Progress {
    used: u64,
    pulse: u64,
}

/// A recording to replay, and how its server ran.
struct Recorded {
    run: PathBuf,
    part: PathBuf,
    whole: Vec<u8>,
    session: Session,
    /// The server's options that change the game.
    options: Vec<String>,
    /// The recording keeps them; older ones do not.
    options_kept: bool,
}

impl Recorded {
    /// `RUN` or `RUN.PART` in `dir`, as `find` takes it. `no_passwords`: for a recording that
    /// does not keep its options, the server ran with --no-passwords.
    fn open(dir: &Path, which: Option<&str>, no_passwords: bool) -> Result<Recorded> {
        let (run, part) = find(dir, which)?;
        let (whole, session) = archive(&part)?;
        let session =
            session.ok_or_else(|| Error::msg(format!("{} is not a recording", part.display())))?;
        let kept = run.join(OPTIONS);
        let (options, options_kept) = match fs::read_to_string(&kept) {
            Ok(_) if no_passwords => {
                return Err(Error::msg(format!(
                    "{} says how the server ran; --no-passwords is for recordings that do not",
                    kept.display()
                )));
            }
            Ok(text) => (text.lines().map(str::to_owned).collect(), true),
            Err(e)
                if e.kind() == io::ErrorKind::NotFound
                    && session.format != RecordingFormat::HostV1 =>
            {
                let mut options: Vec<String> =
                    OPTIONS_BEFORE.iter().map(|&o| o.to_owned()).collect();
                if no_passwords {
                    options.push(NO_PASSWORDS_BEFORE.into());
                }
                (options, false)
            }
            Err(e) => return Err(e).context(format_args!("reading {}", kept.display())),
        };
        Ok(Recorded {
            run,
            part,
            whole,
            session,
            options,
            options_kept,
        })
    }
}

/// The archived Rust program has no listening argument. All data for
/// this replay comes from the chosen branch and the fresh working copy.
fn for_host(command: &mut Command, options: &[String], plan: &HostReplay) {
    command.args(options);
    for (key, value) in plan.variables() {
        match value {
            Some(value) => command.env(key, value),
            None => command.env_remove(key),
        };
    }
}

struct Replay {
    server: Child,
    /// While a debugger is attached, the server is the debugger's child and not ours, and
    /// only this can tell whether it has ended.
    process: Process,
    from_server: UnixStream,
    /// Where the library keeps how far the replay got.
    replayed: PathBuf,
}

impl Replay {
    /// Start replaying `recorded` in `scratch`. The server sends what it sends to players to
    /// `watch`, if there is one.
    fn start(
        recorded: &Recorded,
        scratch: &Path,
        stop: Option<u64>,
        watch: Option<&UnixStream>,
    ) -> Result<Replay> {
        // The server runs in another directory.
        let run = std::path::absolute(&recorded.run)?;
        let scratch = std::path::absolute(scratch)?;
        let scratch = scratch.as_path();
        if scratch.exists() {
            fs::remove_dir_all(scratch).context(format_args!("clearing {}", scratch.display()))?;
        }
        private_dir(scratch)?;
        let (lib, logs) = (scratch.join("lib"), scratch.join("logs"));
        clone_tree(&run.join("lib"), &lib)?;
        private_dir(&logs)?;
        let session = scratch.join("session.rec");
        fs::write(&session, &recorded.whole)
            .context(format_args!("writing {}", session.display()))?;
        let replayed = scratch.join("replayed");
        fs::write(&replayed, [0; 16]).context(format_args!("writing {}", replayed.display()))?;
        let log = File::create(logs.join("server.log"))?;

        let binary = run.join("server");
        if recorded.session.format == RecordingFormat::HostV1
            && Program::of(&binary) != Some(Program::Host)
        {
            return Err(Error::msg(
                "the archived server does not declare this recording format",
            ));
        }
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
            confinement.extra_read.push(run.clone()); // the library beside the server
            confinement.command()
        } else {
            Command::new(&binary)
        };
        let (ours, theirs) = UnixStream::pair()?;
        // Here: macOS refuses it once the other end has closed.
        ours.set_read_timeout(Some(Duration::from_millis(50)))?;
        if recorded.session.format == RecordingFormat::HostV1 {
            let plan = HostReplay {
                session,
                lib,
                before: stop.and_then(std::num::NonZeroU64::new),
                showing: watch.is_some(),
            };
            for_host(&mut command, &recorded.options, &plan);
            // The archive supplies neither descriptor numbers nor addresses.
            let viewer = match watch {
                Some(view) => Stdio::from(OwnedFd::from(view.try_clone()?)),
                None => Stdio::null(),
            };
            command
                .current_dir(&logs)
                .stdin(viewer)
                .stdout(Stdio::from(OwnedFd::from(theirs)))
                .stderr(log)
                .process_group(0);
            return Self::spawn(command, &binary, ours, replayed);
        }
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
            .args(&recorded.options)
            .args(["-b", "127.0.0.1", "-d"])
            .arg(&lib)
            .arg("6000") // only printed
            .env("TW_REPLAY", &session)
            .env("TW_REPLAYED", &replayed)
            .env("TW_TIMELINE", fd.to_string())
            .current_dir(&logs)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .process_group(0);
        if let Some(pulse) = stop {
            command.env("TW_STOP_AT", pulse.to_string());
        }
        Self::spawn(command, &binary, ours, replayed)
    }

    fn spawn(
        mut command: Command,
        binary: &Path,
        ours: UnixStream,
        replayed: PathBuf,
    ) -> Result<Replay> {
        let server = command
            .spawn()
            .context(format_args!("starting {}", binary.display()))?;
        let process = Process::watch(server.id()).context("watching the server")?;
        Ok(Replay {
            server,
            process,
            from_server: ours,
            replayed,
        })
    }

    /// Wait until it stops, one way or another.
    fn wait(&mut self) -> Result<Outcome> {
        let mut said = String::new();
        loop {
            // Once it has ended, all that it said before is there to read.
            let ended = self.process.try_wait()?;
            let mut buffer = [0u8; 512];
            match self.from_server.read(&mut buffer) {
                Ok(n) if n > 0 => said += &String::from_utf8_lossy(&buffer[..n]),
                _ => {}
            }
            if let Some(line) = said.strip_suffix('\n') {
                let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
                let (pulse, detail) = rest.split_once(' ').unwrap_or((rest, ""));
                let pulse = pulse.parse().unwrap_or(0);
                return Ok(match word {
                    "stopped" => Outcome::Stopped(pulse),
                    "end" => Outcome::End,
                    _ => Outcome::Diverged {
                        pulse,
                        detail: detail.to_owned(),
                    },
                });
            }
            if let Some(status) = ended {
                let at = self.progress();
                return Ok(Outcome::Ended { status, at });
            }
            if signals::received() > 0 {
                return Err(Error::msg("interrupted"));
            }
        }
    }

    /// How far the replay got, if the library said: one from before `tw` asked it does not.
    fn progress(&self) -> Option<Progress> {
        let bytes = fs::read(&self.replayed).ok()?;
        let number = |at: usize| Some(u64::from_ne_bytes(bytes.get(at..at + 8)?.try_into().ok()?));
        let used = number(0)?;
        (used > 0).then_some(Progress {
            used,
            pulse: number(8)?,
        })
    }
}

impl Drop for Replay {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

/// An event stream is a complete branch from the first boot. Only
/// original recordings may refer to another part of the archive.
fn archive(part: &Path) -> Result<(Vec<u8>, Option<Session>)> {
    let bytes = fs::read(part).context(format_args!("reading {}", part.display()))?;
    if bytes.starts_with(RecordingFormat::HostV1.magic()) {
        let session = machine::recording::host::Index::read(&bytes).map(|scan| Session {
            clock: scan.clock,
            connections: scan.connections,
            format: RecordingFormat::HostV1,
            complete: scan.complete,
            unsure: Vec::new(),
        });
        Ok((bytes, session))
    } else {
        let whole = join_bytes(part, bytes)?;
        let session = read(&whole);
        Ok((whole, session))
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
            let session = archive(&part).map(|(_, session)| session);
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
/// `no_passwords`: a recording that does not say how the server ran was made with
/// --no-passwords.
pub fn run(
    dir: &Path,
    which: Option<&str>,
    no_passwords: bool,
    stop: Stop,
    debug: bool,
) -> Result<ExitCode> {
    needs_macos()?;
    signals::install(&[signals::SIGINT, signals::SIGTERM, signals::SIGHUP])
        .context("installing signal handlers")?;
    let recorded = Recorded::open(dir, which, no_passwords)?;
    let session = &recorded.session;
    let stop = pulse_of(session, stop)?;
    status!(
        "replaying {} of play from {}",
        format_ago(session.length()),
        recorded.part.display()
    );
    let scratch = dir.join("replay");
    let started = Instant::now();
    let mut replay = Replay::start(&recorded, &scratch, stop, None)?;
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
        outcome => reported(outcome, took, &log, which, &recorded),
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

/// Say how a replay that did not stop on the way ended. It went well only if it did all that
/// the recording has, and nothing else.
fn reported(
    outcome: Outcome,
    took: Duration,
    log: &Path,
    which: Option<&str>,
    recorded: &Recorded,
) -> Result<ExitCode> {
    let session = &recorded.session;
    let which = which.map_or(String::new(), |which| format!(" {which}"));
    let log = log.display();
    match outcome {
        Outcome::Stopped(_) | Outcome::End => {
            status!("the replay reached the end of the recording ({took:.1?}); log: {log}");
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Diverged { pulse, detail } => {
            let unsure: Vec<String> = (session.unsure.iter())
                .filter(|&&at| at <= pulse)
                .map(u64::to_string)
                .collect();
            if !unsure.is_empty() {
                status!(
                    "this recording was made before tw noted which write to a player failed: one \
                     failed or was cut short at pulse {}, and the replay may have given that to \
                     another write of its pulse. Then the recording differs, not the game.",
                    unsure.join(", ")
                );
            }
            let without = !recorded.options.iter().any(|o| o == NO_PASSWORDS_BEFORE);
            if !recorded.options_kept && without {
                status!(
                    "this recording does not say how the server ran. If it ran with \
                     --no-passwords, and the replay differs where a player logs in: \
                     tw replay{which} --no-passwords"
                );
            }
            Err(Error::msg(format!(
                "the replay did something else than the recording at pulse {pulse}: {detail}; \
                 log: {log}"
            )))
        }
        Outcome::Ended {
            status,
            at: Some(at),
        } if session.format != RecordingFormat::HostV1 && at.used >= session.complete as u64 => {
            status!(
                "the server ended in the replay as well ({status}, {took:.1?}), at pulse {} \
                 where the recording ends; log: {log}",
                at.pulse
            );
            let clean =
                status.signal().is_none() && status.code().is_some_and(|c| c == 0 || c == 52);
            if !clean {
                status!("to look at it just before that: tw replay{which} --back 1s --debug");
            }
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Ended {
            status,
            at: Some(at),
        } => Err(Error::msg(format!(
            "the server ended at pulse {} of the replay ({status}), and the recording goes on \
             to pulse {}; log: {log}",
            at.pulse,
            session.pulses()
        ))),
        Outcome::Ended { status, at: None }
            if session.format == RecordingFormat::Original(Format::One) =>
        {
            Err(Error::msg(format!(
                "the server ended in the replay ({status}), but this recording was made before \
                 a replay could say where it ended, so whether the recording ends there too is \
                 not known; log: {log}"
            )))
        }
        Outcome::Ended { status, at: None } => Err(Error::msg(format!(
            "the replay did not begin: the server ended ({status}); log: {log}"
        ))),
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
/// `no_passwords` as for [`run`].
pub fn watch(
    dir: &Path,
    which: Option<&str>,
    no_passwords: bool,
    from: Stop,
    how: Watch,
) -> Result<ExitCode> {
    needs_macos()?;
    signals::install(&[signals::SIGINT, signals::SIGTERM, signals::SIGHUP])
        .context("installing signal handlers")?;
    let recorded = Recorded::open(dir, which, no_passwords)?;
    let (part, session) = (&recorded.part, &recorded.session);
    let from = pulse_of(session, from)?.unwrap_or(0);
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
    let mut replay = Replay::start(&recorded, &scratch, None, Some(&theirs))?;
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
            let assumed = if no_passwords { " --no-passwords" } else { "" };
            let who = how.who.map_or(String::new(), |n| format!(" {n}"));
            status!(
                "stopped at pulse {pulse}; `tw replay{which}{assumed} --watch{who} --at {pulse}` \
                 goes on from there"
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
            reported(outcome, started.elapsed(), &log, which, &recorded)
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
pub enum Record {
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
pub fn record(bytes: &[u8]) -> Option<(Record, usize)> {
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

    /// Just the load commands of a Mac executable, for the same reader on Linux.
    fn declaration(section: bool, linked: bool) -> Vec<u8> {
        use object::macho::{DylibCommand, MachHeader64, Section64, SegmentCommand64};
        use object::{BigEndian, LittleEndian as Le, macho};

        let mut bytes = Vec::new();
        let top = member::<MachHeader64<Le>>(&mut bytes);
        top.magic.set(BigEndian, macho::MH_CIGAM_64);
        top.filetype.set(Le, macho::MH_EXECUTE);
        top.ncmds.set(Le, u32::from(section) + u32::from(linked));
        if section {
            let text = member::<SegmentCommand64<Le>>(&mut bytes);
            text.cmd.set(Le, macho::LC_SEGMENT_64);
            let size = size_of::<SegmentCommand64<Le>>() + size_of::<Section64<Le>>();
            text.cmdsize.set(Le, size as u32);
            text.segname[..6].copy_from_slice(b"__TEXT");
            text.nsects.set(Le, 1);
            let name = member::<Section64<Le>>(&mut bytes);
            name.sectname[..9].copy_from_slice(b"__twhost1");
            name.segname[..6].copy_from_slice(b"__TEXT");
        }
        if linked {
            let name = b"@loader_path/libtwtime.dylib\0";
            let offset = size_of::<DylibCommand<Le>>();
            let size = (offset + name.len()).next_multiple_of(8);
            let end = bytes.len() + size;
            let load = member::<DylibCommand<Le>>(&mut bytes);
            load.cmd.set(Le, macho::LC_LOAD_DYLIB);
            load.cmdsize.set(Le, size as u32);
            load.dylib.name.offset.set(Le, offset as u32);
            bytes.extend(name);
            bytes.resize(end, 0);
        }
        let length = bytes.len() - size_of::<MachHeader64<Le>>();
        let (top, _) = object::pod::from_bytes_mut::<MachHeader64<Le>>(&mut bytes).unwrap();
        top.sizeofcmds.set(Le, length as u32);
        bytes
    }

    fn member<T: object::Pod>(bytes: &mut Vec<u8>) -> &mut T {
        let start = bytes.len();
        bytes.resize(start + size_of::<T>(), 0);
        object::pod::from_bytes_mut(&mut bytes[start..]).unwrap().0
    }

    fn together(first: &[u8], second: &[u8]) -> Vec<u8> {
        use object::BigEndian;
        use object::macho::{FAT_MAGIC, FatArch32, FatHeader};

        let mut bytes = Vec::new();
        let top = member::<FatHeader>(&mut bytes);
        top.magic.set(BigEndian, FAT_MAGIC);
        top.nfat_arch.set(BigEndian, 2);
        let mut offset = size_of::<FatHeader>() + 2 * size_of::<FatArch32>();
        for file in [first, second] {
            let arch = member::<FatArch32>(&mut bytes);
            arch.offset.set(BigEndian, offset as u32);
            arch.size.set(BigEndian, file.len() as u32);
            offset += file.len();
        }
        bytes.extend(first);
        bytes.extend(second);
        bytes
    }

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
        file_of(MAGIC, parent, parent_length, entries)
    }

    fn file_of(magic: &[u8], parent: &str, parent_length: usize, entries: &[u8]) -> Vec<u8> {
        let mut out = magic.to_vec();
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

    /// One entry of each kind, in TWREC2 and in TWREC1, which had fewer numbers in some.
    fn one_of_each(format: Format) -> Vec<u8> {
        let address = [7u8; 16];
        let two = |new: &[u8], old: &[u8]| match format {
            Format::Two => new.to_vec(),
            Format::One => old.to_vec(),
        };
        [
            b"p".to_vec(),
            b"P\x01\x05\x00\x02\x06\x07".to_vec(),
            [&two(b"A\x04\x05", b"A\x05"), address.as_slice()].concat(),
            [&two(b"N\x05", b"N"), address.as_slice()].concat(),
            b"G\x09localhost".to_vec(),
            two(b"E\x05\x23", b"E\x23"),
            b"R\x05\x06say hi".to_vec(),
            two(b"W\x00\x05\x03", b"W\x03"),
            two(b"X\x02\x05\x20", b"X\x20"),
            [b"H".as_slice(), &number(u64::MAX)].concat(),
            [b"T".as_slice(), &number(250_000)].concat(),
            b"S\x0f".to_vec(),
        ]
        .concat()
    }

    /// A killed server may leave half an entry; everything before it counts.
    #[test]
    fn reads_every_kind_of_entry_and_stops_at_half_of_one() {
        use machine::recording::host::{Header, Tag};
        let kind = |bytes: &[u8], library| Program::declared(io::Cursor::new(bytes), library);
        let section = declaration(true, false);
        let linked = declaration(false, true);
        assert_eq!(kind(&section, false), Some(Program::Host));
        assert_eq!(kind(&section, true), Some(Program::Host));
        assert_eq!(kind(&declaration(false, false), true), None);
        assert_eq!(kind(&linked, false), None);
        assert_eq!(kind(&linked, true), Some(Program::Linked));
        assert_eq!(kind(&declaration(true, true), true), None);
        assert_eq!(kind(&section[..section.len() - 1], false), None);
        assert_eq!(kind(&together(&section, &linked), true), None);
        assert_eq!(
            kind(&together(&linked, &linked), true),
            Some(Program::Linked)
        );
        let mut first = RecordingFormat::HostV1.magic().to_vec();
        Header {
            ordinal: 0,
            tag: Tag::Started,
            line: 0,
            value: 17,
            length: 8,
        }
        .write(&mut first)
        .unwrap();
        assert!(Program::Host.confirms(&first[..]).is_err());
        first.extend([0; 8]);
        assert!(Program::Host.confirms(&first[..]).unwrap());
        assert!(!Program::Linked.confirms(&first[..]).unwrap());
        for native in [MAGIC, MAGIC_1] {
            assert!(Program::Linked.confirms(native).unwrap());
            assert!(!Program::Host.confirms(native).unwrap());
        }
        use machine::recording::launch::{Mode, Task};
        let mut command = Command::new("archived-server");
        let plan = HostReplay {
            session: "session.rec".into(),
            lib: "copy".into(),
            before: std::num::NonZeroU64::new(3),
            showing: true,
        };
        let flags = ["-a".to_owned(), "-n".to_owned()];
        for_host(&mut command, &flags, &plan);
        assert!(
            command
                .get_args()
                .eq(flags.iter().map(std::ffi::OsStr::new))
        );
        let chosen = |command: &Command| {
            Task::read(|key| {
                command
                    .get_envs()
                    .find(|(k, _)| *k == key)
                    .and_then(|(_, v)| v.map(|word| word.to_owned()))
            })
        };
        assert_eq!(chosen(&command), Ok(Task::PlayBack(plan)));

        let mut game = Command::new("live-server");
        assert_eq!(chosen(&game), Ok(Task::Live(Mode::Ordinary)));
        let recording = Recording {
            program: Program::Host,
            dir: PathBuf::from("chosen"),
        };
        recording.attach(&mut game);
        assert_eq!(
            chosen(&game),
            Ok(Task::Live(Mode::Record(recording.first())))
        );
        let different = file_of(RecordingFormat::HostV1.magic(), "", 0, &pulses(1));
        assert!(read(&different).is_none());
        assert_eq!(
            RecordingFormat::split(&different).unwrap().0,
            RecordingFormat::HostV1
        );
        for (magic, format) in [(MAGIC, Format::Two), (MAGIC_1, Format::One)] {
            let entries = one_of_each(format).repeat(2);
            let whole = file_of(magic, "", 0, &entries);
            let session = read(&whole).unwrap();
            assert_eq!((session.pulses(), session.connections), (2, 2));
            assert_eq!(
                (session.format, session.complete),
                (RecordingFormat::Original(format), whole.len())
            );
            let mut last = 0;
            let start = file_of(magic, "", 0, b"").len();
            for end in start..whole.len() {
                let cut = read(&whole[..end]).unwrap();
                let pulses = cut.pulses();
                assert!(pulses == last || pulses == last + 1);
                assert!(cut.complete <= end && end - cut.complete < 30, "{end}");
                last = pulses;
            }
            // What each entry is, where it is, and its number.
            let found = super::entries(&whole).unwrap();
            assert_eq!(found.len(), 24);
            assert_eq!((found[0].at.start, found[23].at.end), (start, whole.len()));
            let value = |tag: u8| found.iter().find(|e| e.tag == tag).unwrap().value;
            let values = b"EWXHTS".map(value);
            assert_eq!(values, [0x23, 3, 0x20, u64::MAX, 250_000, 15]);
        }
        assert!(super::entries(b"TWREC3\n").is_none());
    }

    /// In TWREC1, a write that failed or was cut short does not say which write of its pulse
    /// it was. TWREC2 says it, and the descriptor of each call.
    #[test]
    fn knows_the_pulses_whose_failed_writes_are_unsure() {
        let pulse = |entries: &[u8]| [entries, b"pT\x01"].concat();
        let entries = |failed: &[u8]| {
            [
                pulse(b""),
                pulse(failed),
                pulse(b""),
                pulse(&failed.repeat(2)),
            ]
            .concat()
        };
        let old = read(&file_of(MAGIC_1, "", 0, &entries(b"X\x20"))).unwrap();
        assert_eq!(old.unsure, [1, 3]);
        let new = read(&file("", 0, &entries(b"X\x00\x05\x20"))).unwrap();
        assert!(new.unsure.is_empty() && new.pulses() == 4);
    }

    fn recorded(format: Format, kept: bool) -> Recorded {
        let (magic, failed) = match format {
            Format::Two => (MAGIC, b"X\x00\x05\x20".as_slice()),
            Format::One => (MAGIC_1, b"X\x20".as_slice()),
        };
        let whole = file_of(magic, "", 0, &[&pulses(9), failed, &pulses(1)].concat());
        Recorded {
            run: PathBuf::new(),
            part: PathBuf::new(),
            session: read(&whole).unwrap(),
            whole,
            options: vec!["-a".into()],
            options_kept: kept,
        }
    }

    /// A replay went well only if it did all that the recording did.
    #[test]
    fn a_server_that_ends_early_is_a_failure() {
        let judge = |outcome, recorded: &Recorded| {
            reported(outcome, Duration::ZERO, Path::new("log"), None, recorded)
        };
        let done = |status: i32| ExitStatus::from_raw(status);
        let two = recorded(Format::Two, true);
        let all = two.session.complete as u64;
        let at = |used, pulse| Some(Progress { used, pulse });
        assert!(judge(Outcome::End, &two).is_ok());
        let ended = |status, at| Outcome::Ended { status, at };
        // Where the recording ends, after a crash (SIGABRT) or a clean stop.
        assert!(judge(ended(done(6), at(all, 10)), &two).is_ok());
        assert!(judge(ended(done(0), at(all, 10)), &two).is_ok());
        // Before it.
        let early = judge(ended(done(0), at(all - 1, 9)), &two).unwrap_err();
        assert!(early.to_string().contains("goes on to pulse 10"), "{early}");
        // Before it began: the server could not even read the recording.
        let never = judge(ended(done(72 << 8), None), &two).unwrap_err();
        assert!(never.to_string().contains("did not begin"), "{never}");
        // A Rust replay explicitly confirms a complete, matching end.
        // Old progress alone cannot attest to that.
        let mut host = recorded(Format::Two, true);
        host.session.format = RecordingFormat::HostV1;
        assert!(judge(ended(done(0), at(all, 10)), &host).is_err());
        assert!(judge(Outcome::End, &host).is_ok());
        // An old library does not say where it ended.
        let one = recorded(Format::One, false);
        let unknown = judge(ended(done(6), None), &one).unwrap_err();
        assert!(unknown.to_string().contains("not known"), "{unknown}");
        let diverged = Outcome::Diverged {
            pulse: 9,
            detail: "x".into(),
        };
        assert!(judge(diverged, &one).is_err());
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
            let made = Recording::prepare(
                dir,
                &dir.join("lib"),
                &dir.join("server"),
                &["-a", "-n"],
                Program::Linked,
            )
            .unwrap();
            fs::write(made.dir.join("1.rec"), file("", 0, b"")).unwrap();
            assert_eq!(made.next_part().unwrap(), made.dir.join("2.rec"));
        }
        // How the server ran, which a replay runs it with; or, for an older recording, what
        // the person says.
        let options = |no_passwords| Recorded::open(dir, Some("7"), no_passwords);
        assert_eq!(options(false).unwrap().options, ["-a", "-n"]);
        assert!(
            options(true).is_err(),
            "--no-passwords for a recording that says"
        );
        fs::remove_file(dir.join("recordings/7").join(OPTIONS)).unwrap();
        assert_eq!(options(false).unwrap().options, ["-a"]);
        assert_eq!(options(true).unwrap().options, ["-a", "-n"]);
        assert_eq!(runs(&dir.join("recordings")), [3, 4, 5, 6, 7]);
        let (run, part) = find(dir, None).unwrap();
        assert!(run.ends_with("7") && part.ends_with("7/1.rec"));
        assert!(find(dir, Some("4")).unwrap().1.ends_with("4/1.rec"));
        for bad in ["1", "4.2", "x", "4.x"] {
            assert!(find(dir, Some(bad)).is_err(), "{bad}");
        }
    }
}
