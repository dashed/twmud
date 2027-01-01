//! Rewinding the live game, and undoing that.
//!
//! Every few seconds the server forks a frozen copy of itself, with its own copy of
//! `lib/` (runner/native/timetravel.c). To rewind, `tw` freezes the server that players
//! are in, swaps `lib/` with the copy's directory, and wakes the copy, which goes on
//! exactly where it was, with the players that were connected then. The server that was
//! live stays frozen: it is the undo.
//!
//! Whoever owns the files at `lib/` is the live server, and the swap is one atomic
//! system call, so a crash at any point leaves one whole moment and never a mixture.
//! spec/timetravel.spock has the rules; each step here is an action there, and
//! `TW_TIMELINE_EVENTS=FILE` records them for `spock trace`.
//!
//! `DIR/timeline/` holds the files of frozen copies and is emptied at every start (what is
//! still being deleted is in `DIR/timeline.old.N/`).
//! `DIR/rewound/` holds those of an abandoned present, and `tw` never deletes them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod single;

use machine::recording::{
    launch::History,
    operator::{Reply, Request},
};
use single::{Progress, Single};

use crate::error::{Context, Error, Result};
use crate::memory;
use crate::replay::{Recording, private_dir};

/// How often a copy is made, unless asked otherwise.
pub const EVERY: Duration = Duration::from_secs(10);
/// How long the server gets to answer. It listens once per pulse, four times a second.
const PATIENCE: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(5);
const SOCKET: &str = "timeline.sock";

// ---- Processes ----------------------------------------------------------------------------

/// A server process: the one that `tw` started, or a copy that an earlier one forked.
pub struct Process {
    pid: u32,
    /// None for a copy, which is not our child: `exit` tells how it ended.
    child: Option<Child>,
    exit: Option<Exit>,
    ended: Option<ExitStatus>,
}

impl Process {
    pub fn started(child: Child) -> Process {
        Process {
            pid: child.id(),
            child: Some(child),
            exit: None,
            ended: None,
        }
    }

    /// Any process of this user, by its pid. Only on macOS.
    pub fn watch(pid: u32) -> io::Result<Process> {
        Ok(Process {
            pid,
            child: None,
            exit: Some(Exit::of(pid)?),
            ended: None,
        })
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// How it ended, or None while it runs. Asking again gives the same answer.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.ended.is_some() {
            return Ok(self.ended);
        }
        if let Some(child) = &mut self.child {
            self.ended = child.try_wait()?;
        } else if let Some(exit) = &self.exit {
            self.ended = exit.status()?;
        }
        Ok(self.ended)
    }

    /// Send `signal`, unless the process has ended: its pid may then be someone else's.
    pub fn signal(&mut self, signal: libc::c_int) {
        if matches!(self.try_wait(), Ok(None)) {
            // SAFETY: kill(2) on a server of ours that has not ended.
            unsafe { libc::kill(self.pid as libc::pid_t, signal) };
        }
    }

    fn ends_within(&mut self, patience: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < patience {
            if matches!(self.try_wait(), Ok(Some(_))) {
                return true;
            }
            thread::sleep(POLL);
        }
        false
    }

    fn kill(&mut self) {
        self.signal(libc::SIGKILL);
        self.ends_within(PATIENCE);
    }
}

/// A server can die after forking but before it tells us the pid.
/// Confirm the original group is empty before reporting a restart.
fn group_gone(group: u32) -> Result<()> {
    let start = Instant::now();
    let check = || {
        // SAFETY: Signal zero only checks for group membership.
        if unsafe { libc::kill(-(group as libc::pid_t), 0) } < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    };
    wait_for_group(group, check, || {
        if start.elapsed() >= PATIENCE {
            return false;
        }
        thread::sleep(POLL);
        true
    })
}

fn wait_for_group(
    group: u32,
    mut check: impl FnMut() -> io::Result<()>,
    mut wait: impl FnMut() -> bool,
) -> Result<()> {
    let mut reported = false;
    loop {
        if let Err(error) = check() {
            match error.raw_os_error() {
                Some(libc::ESRCH) => return Ok(()),
                // Darwin can still find the group but skip its last member
                // while it exits. EPERM can also persist. Only ESRCH
                // confirms absence, even after an inconclusive check.
                Some(libc::EINTR | libc::EPERM) if wait() => continue,
                _ => {
                    return Err(Error::msg(format!(
                        "checking server group {group}: {error}"
                    )));
                }
            }
        }
        if !reported {
            status!("waiting for the remaining processes in server group {group}");
            reported = true;
        }
        if !wait() {
            return Err(Error::msg(format!("server group {group} still present")));
        }
    }
}

/// How a process that is not our child ends. macOS reports the full wait status to any process
/// that may signal this one, not only to its parent.
#[cfg(target_os = "macos")]
struct Exit(std::os::fd::OwnedFd);

#[cfg(target_os = "macos")]
impl Exit {
    fn of(pid: u32) -> io::Result<Exit> {
        // SAFETY: kqueue(2) takes nothing and returns a new descriptor or -1.
        let queue = unsafe { libc::kqueue() };
        if queue < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `queue` was just opened and nothing else owns it.
        let queue = unsafe { std::os::fd::OwnedFd::from_raw_fd(queue) };
        set_close_on_exec(queue.as_raw_fd());
        // SAFETY: kevent is plain data, and one is passed.
        unsafe {
            let mut event: libc::kevent = std::mem::zeroed();
            event.ident = pid as libc::uintptr_t;
            event.filter = libc::EVFILT_PROC;
            event.flags = libc::EV_ADD | libc::EV_ONESHOT;
            event.fflags = libc::NOTE_EXIT | libc::NOTE_EXITSTATUS;
            let none = std::ptr::null_mut();
            if libc::kevent(queue.as_raw_fd(), &event, 1, none, 0, std::ptr::null()) < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(Exit(queue))
    }

    /// None while it runs. It is told only once.
    fn status(&self) -> io::Result<Option<ExitStatus>> {
        // SAFETY: both structs are plain data, and one event fits in `event`.
        unsafe {
            let mut event: libc::kevent = std::mem::zeroed();
            let now: libc::timespec = std::mem::zeroed();
            let none = std::ptr::null();
            match libc::kevent(self.0.as_raw_fd(), none, 0, &mut event, 1, &now) {
                -1 => Err(io::Error::last_os_error()),
                0 => Ok(None),
                _ => Ok(Some(std::os::unix::process::ExitStatusExt::from_raw(
                    event.data as i32,
                ))),
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
struct Exit;

#[cfg(not(target_os = "macos"))]
impl Exit {
    fn of(_pid: u32) -> io::Result<Exit> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn status(&self) -> io::Result<Option<ExitStatus>> {
        Ok(None)
    }
}

/// The library that all of this needs is written for macOS.
pub(crate) fn needs_macos() -> Result<()> {
    match cfg!(target_os = "macos") {
        true => Ok(()),
        false => Err(Error::msg("time travel needs macOS")),
    }
}

fn set_close_on_exec(fd: RawFd) {
    // SAFETY: only sets a flag on a descriptor that we own.
    unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
}

// ---- Talking to the server ----------------------------------------------------------------

struct Message {
    words: Vec<String>,
    passed: Option<UnixStream>,
}

/// The next line from `socket` and the descriptor sent with it, or None if there is none
/// yet. The other end being closed is an error.
fn receive(socket: &UnixStream) -> io::Result<Option<Message>> {
    let reply = take_reply(socket)?;
    if reply
        .as_ref()
        .is_some_and(|message| message.passed.is_some())
    {
        send(socket, "got")?; // only now does the server close its own
    }
    Ok(reply)
}

/// When the sender has already exited, there is nobody to acknowledge.
/// Its last reply can still own the only handle for a new copy.
fn take_reply(socket: &UnixStream) -> io::Result<Option<Message>> {
    let mut text = [0u8; 2048];
    let mut space = [0u64; 4];
    let mut passed = None;
    // SAFETY: the buffers outlive the call, and `space` is aligned for a cmsghdr and large
    // enough for one descriptor. The kernel sets msg_controllen to what it wrote.
    let n = unsafe {
        let mut part = libc::iovec {
            iov_base: text.as_mut_ptr().cast(),
            iov_len: text.len(),
        };
        let mut message: libc::msghdr = std::mem::zeroed();
        message.msg_iov = &mut part;
        message.msg_iovlen = 1;
        message.msg_control = space.as_mut_ptr().cast();
        message.msg_controllen = std::mem::size_of_val(&space) as _;
        let n = loop {
            let n = libc::recvmsg(socket.as_raw_fd(), &mut message, libc::MSG_DONTWAIT);
            if n >= 0 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                break n;
            }
        };
        if n > 0 {
            let header = libc::CMSG_FIRSTHDR(&message);
            if !header.is_null()
                && (*header).cmsg_level == libc::SOL_SOCKET
                && (*header).cmsg_type == libc::SCM_RIGHTS
            {
                let fd = libc::CMSG_DATA(header).cast::<RawFd>().read_unaligned();
                // A server started later must not hold it, or the copy never sees it close.
                set_close_on_exec(fd);
                passed = Some(UnixStream::from_raw_fd(fd));
            }
        }
        n
    };
    match n {
        0 => Err(io::ErrorKind::UnexpectedEof.into()),
        n if n < 0 => match io::Error::last_os_error() {
            e if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
            e => Err(e),
        },
        n => {
            let line = String::from_utf8_lossy(&text[..n as usize]);
            Ok(Some(Message {
                words: line.split_whitespace().map(str::to_owned).collect(),
                passed,
            }))
        }
    }
}

fn receive_within(socket: &UnixStream, patience: Duration) -> io::Result<Option<Message>> {
    let start = Instant::now();
    loop {
        if let Some(message) = receive(socket)? {
            return Ok(Some(message));
        }
        if start.elapsed() >= patience {
            return Ok(None);
        }
        thread::sleep(POLL);
    }
}

fn send(mut socket: &UnixStream, order: &str) -> io::Result<()> {
    socket.write_all(format!("{order}\n").as_bytes())
}

// ---- The timeline -------------------------------------------------------------------------

/// A frozen server and what it needs to run again.
struct Moment {
    name: Name,
    process: Process,
    /// It waits on the other end. When this closes, it exits.
    wake: UnixStream,
    /// Where its files are: under timeline/ until it has run, then under rewound/.
    files: PathBuf,
    /// Arrivals shared with the present. On either side of an undo,
    /// the same next number can belong to a different visitor.
    shared: u32,
    /// The time in the game, which a rewind sets back.
    game_time: Duration,
    /// Copies are numbered in the order they are taken. The undo has the number of the last
    /// copy before it froze.
    serial: u32,
    /// The event log has its end already.
    logged: bool,
}

/// A server's name in the event log: `p1`, `p2` and so on. Used again once it is gone.
type Name = usize;

pub struct Timeline {
    dir: PathBuf,
    lib: PathBuf,
    every: Duration,
    /// Of the live server. After a rewind it goes on in another file there.
    recording: Option<Recording>,
    listener: Option<UnixListener>,
    single: Option<Single>,
    /// To the live server, and its end until it has been started.
    control: Option<UnixStream>,
    theirs: Option<UnixStream>,
    /// The server has reached its game loop and listens.
    ready: bool,
    live: Name,
    /// Oldest first.
    copies: Vec<Moment>,
    undo: Option<Moment>,
    /// Told to go, and not gone yet.
    leaving: Vec<Moment>,
    /// The order that the server has not answered yet.
    asked: Option<Asked>,
    next_copy: Instant,
    serial: u32,
    /// The last copy before the last rewind or undo. The copies after it are of the line of
    /// time that the game is on, and of no other: an undo leaves them.
    line_began: u32,
    /// How far the game's clock is behind.
    behind: Duration,
    events: Events,
}

enum Asked {
    Copy(PathBuf),
    /// A freeze that came too late: wake the server as soon as it answers.
    GivenUp,
}

pub use machine::recording::To;
pub(crate) use machine::recording::format_ago;
use machine::recording::nearest;

impl Timeline {
    /// Prepare `dir` (the runtime directory, with the game's files in `lib`) and listen for
    /// `tw rewind`, with a copy `every` so often. The directory must be locked.
    ///
    /// `TW_TIMELINE_EVERY_MS` sets another interval, for tests that cannot wait 10 seconds.
    pub fn new(dir: &Path, lib: &Path, every: Duration) -> Result<Timeline> {
        needs_macos()?;
        let every = std::env::var("TW_TIMELINE_EVERY_MS")
            .ok()
            .and_then(|ms| ms.parse().ok())
            .map_or(every, Duration::from_millis);
        clear_copies(dir)?;
        private_dir(&dir.join("rewound"))?;
        let socket = dir.join(SOCKET);
        let _ = fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket)
            .and_then(|l| l.set_nonblocking(true).map(|()| l))
            .map_err(|e| status!("`tw rewind` will not work: {}: {e}", socket.display()))
            .ok();
        Ok(Timeline {
            dir: dir.to_owned(),
            lib: lib.to_owned(),
            every,
            recording: None,
            listener,
            single: None,
            control: None,
            theirs: None,
            ready: false,
            live: 1,
            copies: Vec::new(),
            undo: None,
            leaving: Vec::new(),
            asked: None,
            next_copy: Instant::now(),
            serial: 0,
            line_began: 0,
            behind: Duration::ZERO,
            events: Events::default(),
        })
    }

    pub(crate) fn attach_host(&mut self, command: &mut Command, history: &History) -> Result<()> {
        self.single = Some(Single::attach(command, history)?);
        self.next_copy = Instant::now() + self.every;
        Ok(())
    }

    /// Let the server that `command` starts take orders. Call [`Timeline::spawned`] after.
    /// `recording` is the one that this server makes, if any.
    pub fn attach(&mut self, command: &mut Command, recording: Option<Recording>) -> Result<()> {
        let (ours, theirs) = UnixStream::pair().context("making a socket for the server")?;
        let fd = theirs.as_raw_fd();
        command.env("TW_TIMELINE", fd.to_string());
        // SAFETY: runs between fork and exec, and calls only fcntl(2), which is
        // async-signal-safe. The descriptor then stays open across exec.
        unsafe {
            command.pre_exec(move || match libc::fcntl(fd, libc::F_SETFD, 0) {
                -1 => Err(io::Error::last_os_error()),
                _ => Ok(()),
            });
        }
        self.control = Some(ours);
        self.theirs = Some(theirs);
        self.ready = false;
        self.asked = None;
        self.behind = Duration::ZERO;
        self.recording = recording;
        Ok(())
    }

    /// The server has been started, and holds its own end.
    pub fn spawned(&mut self) {
        self.theirs = None;
    }

    /// Do what is due: make a copy, let old ones go, and answer `tw rewind` and
    /// `tw timeline`. Call it often. After a rewind, `live` is another process.
    pub fn tick(&mut self, live: &mut Process) {
        if let Some(single) = &mut self.single {
            match single.poll() {
                Progress::Waiting => return,
                // As after an exchange of native copies, make the
                // restored moment reachable again before the next list.
                Progress::Changed if single.copy() => {
                    self.next_copy = Instant::now() + self.every;
                    return;
                }
                Progress::Idle | Progress::Changed => {}
            }
            self.answer(live);
            if let Some(single) = &mut self.single
                && Instant::now() >= self.next_copy
                && single.copy()
            {
                self.next_copy = Instant::now() + self.every;
            }
            return;
        }
        self.listen_to_server(live);
        self.bury();
        if self.ready && self.asked.is_none() && Instant::now() >= self.next_copy {
            self.next_copy = Instant::now() + self.every;
            self.serial += 1;
            let files = self.dir.join(format!("timeline/{}", self.serial));
            self.order(&format!("copy {}", files.display()));
            self.asked = Some(Asked::Copy(files));
        }
        self.answer(live);
    }

    /// The memory that the frozen copies use, beside what they share with the live server.
    pub fn footprint(&self) -> u64 {
        self.frozen()
            .filter_map(|m| memory::footprint(m.process.pid))
            .sum()
    }

    /// Only a new measurement below the ceiling allows more automatic
    /// snapshots. A short sample interval must not refill the queue.
    pub(crate) fn room_again(&mut self) {
        if let Some(single) = &mut self.single {
            single.room_again();
        }
    }

    /// The oldest copy, then the undo, then any temporary input history.
    pub fn shed(&mut self) -> bool {
        if let Some(single) = &mut self.single {
            return single.shed();
        }
        let oldest = match self.copies.is_empty() {
            false => Some(self.copies.remove(0)),
            true => self.undo.take(),
        };
        oldest.map(|m| self.let_go(m)).is_some()
    }

    /// Stop issuing orders. Do not call [`Timeline::tick`] after this.
    pub fn stop(&mut self) {
        self.single = None;
        // A late freeze must wake on EOF. A copy does not wait for
        // a reply. Keep the receiver until we can account for its child.
        if !matches!(self.asked, Some(Asked::Copy(_))) {
            self.control = None;
        }
    }

    /// The live server has ended, and so has every copy when this returns: they hold its
    /// ports and the lock.
    pub fn end(&mut self, live: &Process, group: u32) -> Result<()> {
        self.single = None;
        // Stop and a new snapshot can cross in flight. Once the live
        // process has exited there can be no later reply. Take any
        // final copy before draining all the frozen processes.
        if matches!(self.asked, Some(Asked::Copy(_)))
            && let Some(control) = self.control.take()
            && let Ok(Some(message)) = take_reply(&control)
        {
            self.answered(message, live);
        }
        self.control = None;
        if self.ready {
            self.log("dies", &[self.live]);
            self.log("server_is_gone", &[]);
        }
        let waiting = self.copies.drain(..).chain(self.undo.take());
        let mut waiting: Vec<(Name, Process)> = waiting
            .map(|m| {
                // An orderly stop is distinct from losing the launcher.
                // A discarded copy must never return to the game.
                let _ = send(&m.wake, "!");
                (m.name, m.process)
            })
            .collect();
        // Their `wake` is closed now. The ones in `leaving` have been told already.
        for (_, process) in &mut waiting {
            if !process.ends_within(Duration::from_secs(2)) {
                process.kill();
            }
        }
        for mut moment in std::mem::take(&mut self.leaving) {
            if !moment.process.ends_within(Duration::from_secs(2)) {
                moment.process.kill();
            }
        }
        group_gone(group)?;
        for (name, _) in waiting {
            self.log("socket_closes", &[name]);
        }
        if self.ready {
            self.log("restart", &[]);
        }
        self.ready = false;
        self.asked = None;
        if let Err(e) = clear_copies(&self.dir) {
            status!("no more rewinding: {e}");
        }
        Ok(())
    }

    fn frozen(&self) -> impl Iterator<Item = &Moment> {
        self.copies.iter().chain(&self.undo).chain(&self.leaving)
    }

    fn game_time(&self) -> Duration {
        real_time().saturating_sub(self.behind)
    }

    fn order(&mut self, order: &str) {
        if let Some(control) = &self.control
            && let Err(e) = send(control, order)
        {
            status!("no more rewinding: the server does not listen: {e}");
            self.ready = false;
        }
    }

    /// Without waiting: is there an answer?
    fn listen_to_server(&mut self, live: &Process) {
        let Some(control) = &self.control else { return };
        match receive(control) {
            Ok(Some(message)) => self.answered(message, live),
            Ok(None) => {}
            Err(_) => {
                self.control = None;
                self.ready = false;
            }
        }
    }

    fn answered(&mut self, message: Message, live: &Process) {
        let words: Vec<&str> = message.words.iter().map(String::as_str).collect();
        match (words.as_slice(), message.passed) {
            (["ready", _, number], _) => {
                self.ready = true;
                self.next_copy = Instant::now();
                self.events.begin();
                self.live = self.events.name(number.parse().unwrap_or(0));
                self.log("init", &[]);
            }
            (["copied", pid, number, connections, _], Some(wake)) => {
                let Some(Asked::Copy(files)) = self.asked.take() else {
                    return;
                };
                let forked = Process::watch(pid.parse().unwrap_or(0));
                let Ok(process) = forked else { return }; // it is gone already
                let copy = Moment {
                    name: self.events.name(number.parse().unwrap_or(0)),
                    process,
                    wake,
                    files,
                    shared: connections.parse().unwrap_or(0),
                    game_time: self.game_time(),
                    serial: self.serial,
                    logged: false,
                };
                self.log("snapshot", &[self.live, copy.name]);
                self.copies.push(copy);
                self.thin();
            }
            (["frozen", ..], Some(wake)) => {
                // Too late for the rewind that asked. It still owns lib/, so it goes on.
                self.asked = None;
                let running = send(&wake, "run -").and_then(|()| receive_within(&wake, PATIENCE));
                if !matches!(running, Ok(Some(_))) {
                    status!("the server (pid {}) did not go on", live.pid);
                }
                self.log("returned", &[]);
            }
            (["failed", why @ ..], _) => {
                status!("no copy for rewinding: {}", why.join(" "));
                if let Some(Asked::Copy(files)) = self.asked.take() {
                    remove_in_background(files);
                }
            }
            _ => status!("the server said {:?}", message.words.join(" ")),
        }
    }

    /// Let copies go that are too close together for their age.
    fn thin(&mut self) {
        let now = self.game_time();
        let times: Vec<Duration> = self.copies.iter().map(|c| c.game_time).collect();
        for i in crowded(&times, now).into_iter().rev() {
            let copy = self.copies.remove(i);
            self.let_go(copy);
        }
    }

    fn let_go(&mut self, moment: Moment) {
        self.log("drop_copy", &[moment.name]);
        // Closing our end would do; this also says so while the moment is still in `leaving`.
        let _ = moment.wake.shutdown(std::net::Shutdown::Both);
        self.leaving.push(moment);
    }

    /// Deal with the files of copies that have ended, whoever ended them.
    fn bury(&mut self) {
        let mut gone = Vec::new();
        let ended = |m: &mut Moment| matches!(m.process.try_wait(), Ok(Some(_)));
        gone.extend(self.copies.extract_if(.., ended));
        gone.extend(self.undo.take_if(ended));
        for moment in gone.iter().filter(|m| !m.logged) {
            self.log("dies", &[moment.name]);
        }
        gone.extend(self.leaving.extract_if(.., ended));
        for moment in gone {
            self.log("clear", &[moment.name]);
            self.events.forget(moment.name);
            if moment.files.starts_with(self.dir.join("timeline")) {
                remove_in_background(moment.files);
            }
        }
    }

    // ---- Rewinding ------------------------------------------------------------------------

    /// Go back, and say what happened. On an error the game goes on as it was.
    fn rewind(&mut self, live: &mut Process, to: To) -> Result<String> {
        if !self.ready {
            return Err(Error::msg("the server is not ready yet"));
        }
        let start = Instant::now();
        while self.asked.is_some() && start.elapsed() < PATIENCE {
            self.listen_to_server(live);
            thread::sleep(POLL);
        }
        if self.asked.is_some() {
            return Err(Error::msg("the server does not answer; it may be stuck"));
        }
        let now = self.game_time();
        let mut past = match to {
            To::Undo => self
                .undo
                .take()
                .ok_or_else(|| Error::msg("there is no rewind to undo"))?,
            To::Ago(ago) => {
                let times: Vec<Duration> = self.copies.iter().map(|c| c.game_time).collect();
                let i = nearest(&times, now, ago).map_err(Error::msg)?;
                self.copies.remove(i)
            }
        };
        let elapsed = now.saturating_sub(past.game_time);
        let text = to.players(elapsed);

        let present = match self.exchange(live, &mut past, now, &text) {
            Ok(present) => present,
            Err(e) => {
                // Still frozen, or gone; `bury` finds out.
                match to {
                    To::Undo => self.undo = Some(past),
                    To::Ago(_) => {
                        self.copies.push(past);
                        self.copies.sort_by_key(|c| c.game_time);
                    }
                }
                return Err(e);
            }
        };

        // Copies of the future that is now abandoned. The undo is the way back to it. After an
        // undo, those are the copies taken since the rewind: the game's clock went back then,
        // so they may be older than the undo, but they are of the line of time that it leaves.
        let since = match to {
            To::Ago(_) => past.serial,
            To::Undo => self.line_began,
        };
        let abandoned = self.copies.extract_if(.., |c| c.serial > since);
        for copy in abandoned.collect::<Vec<_>>() {
            self.let_go(copy);
        }
        if let Some(older) = self.undo.replace(present) {
            self.let_go(older);
        }
        self.line_began = self.serial;
        self.behind = real_time().saturating_sub(past.game_time);
        self.next_copy = Instant::now(); // so that this moment can be reached again
        Ok(to.supervisor(elapsed))
    }

    /// Swap the live server with `past`, and return it frozen.
    fn exchange(
        &mut self,
        live: &mut Process,
        past: &mut Moment,
        now: Duration,
        text: &str,
    ) -> Result<Moment> {
        // Find an unused name before either the game or its files move.
        let recording = match &self.recording {
            Some(recording) => recording.next_part()?.display().to_string(),
            None => "-".to_owned(),
        };

        // 1. Freeze the present.
        self.log("rewind", &[past.name]);
        self.order(&format!(
            "freeze {} {}",
            past.shared,
            machine::recording::TOO_LATE
        ));
        let answer = match &self.control {
            Some(control) => receive_within(control, PATIENCE)?,
            None => None,
        };
        let wake = match answer {
            Some(Message {
                words,
                passed: Some(wake),
            }) if words[0] == "frozen" => wake,
            Some(message) => {
                self.log("give_up_on_present", &[]);
                self.log("returned", &[]);
                return Err(Error::msg(message.words.join(" ")));
            }
            None => {
                self.log("give_up_on_present", &[]);
                self.asked = Some(Asked::GivenUp);
                return Err(Error::msg("the server does not answer; it may be stuck"));
            }
        };

        // 2. Swap the files. First move the past's out of timeline/, which is emptied at every
        // start: this directory will hold the present's.
        let shelved = self.shelve(past).and_then(|()| {
            swap(&self.lib, &past.files).context("swapping the game's files with the copy's")
        });
        if let Err(e) = shelved {
            self.log("give_up_on_present", &[]);
            self.wake_again(&wake);
            return Err(e);
        }
        self.log("swap", &[]);

        // 3. Wake the past.
        self.log("wake", &[]);
        let answer = send(&past.wake, &format!("run {recording} {text}"))
            .and_then(|()| receive_within(&past.wake, PATIENCE));
        let problem = match answer {
            Ok(Some(m)) if m.words[0] == "running" => None,
            Ok(Some(m)) => Some(m.words[1..].join(" ")),
            Ok(None) => Some("it does not answer".to_owned()),
            Err(e) => {
                past.process.ends_within(Duration::from_millis(500));
                Some(match past.process.try_wait() {
                    Ok(Some(status)) => format!("it has died, {status}"),
                    _ => format!("it does not listen, {e}"),
                })
            }
        };

        // 4. If it does not run, go back to the present. Make sure of the past first, because
        // there must never be two live servers.
        if let Some(problem) = problem {
            if matches!(past.process.try_wait(), Ok(None)) {
                self.log("give_up_on_past", &[]);
                past.process.kill();
            } else {
                self.log("dies", &[past.name]);
            }
            past.logged = true;
            swap(&self.lib, &past.files).context(format_args!(
                "the copy cannot run ({problem}), and swapping the files back failed; \
                 the game's files are in {}",
                past.files.display()
            ))?;
            self.log("past_is_gone", &[]);
            self.wake_again(&wake);
            return Err(Error::msg(format!("the copy cannot run: {problem}")));
        }

        let process = std::mem::replace(
            live,
            Process {
                pid: past.process.pid,
                child: past.process.child.take(),
                exit: past.process.exit.take(),
                ended: None,
            },
        );
        let present = Moment {
            name: std::mem::replace(&mut self.live, past.name),
            process,
            wake,
            files: past.files.clone(),
            shared: past.shared,
            game_time: now,
            serial: self.serial,
            logged: false,
        };
        self.log("arrive", &[]);
        Ok(present)
    }

    fn wake_again(&mut self, wake: &UnixStream) {
        let answer = send(wake, "run -").and_then(|()| receive_within(wake, PATIENCE));
        match answer {
            Ok(Some(_)) => self.log("returned", &[]),
            _ => status!("the server did not go on after the failed rewind"),
        }
    }

    /// Move the files of a copy that never ran to rewound/.
    fn shelve(&self, moment: &mut Moment) -> Result<()> {
        let rewound = self.dir.join("rewound");
        if moment.files.starts_with(&rewound) {
            return Ok(());
        }
        let stamp = real_time().as_secs();
        let to = machine::install::timeline::next_name(&rewound, stamp)?;
        fs::rename(&moment.files, &to).context(format_args!("creating {}", to.display()))?;
        moment.files = to;
        Ok(())
    }

    // ---- Requests from `tw timeline` and `tw rewind` ---------------------------------------

    fn answer(&mut self, live: &mut Process) {
        let Some(listener) = &self.listener else {
            return;
        };
        let Ok((mut client, _)) = listener.accept() else {
            return;
        };
        let _ = client.set_nonblocking(false);
        let _ = client.set_read_timeout(Some(Duration::from_millis(300)));
        let mut request = [0u8; 64];
        let n = client.read(&mut request).unwrap_or(0);
        let request = String::from_utf8_lossy(&request[..n]);
        let question = match Request::from_client(&request) {
            Ok(which) => which,
            Err(why) => return tell(client, false, Err(why)),
        };
        if let Some(single) = &mut self.single {
            return single.request(client, question);
        }
        let answer = match question {
            Request::List => Ok(self.describe()),
            Request::Change(to) => self.rewind(live, to).map_err(|why| why.to_string()),
            Request::Shed | Request::Keep => Err("unknown request".into()),
        };
        tell(client, question == Request::List, answer);
    }

    fn describe(&self) -> String {
        let now = self.game_time();
        let line = |m: &Moment| {
            let memory = memory::footprint(m.process.pid).unwrap_or(0) as f64 / (1 << 20) as f64;
            let ago = format_ago(now.saturating_sub(m.game_time));
            format!("{ago:>14} ago   {memory:5.1} MB")
        };
        let mut text = machine::recording::heading(self.copies.len());
        for copy in self.copies.iter().rev() {
            text += &line(copy);
            text.push('\n');
        }
        if let Some(undo) = &self.undo {
            let memory = memory::footprint(undo.process.pid).unwrap_or(0) as f64 / (1 << 20) as f64;
            let _ = writeln!(text, "{:>18}   {memory:5.1} MB", "undo last rewind");
        }
        text
    }

    fn log(&mut self, action: &str, args: &[Name]) {
        self.events
            .write(&self.dir, &self.lib, self.live, action, args);
    }
}

fn tell(mut client: UnixStream, list: bool, answer: Reply) {
    if !list {
        match &answer {
            Ok(text) => status!("{text}"),
            Err(e) => status!("no rewind: {e}"),
        }
    }
    let _ = match answer {
        Ok(text) => write!(client, "ok {text}"),
        Err(e) => write!(client, "no {e}"),
    };
}

fn real_time() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

use machine::recording::exchange as swap;

/// Delete a directory without making the game wait.
fn remove_in_background(dir: PathBuf) {
    thread::spawn(move || fs::remove_dir_all(&dir));
}

/// Make `dir/timeline` empty. Deleting many copies takes seconds, and the next server makes new
/// ones before that is done, so the old ones are first moved out of its way. What is left when
/// `tw` ends is deleted at the next start.
fn clear_copies(dir: &Path) -> Result<()> {
    const OLD: &str = "timeline.old.";
    let copies = dir.join("timeline");
    if copies.exists() {
        let unused = (0..)
            .map(|n| dir.join(format!("{OLD}{n}")))
            .find(|p| !p.exists())
            .expect("an unused number");
        fs::rename(&copies, &unused).context(format_args!("clearing {}", copies.display()))?;
    }
    private_dir(&copies)?;
    for entry in fs::read_dir(dir)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with(OLD) {
            remove_in_background(entry.path());
        }
    }
    Ok(())
}

// ---- Which moments to keep ----------------------------------------------------------------

use machine::recording::crowded;

/// `90`, `90s`, `5m`, `1h`, `1m30s`.
pub fn parse_ago(text: &str) -> std::result::Result<Duration, String> {
    let wrong = || format!("{text:?} is not a time such as 30s, 5m or 1h");
    let mut total: u64 = 0;
    let mut number = String::new();
    for c in text.trim().chars() {
        if c.is_ascii_digit() {
            number.push(c);
            continue;
        }
        let unit = match c.to_ascii_lowercase() {
            's' => 1,
            'm' => 60,
            'h' => 3600,
            _ => return Err(wrong()),
        };
        let n: u64 = number.parse().map_err(|_| wrong())?;
        total = n
            .checked_mul(unit)
            .and_then(|n| total.checked_add(n))
            .ok_or_else(wrong)?;
        number.clear();
    }
    if !number.is_empty() {
        let n: u64 = number.parse().map_err(|_| wrong())?;
        total = total.checked_add(n).ok_or_else(wrong)?;
    } else if total == 0 && !text.contains('0') {
        return Err(wrong());
    }
    Ok(Duration::from_secs(total))
}

// ---- The other side: `tw timeline` and `tw rewind` ----------------------------------------

/// Ask the `tw` that runs the server in `dir`, and print its answer.
pub fn ask(dir: &Path, request: &str) -> Result<ExitCode> {
    needs_macos()?;
    let socket = dir.join(SOCKET);
    let mut tw = UnixStream::connect(&socket).map_err(|_| {
        Error::msg(format!(
            "no server that can be rewound is running in {}",
            dir.display()
        ))
    })?;
    tw.write_all(request.as_bytes())?;
    let mut answer = String::new();
    tw.read_to_string(&mut answer)?;
    match answer.split_once(' ') {
        Some(("ok", text)) => {
            println!("{}", text.trim_end());
            Ok(ExitCode::SUCCESS)
        }
        Some((_, why)) => Err(Error::msg(why)),
        None => Err(Error::msg("tw did not answer")),
    }
}

pub fn list(dir: &Path) -> Result<ExitCode> {
    ask(dir, "list")
}

pub fn rewind(dir: &Path, to: To) -> Result<ExitCode> {
    match to {
        To::Undo => ask(dir, "undo"),
        To::Ago(ago) => ask(dir, &format!("ago {}", ago.as_secs())),
    }
}

// ---- The event log, for spock trace -------------------------------------------------------

/// Writes one line per step, as `spock trace spec/timetravel_trace.slow FILE`
/// reads it. After each step it looks up where each server's files are by inode number, so
/// a line says what happened to the disk and not what `tw` meant to do.
#[derive(Default)]
struct Events {
    file: Option<File>,
    run: u32,
    /// The inode of each server's own lib/, by name.
    known: BTreeMap<Name, u64>,
}

impl Events {
    /// A new server: `FILE`, then `FILE.2` and so on.
    fn begin(&mut self) {
        self.known.clear();
        self.run += 1;
        self.file = std::env::var_os("TW_TIMELINE_EVENTS").and_then(|path| {
            let mut path = PathBuf::from(path).into_os_string();
            if self.run > 1 {
                path.push(format!(".{}", self.run));
            }
            OpenOptions::new().create(true).append(true).open(path).ok()
        });
    }

    fn name(&mut self, inode: u64) -> Name {
        let name = (1..).find(|n| !self.known.contains_key(n)).unwrap_or(0);
        self.known.insert(name, inode);
        name
    }

    fn forget(&mut self, name: Name) {
        self.known.remove(&name);
    }

    fn write(&mut self, dir: &Path, lib: &Path, live: Name, action: &str, args: &[Name]) {
        let Some(file) = &mut self.file else { return };
        let mut line = String::from("{");
        if action != "init" {
            let args: Vec<String> = args.iter().map(|n| format!("\"p{n}\"")).collect();
            let _ = write!(
                line,
                "\"action\":\"{action}\",\"args\":[{}],",
                args.join(",")
            );
        }
        let _ = write!(line, "\"state\":{{\"live\":\"p{live}\"");
        let mut places = BTreeMap::new();
        let mut note = |path: &Path, place| {
            if let Ok(found) = fs::metadata(path) {
                places.insert(found.ino(), place);
            }
        };
        note(lib, "Lib");
        for (parent, place) in [("timeline", "Timeline"), ("rewound", "Rewound")] {
            for entry in fs::read_dir(dir.join(parent))
                .into_iter()
                .flatten()
                .flatten()
            {
                note(&entry.path(), place);
            }
        }
        for (name, inode) in &self.known {
            if action == "clear" && args == [*name] {
                continue;
            }
            let place = places.get(inode).unwrap_or(&"Nowhere");
            let _ = write!(line, ",\"trees[p{name}].at\":\"{place}\"");
        }
        line.push_str("}}\n");
        let _ = file.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    use std::os::unix::process::ExitStatusExt;

    const fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn only_a_missing_group_allows_restart() {
        use libc::{EINTR, EINVAL, EPERM, ESRCH};

        fn observed(answers: &[i32], retries: usize) -> Result<()> {
            let mut replies = answers.iter().copied();
            let check = || match replies.next().expect("checked again without a retry") {
                0 => Ok(()),
                errno => Err(io::Error::from_raw_os_error(errno)),
            };
            let mut waits = 0;
            let ended = wait_for_group(42, check, || {
                waits += 1;
                waits <= retries
            });
            assert_eq!(replies.next(), None, "stopped before the last observation");
            ended
        }

        assert!(observed(&[EPERM], 0).is_err(), "unconfirmed restart");
        observed(&[0, EPERM, EINTR, ESRCH], 3).unwrap();
        observed(&[EPERM, 0, ESRCH], 2).unwrap();
        let denied = observed(&[EPERM, EPERM], 1).unwrap_err();
        assert!(
            denied
                .to_string()
                .contains(&io::Error::from_raw_os_error(EPERM).to_string())
        );
        assert!(observed(&[0, 0], 1).is_err());
        assert!(observed(&[EINVAL], 1).is_err());
    }

    /// Two hours of play with a copy every 10 s: there is always one near any moment of the
    /// last hour, and never many.
    #[test]
    fn keeps_few_copies_and_no_large_gaps() {
        let mut times: Vec<Duration> = Vec::new();
        for now in (1_000_000..1_007_200).step_by(10).map(s) {
            times.push(now);
            for i in crowded(&times, now).into_iter().rev() {
                times.remove(i);
            }
            assert!(times.len() <= 40, "{} copies", times.len());
            let played = now.as_secs() - 1_000_000;
            for (ago, off_by) in [(30, 10), (100, 10), (300, 60), (840, 60), (3000, 300)] {
                if played > ago + off_by {
                    let i = nearest(&times, now, s(ago)).unwrap();
                    let got = (now - times[i]).as_secs();
                    assert!(
                        got.abs_diff(ago) <= off_by,
                        "{got} s for {ago} s, {played} s in"
                    );
                }
            }
        }
    }

    #[test]
    fn refuses_what_is_too_long_ago() {
        assert!(nearest(&[], s(100), s(5)).is_err());
        let times = [s(100), s(110), s(120)];
        assert_eq!(nearest(&times, s(121), s(0)), Ok(2));
        assert_eq!(nearest(&times, s(121), s(12)), Ok(1));
        assert_eq!(nearest(&times, s(121), s(60)), Ok(0));
        let e = nearest(&times, s(121), s(600)).unwrap_err();
        assert!(e.contains("21 seconds"), "{e}");
    }

    #[test]
    fn times() {
        for (text, seconds) in [
            ("90", 90),
            ("90s", 90),
            ("5m", 300),
            ("1h", 3600),
            ("1m30s", 90),
            ("0", 0),
        ] {
            assert_eq!(parse_ago(text), Ok(s(seconds)), "{text}");
        }
        for text in ["", "m", "5 m", "-5", "5d", "99999999999999999999h", "s"] {
            assert!(parse_ago(text).is_err(), "{text:?}");
        }
        assert_eq!(format_ago(s(1)), "1 second");
        assert_eq!(format_ago(s(300)), "5 minutes");
        assert_eq!(format_ago(s(200)), "3 min 20 s");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn learns_how_a_process_that_is_not_its_child_ended() {
        for (script, code, signal) in [
            ("exit 52", Some(52), None),
            ("exec sh -c 'kill -9 $$'", None, Some(9)),
        ] {
            // The shell prints the pid of its own child, which outlives it.
            let out = Command::new("/bin/sh")
                .args([
                    "-c",
                    &format!("(sleep 0.3; {script}) >/dev/null 2>&1 & echo $!"),
                ])
                .output()
                .unwrap();
            let pid = String::from_utf8(out.stdout)
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            let mut process = Process::watch(pid).unwrap();
            assert_eq!(process.try_wait().unwrap(), None);
            assert!(process.ends_within(s(5)));
            let status = process.try_wait().unwrap().unwrap();
            assert_eq!((status.code(), status.signal()), (code, signal));
        }
        assert!(Process::watch(999_999_999).is_err());
    }
}
