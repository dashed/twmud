//! An opt-in log of the supervisor's steps, for checking `tw serve` against the model
//! in spec/supervisor.spock. When `TW_EVENTS` names a file, each step appends one JSON
//! object on its own line, written with a single write(2) before the next step:
//!
//! ```json
//! {"t_ms":1520,"tw":4242,"event":"server_starts","lock":true,"run":1,"server":4250}
//! ```
//!
//! - `t_ms`: milliseconds since this `tw` started, from a monotonic clock;
//! - `tw`: this process's id; `event`: the step, named as the model's actions;
//! - `lock`: whether this `tw` holds the runtime directory's lock after the step;
//! - other fields: what `tw` knows at that point, such as the server's pid.
//!
//! Events: `tw_starts` (lock taken), `tw_refused` (lock held by another),
//! `server_starts`, `server_ready`, `tw_sends_term` (for a stop signal),
//! `over_limit` (the memory ceiling's SIGTERM), `tw_sends_kill` (a second stop
//! signal), `deadline` (a grace period ran out: `reason` is `limit` or `stop`),
//! `tw_reaps` (the server ended: `exit` or `signal`), `tw_stops_in_pause` (a stop
//! signal while no server runs), `tw_restarts`, `tw_gives_up`, and `tw_exits` (the
//! lock is released).
//!
//! A `tw` that is killed just after a step may leave no line for it. The model can explain that
//! of a signal it sent, since a server may also end by itself, but not of a server it started.
//! So the new process writes `server_starts`, before it becomes the server. If the program then
//! cannot be run, `tw` ends with an error.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::own_pid::OwnPid;

static START: OnceLock<Instant> = OnceLock::new();
static LOG: OnceLock<Option<Mutex<File>>> = OnceLock::new();

/// A field's value.
pub(crate) enum V<'a> {
    I(i64),
    B(bool),
    S(&'a str),
}

fn log() -> Option<&'static Mutex<File>> {
    LOG.get_or_init(|| {
        let path = std::env::var_os("TW_EVENTS")?;
        match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(file) => Some(Mutex::new(file)),
            Err(e) => {
                status!(
                    "not writing events to {}: {e}",
                    std::path::Path::new(&path).display()
                );
                None
            }
        }
    })
    .as_ref()
}

/// Record step `event`, with whether the lock is held after it, and other facts.
pub(crate) fn emit(event: &str, lock: bool, fields: &[(&str, V)]) {
    let start = *START.get_or_init(Instant::now);
    let Some(log) = log() else { return };
    let line = line(
        start.elapsed().as_millis(),
        std::process::id(),
        event,
        lock,
        fields,
    );
    if let Ok(mut file) = log.lock() {
        // One write of the whole line, so concurrent writers never interleave.
        let _ = file.write_all(line.as_bytes());
    }
}

/// Have the process that `command` starts record step `event` just before it runs the program,
/// with its own pid as the last field, `pid`.
pub(crate) fn emit_from(
    command: &mut Command,
    event: &str,
    lock: bool,
    fields: &[(&str, V)],
    pid: &str,
) {
    let start = *START.get_or_init(Instant::now);
    let Some(Ok(log)) = log().map(Mutex::lock) else {
        return;
    };
    // The log stays open for as long as `tw` runs, and so does the new process's copy until
    // it runs the program.
    let fd = log.as_raw_fd();
    let mut line = line(
        start.elapsed().as_millis(),
        std::process::id(),
        event,
        lock,
        fields,
    );
    line.truncate(line.len() - END.len());
    line.push(',');
    quote(&mut line, pid);
    line.push(':');
    let mut line = OwnPid::new(&line, END);
    // SAFETY: the closure runs between fork and exec and calls only `OwnPid::write`, which is
    // async-signal-safe.
    unsafe {
        command.pre_exec(move || {
            let _ = line.write(fd, None);
            Ok(())
        });
    }
}

/// How a line ends.
const END: &str = "}\n";

fn line(t_ms: u128, tw: u32, event: &str, lock: bool, fields: &[(&str, V)]) -> String {
    let mut out = format!("{{\"t_ms\":{t_ms},\"tw\":{tw},\"event\":");
    quote(&mut out, event);
    let _ = write!(out, ",\"lock\":{lock}");
    for (name, value) in fields {
        out.push(',');
        quote(&mut out, name);
        out.push(':');
        match value {
            V::I(n) => {
                let _ = write!(out, "{n}");
            }
            V::B(b) => {
                let _ = write!(out, "{b}");
            }
            V::S(s) => quote(&mut out, s),
        }
    }
    out.push_str(END);
    out
}

/// A JSON string.
fn quote(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Start the clock that `t_ms` counts from.
pub(crate) fn start_clock() {
    START.get_or_init(Instant::now);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_json_object_per_line() {
        let l = line(
            1520,
            42,
            "tw_reaps",
            true,
            &[
                ("server", V::I(43)),
                ("signal", V::I(9)),
                ("why", V::S("a \"q\"\n\u{1}")),
            ],
        );
        assert_eq!(
            l,
            "{\"t_ms\":1520,\"tw\":42,\"event\":\"tw_reaps\",\"lock\":true,\"server\":43,\
             \"signal\":9,\"why\":\"a \\\"q\\\"\\n\\u0001\"}\n"
        );
        let l = line(0, 1, "tw_refused", false, &[("ready", V::B(false))]);
        assert!(l.ends_with("\"lock\":false,\"ready\":false}\n"));
    }
}
