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

fn local(seconds: i64) -> Option<libc::tm> {
    let mut stamp = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: localtime_r writes one whole tm when it returns its address.
    // On failure the uninitialised storage is never read.
    unsafe {
        let local = libc::localtime_r(&raw const seconds, stamp.as_mut_ptr());
        if local.is_null() {
            None
        } else {
            Some(stamp.assume_init())
        }
    }
}

/// Day of the week, with Sunday zero, and hour on the local clock.
pub fn weekday_hour(seconds: i64) -> Option<(u8, u8)> {
    let local = local(seconds)?;
    Some((
        local.tm_wday.try_into().ok()?,
        local.tm_hour.try_into().ok()?,
    ))
}

/// The local date and time, including the zone in effect at that instant.
pub fn local_date(seconds: i64) -> Vec<u8> {
    let Some(local) = local(seconds) else {
        return b"unknown".to_vec();
    };
    let mut date = [0u8; 96];
    // SAFETY: a complete tm, a terminated format and room for the given length.
    let length = unsafe {
        libc::strftime(
            date.as_mut_ptr().cast(),
            date.len(),
            c"%a %b %e %H:%M:%S %Y (%Z)".as_ptr(),
            &raw const local,
        )
    };
    if length == 0 {
        b"unknown".to_vec()
    } else {
        date[..length].to_vec()
    }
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
    // The microseconds in a timeval are 32 bits on macOS and 64 on Linux.
    Duration::from_secs(time.tv_sec.unsigned_abs())
        + Duration::from_micros(time.tv_usec.unsigned_abs() as _)
}
