//! What a new process writes about itself, with its own pid, between fork(2) and exec(3).
//!
//! `tw` learns the pid of its server when the server already runs. If it is killed before it
//! has written the pid down, a server runs that nothing names. So the new process does it.

use std::io;
use std::os::fd::RawFd;

/// The digits of the largest pid.
const DIGITS: usize = 10;

/// A text around the pid of whichever process asks for it.
pub(crate) struct OwnPid {
    text: Vec<u8>,
    before: usize,
    after: Vec<u8>,
}

impl OwnPid {
    pub(crate) fn new(before: &str, after: &str) -> OwnPid {
        let mut text = Vec::with_capacity(before.len() + DIGITS + after.len());
        text.extend_from_slice(before.as_bytes());
        OwnPid {
            text,
            before: before.len(),
            after: after.as_bytes().to_vec(),
        }
    }

    /// The text with this process's pid. Async-signal-safe: it fits in what `new` allocated.
    fn text(&mut self) -> &[u8] {
        let mut digits = [0; DIGITS];
        let mut first = DIGITS;
        let mut rest = std::process::id();
        loop {
            first -= 1;
            digits[first] = b'0' + (rest % 10) as u8;
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        self.text.truncate(self.before);
        self.text.extend_from_slice(&digits[first..]);
        self.text.extend_from_slice(&self.after);
        &self.text
    }

    /// Write it to `fd` with one write(2), at `offset` or else where the file's next write
    /// goes. Async-signal-safe.
    pub(crate) fn write(&mut self, fd: RawFd, offset: Option<usize>) -> io::Result<()> {
        let text = self.text();
        // SAFETY: both read `text.len()` bytes from `text`, and fail if `fd` is not open.
        let written = unsafe {
            match offset {
                Some(at) => libc::pwrite(fd, text.as_ptr().cast(), text.len(), at as libc::off_t),
                None => libc::write(fd, text.as_ptr().cast(), text.len()),
            }
        };
        match written {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pid_goes_between_and_nothing_is_allocated() {
        let mut own = OwnPid::new("server ", "\n");
        let allocated = (own.text.as_ptr(), own.text.capacity());
        let expected = format!("server {}\n", std::process::id());
        for _ in 0..2 {
            assert_eq!(own.text(), expected.as_bytes());
        }
        assert_eq!((own.text.as_ptr(), own.text.capacity()), allocated);
        assert_eq!(u32::MAX.to_string().len(), DIGITS);
    }
}
