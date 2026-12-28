//! The program packed with a recording owns its replay. The first seven
//! bytes decide which protocol the launcher must speak to that program.

pub mod host;
pub mod launch;
pub mod operator;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Original {
    /// A failed or short write applies to whichever write comes next.
    One,
    /// The connection and the write are both identified.
    Two,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Original(Original),
    HostV1,
}

impl Format {
    pub const fn magic(self) -> &'static [u8; 7] {
        match self {
            Self::Original(Original::One) => b"TWREC1\n",
            Self::Original(Original::Two) => b"TWREC2\n",
            Self::HostV1 => b"TWHST1\n",
        }
    }

    pub fn split(bytes: &[u8]) -> Option<(Self, &[u8])> {
        [
            Self::Original(Original::Two),
            Self::Original(Original::One),
            Self::HostV1,
        ]
        .into_iter()
        .find_map(|which| bytes.strip_prefix(which.magic()).map(|rest| (which, rest)))
    }
}

/// FNV-1a, stable across machines. Detects accidental changes to builds
/// or to a game's output. Never substitutes for comparing file contents.
pub fn fingerprint(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Publish a checkpoint with one directory exchange. Only a successful
/// exchange permits the owner to advance the live game. Never simulate
/// this with two renames.
#[cfg(any(target_os = "macos", all(target_os = "linux", target_env = "gnu")))]
pub fn exchange(a: &std::path::Path, b: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let name = |p: &std::path::Path| {
        std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(std::io::Error::other)
    };
    let (a, b) = (name(a)?, name(b)?);
    // SAFETY: both are valid C strings for the duration of this call.
    #[cfg(target_os = "macos")]
    let result = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) };
    // SAFETY: the same arguments on Linux. Only an atomic exchange is accepted.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    match result {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

#[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
pub fn exchange(_a: &std::path::Path, _b: &std::path::Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Both names changed even if either folder could not be flushed.
#[must_use]
pub struct Exchanged {
    pub published: std::io::Result<()>,
    pub parked: std::io::Result<()>,
}

pub fn exchange_and_flush(
    active: &std::path::Path,
    kept: &std::path::Path,
) -> std::io::Result<Exchanged> {
    exchange(active, kept)?;
    Ok(Exchanged {
        published: crate::install::flush_folder_of(active),
        parked: crate::install::flush_folder_of(kept),
    })
}

use std::time::Duration;

/// Up to this age, keep the oldest copy of each stretch of this length (in seconds).
const KEEP: [(u64, u64); 3] = [(2 * 60, 1), (15 * 60, 60), (60 * 60, 5 * 60)];

/// The copies to let go, given when each was made (oldest first).
pub fn crowded(times: &[Duration], now: Duration) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, time) in times.iter().enumerate() {
        let age = now.saturating_sub(*time).as_secs();
        let keep = KEEP.iter().find(|(up_to, _)| age <= *up_to);
        let stretch = |t: &Duration, length: u64| t.as_secs() / length;
        let crowded = match keep {
            None => true,
            Some((_, 1)) => false,
            Some((_, length)) => times[..i]
                .iter()
                .any(|older| stretch(older, *length) == stretch(time, *length)),
        };
        if crowded {
            out.push(i);
        }
    }
    out
}

/// Which moment to go back to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Ago(Duration),
    Undo,
}

/// The copy made closest to `ago` before `now`.
pub fn nearest(
    times: &[Duration],
    now: Duration,
    ago: Duration,
) -> std::result::Result<usize, String> {
    let age = |i: usize| now.saturating_sub(times[i]);
    let best = (0..times.len()).min_by_key(|&i| age(i).abs_diff(ago));
    let Some(best) = best else {
        return Err("there is no moment to go back to yet; try again in a few seconds".into());
    };
    if ago > age(0) + Duration::from_secs(60) {
        return Err(format!(
            "the oldest moment to go back to is {} ago",
            format_ago(age(0))
        ));
    }
    Ok(best)
}

pub fn format_ago(ago: Duration) -> String {
    match ago.as_secs() {
        1 => "1 second".into(),
        s @ 0..=119 => format!("{s} seconds"),
        s if s % 60 == 0 => format!("{} minutes", s / 60),
        s if s < 3600 => format!("{} min {} s", s / 60, s % 60),
        s => format!("{} h {} min", s / 3600, s / 60 % 60),
    }
}

pub const TOO_LATE: &str = "Time has gone back to before you connected. Connect again to play on.";

impl To {
    pub fn players(self, elapsed: Duration) -> String {
        match self {
            Self::Undo => "The rewind is undone. Time goes on where it was.".into(),
            Self::Ago(_) => format!("Time goes back {}.", format_ago(elapsed)),
        }
    }

    pub fn supervisor(self, elapsed: Duration) -> String {
        match self {
            Self::Undo => "undone: the game is where it was before the rewind".into(),
            Self::Ago(_) => format!(
                "went back {}; `tw rewind --undo` returns",
                format_ago(elapsed)
            ),
        }
    }
}

pub fn heading(n: usize) -> String {
    match n {
        0 => "no moment to go back to yet\n".to_owned(),
        1 => "1 moment to go back to\n".to_owned(),
        n => format!("{n} moments to go back to\n"),
    }
}
