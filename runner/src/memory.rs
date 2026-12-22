//! The server's memory use. macOS rejects RLIMIT_AS, RLIMIT_DATA and RLIMIT_RSS, so
//! instead of a kernel limit the supervisor polls the physical footprint (the figure
//! Activity Monitor shows as Memory) and stops a server that goes over the ceiling.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

/// Physical footprint of `pid` in bytes, or `None` if it cannot be read.
#[cfg(target_os = "macos")]
pub fn footprint(pid: u32) -> Option<u64> {
    let pid = libc::c_int::try_from(pid).ok()?;
    // SAFETY: rusage_info_v2 is plain data; proc_pid_rusage fills in the flavor
    // requested, which matches the struct passed.
    unsafe {
        let mut info: libc::rusage_info_v2 = std::mem::zeroed();
        let buffer = (&raw mut info).cast::<libc::rusage_info_t>();
        (libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, buffer) == 0)
            .then_some(info.ri_phys_footprint)
    }
}

/// Resident set size from /proc, the nearest Linux equivalent.
#[cfg(not(target_os = "macos"))]
pub fn footprint(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let kb: u64 = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    Some(kb * 1024)
}

/// A `--max-memory` value: a size, or no ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ceiling(pub Option<u64>);

/// `256M`, `1G`, `512MiB`, `1500000` (bytes), or `off`.
pub fn parse_ceiling(text: &str) -> Result<Ceiling, String> {
    let t = text.trim();
    if t.eq_ignore_ascii_case("off") || t == "0" {
        return Ok(Ceiling(None));
    }
    let split = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let (number, unit) = t.split_at(split);
    let number: u64 = number
        .parse()
        .map_err(|_| format!("{text:?} is not a size such as 256M or 1G"))?;
    let shift = match unit
        .trim()
        .to_ascii_uppercase()
        .trim_end_matches("IB")
        .trim_end_matches('B')
    {
        "" => 0,
        "K" => 10,
        "M" => 20,
        "G" => 30,
        _ => return Err(format!("{text:?}: unit must be K, M or G")),
    };
    let bytes = number
        .checked_mul(1 << shift)
        .ok_or_else(|| format!("{text:?} is too large"))?;
    if bytes < 16 << 20 {
        return Err(format!(
            "{text:?} is below 16M; the server alone needs about 42M"
        ));
    }
    Ok(Ceiling(Some(bytes)))
}

pub fn format_size(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1 << 20) as f64)
}

/// `logs/footprint.tsv`: one line per sample, for spotting slow growth.
pub struct FootprintLog {
    file: File,
    started: Instant,
}

impl FootprintLog {
    pub fn open(path: &Path) -> io::Result<FootprintLog> {
        let new = !path.exists();
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        if new {
            writeln!(file, "unix_time\trun\tseconds_into_run\tfootprint_bytes")?;
        }
        Ok(FootprintLog {
            file,
            started: Instant::now(),
        })
    }

    pub fn restart_clock(&mut self) {
        self.started = Instant::now();
    }

    pub fn record(&mut self, run: u32, bytes: u64) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let _ = writeln!(
            self.file,
            "{now}\t{run}\t{}\t{bytes}",
            self.started.elapsed().as_secs()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ceilings() {
        assert_eq!(parse_ceiling("256M"), Ok(Ceiling(Some(256 << 20))));
        assert_eq!(parse_ceiling("1G"), Ok(Ceiling(Some(1 << 30))));
        assert_eq!(parse_ceiling("512MiB"), Ok(Ceiling(Some(512 << 20))));
        assert_eq!(parse_ceiling("off"), Ok(Ceiling(None)));
        assert!(parse_ceiling("1M").is_err(), "too small to run the server");
        assert!(parse_ceiling("12X").is_err());
        assert!(parse_ceiling("lots").is_err());
    }

    #[test]
    fn reads_own_footprint() {
        let bytes = footprint(std::process::id()).expect("own footprint");
        assert!(bytes > 1 << 20, "{bytes}");
    }
}
