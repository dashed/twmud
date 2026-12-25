//! Turning SIGINT/SIGTERM/SIGHUP into something the main loop can check: a counter,
//! plus an optional self-pipe so a `poll(2)` loop wakes up.
//!
//! The handler only does async-signal-safe work (atomics and `write(2)`), so cleanup
//! such as restoring the terminal or stopping the server happens on the normal path.

use std::io;
use std::os::fd::{FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

pub use libc::{SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGUSR2};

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

extern "C" fn on_signal(_: libc::c_int) {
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
    for &sig in signals {
        // SAFETY: sigaction is zeroable plain data; the handler is async-signal-safe.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_signal as *const () as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            if libc::sigaction(sig, &action, std::ptr::null_mut()) != 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    Ok(())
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
