//! Turning SIGINT/SIGTERM/SIGHUP into something the main loop can check: a counter,
//! plus an optional self-pipe so a `poll(2)` loop wakes up.
//!
//! The handler only does async-signal-safe work (atomics and `write(2)`), so cleanup
//! such as restoring the terminal or stopping the server happens on the normal path.

use std::io;
use std::os::fd::{FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};

pub use libc::{SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGUSR2};

static LAST: AtomicI32 = AtomicI32::new(0);
static RECEIVED: AtomicUsize = AtomicUsize::new(0);
static WAKE_FD: AtomicI32 = AtomicI32::new(-1);

#[cfg(target_os = "macos")]
fn errno_location() -> *mut libc::c_int {
    // SAFETY: always returns this thread's errno slot.
    unsafe { libc::__error() }
}

#[cfg(not(target_os = "macos"))]
fn errno_location() -> *mut libc::c_int {
    // SAFETY: always returns this thread's errno slot.
    unsafe { libc::__errno_location() }
}

extern "C" fn on_signal(signal: libc::c_int) {
    LAST.store(signal, Ordering::SeqCst);
    RECEIVED.fetch_add(1, Ordering::SeqCst);
    let fd = WAKE_FD.load(Ordering::SeqCst);
    if fd >= 0 {
        // write(2) may change errno under the code we interrupted; put it back.
        let errno = errno_location();
        // SAFETY: errno_location is valid for this thread; write is async-signal-safe
        // and the pipe is non-blocking, so a full pipe cannot hang the handler.
        unsafe {
            let saved = *errno;
            libc::write(fd, b"!".as_ptr().cast(), 1);
            *errno = saved;
        }
    }
}

/// Route `signals` to the counter (and the wake pipe, if one was made).
pub fn install(signals: &[libc::c_int]) -> io::Result<()> {
    signals
        .iter()
        .try_for_each(|&sig| handle(sig, on_signal, libc::SA_RESTART))
}

/// `handler` does only what is safe in one, such as to store in an atomic.
fn handle(
    sig: libc::c_int,
    handler: extern "C" fn(libc::c_int),
    flags: libc::c_int,
) -> io::Result<()> {
    // SAFETY: sigaction is zeroable plain data; the handlers here are async-signal-safe.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = handler as *const () as libc::sighandler_t;
        action.sa_flags = flags;
        libc::sigemptyset(&mut action.sa_mask);
        match libc::sigaction(sig, &action, std::ptr::null_mut()) {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

static ALARM: AtomicBool = AtomicBool::new(false);

extern "C" fn on_alarm(_: libc::c_int) {
    ALARM.store(true, Ordering::SeqCst);
}

/// Alarms do not request an end and never touch the stop counter.
pub fn hear_alarm() -> io::Result<()> {
    handle(libc::SIGALRM, on_alarm, libc::SA_RESTART)
}

pub fn take_alarm() -> bool {
    ALARM.swap(false, Ordering::SeqCst)
}

static ABORTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_abort(_: libc::c_int) {
    ABORTED.store(true, Ordering::SeqCst);
}

/// The first SIGABRT from somebody else does not end this program, but [`aborted`] says that it came. If
/// it hears nothing any more, a second one ends it. An `abort` of its own ends it as before.
pub fn hear_abort() -> io::Result<()> {
    let flags = libc::SA_RESTART | libc::SA_RESETHAND;
    handle(libc::SIGABRT, on_abort, flags)
}

pub fn aborted() -> bool {
    ABORTED.load(Ordering::SeqCst)
}

/// The most recent request to stop, or zero before the first.
pub fn last() -> i32 {
    LAST.load(Ordering::SeqCst)
}

/// How many handled signals have arrived since start.
pub fn received() -> usize {
    RECEIVED.load(Ordering::SeqCst)
}

/// A pipe whose read end becomes readable whenever a handled signal arrives.
pub fn wake_pipe() -> io::Result<OwnedFd> {
    let mut fds = [0; 2];
    // SAFETY: fds has room for the two descriptors pipe(2) writes.
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: pipe(2) just returned these descriptors and nothing else owns them.
    let (read, write) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    for fd in [fds[0], fds[1]] {
        // SAFETY: plain fcntl calls on descriptors we own.
        unsafe {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK);
        }
    }
    // The handler may write to this descriptor until the process exits.
    WAKE_FD.store(std::os::fd::IntoRawFd::into_raw_fd(write), Ordering::SeqCst);
    Ok(read)
}

/// Stop only the replay asking for a debugger, before its selected pulse.
pub fn pause_replay() -> io::Result<()> {
    // SAFETY: this is a valid signal number for the calling process.
    match unsafe { libc::raise(libc::SIGSTOP) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}
