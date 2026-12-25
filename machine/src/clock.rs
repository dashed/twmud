//! Times as the C library writes them where the machine is, and the time of the processor.

use std::time::Duration;

/// A time in seconds since 1970, as `ctime` writes it, without the end of the line. Empty if the
/// library has no text for it.
pub fn ctime(seconds: i64) -> Vec<u8> {
    let mut text = [0; 26];
    // SAFETY: the library writes 26 bytes at most, and it is told where.
    let written = unsafe { libc::ctime_r(&raw const seconds, text.as_mut_ptr().cast()) };
    if written.is_null() {
        return Vec::new();
    }
    let end = text.iter().position(|byte| matches!(byte, b'\n' | 0));
    text[..end.unwrap_or(text.len())].to_vec()
}

/// How long the processor has worked for this program, without what the system has done for it.
pub fn worked() -> Duration {
    // SAFETY: rusage is plain data, and the call writes one.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &raw mut usage);
        usage
    };
    let time = usage.ru_utime;
    Duration::from_secs(time.tv_sec.unsigned_abs())
        + Duration::from_micros(time.tv_usec.unsigned_abs())
}
