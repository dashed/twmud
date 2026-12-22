//! Switching the terminal's local echo off for password prompts, and putting the
//! terminal back the way it was when the guard is dropped.

use std::io;
use std::os::fd::RawFd;

/// Owns the terminal on stdin while connected. Dropping it restores the original
/// settings, which covers returns, `?` errors and panics (panics unwind by default).
/// Signals reach it the same way: the handler only sets a flag and the loop returns.
pub struct Terminal {
    fd: RawFd,
    original: libc::termios,
}

impl Terminal {
    /// `None` when stdin is not a terminal (piped input), where there is no echo to manage.
    pub fn stdin() -> io::Result<Option<Terminal>> {
        let fd = libc::STDIN_FILENO;
        // SAFETY: isatty only inspects the descriptor.
        if unsafe { libc::isatty(fd) } != 1 {
            return Ok(None);
        }
        // SAFETY: termios is plain data and tcgetattr fills it in.
        let mut original: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(fd, &mut original) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Some(Terminal { fd, original }))
    }

    /// Echo off hides typed characters; echo on returns to the user's own settings.
    pub fn set_echo(&self, on: bool) -> io::Result<()> {
        let mut settings = self.original;
        if !on {
            settings.c_lflag &= !libc::ECHO;
        }
        self.apply(&settings)
    }

    fn apply(&self, settings: &libc::termios) -> io::Result<()> {
        // TCSANOW rather than TCSAFLUSH so typed-ahead input is not thrown away.
        // SAFETY: settings is a valid termios for this descriptor.
        if unsafe { libc::tcsetattr(self.fd, libc::TCSANOW, settings) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.apply(&self.original);
    }
}
