//! `tw sandbox`: a disposable copy of the game, run with the AddressSanitizer and
//! UndefinedBehaviorSanitizer build, for trying things out and finding memory bugs.
//! When it stops, a report of memory errors, leaks and memory use goes to its logs.

use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::compile::{self, Variant};
use crate::error::{Context, Error, Result};
use crate::memory::Ceiling;
use crate::repo;
use crate::report;
use crate::rules::Rules;
use crate::runtime::{self, DirLock};
use crate::serve::{self, Server};

/// The game data that a sandbox starts with: a fresh copy, unless `keep`, of the
/// repository's, or of the runtime directory `from`.
pub struct Data {
    pub keep: bool,
    pub from: Option<PathBuf>,
}

pub fn run(
    port: u16,
    dir: Option<PathBuf>,
    Data { keep, from }: Data,
    rules: Rules,
    access: serve::Access,
    max_memory: Ceiling,
    travel: serve::Travel,
) -> Result<ExitCode> {
    let travel = travel.check()?;
    let repo = repo::root()?;
    let dir = absolute(&dir.unwrap_or_else(|| repo.join("sandbox")))?;
    // Belt and braces: `prepare` already refuses a directory with game data that is not a
    // sandbox, but run/ holds the characters of `tw serve`, and must never be replaced.
    let (resolved_dir, run) = (resolved(&dir), resolved(&repo.join("run")));
    if resolved_dir.starts_with(&run) || run.starts_with(&resolved_dir) {
        return Err(Error::msg(format!(
            "the sandbox directory {} overlaps {}, where `tw serve` keeps the characters; \
             choose another --dir. To try out a copy of it, use --from {}",
            dir.display(),
            run.display(),
            run.display()
        )));
    }
    let source = match &from {
        Some(from) => Source::other(from, &dir)?,
        None => Source::repository(&repo),
    };
    // Fail before building if a server runs in the source; held again for the copy.
    drop(source.hold()?);
    let purpose = runtime::Use::Sandbox { fresh: !keep };
    runtime::check_use(&dir, purpose)?;
    let lock = DirLock::acquire(&dir)?;
    let bind = Ipv4Addr::LOCALHOST;
    serve::ensure_ports_free(bind, port)?;
    let (binary, toolchain) = serve::server_binary(&repo, Variant::Sanitize, rules)?;
    let leaks = toolchain.as_ref().is_some_and(|t| t.leaks);
    // On by default, so quietly off for a server that cannot.
    let travel = match serve::Travel::available(&binary) {
        true => travel,
        false => serve::Travel::default(),
    };
    if let Some(t) = &toolchain {
        status!("sanitizer build: {}", t.description);
    }

    let rt = {
        // Keep the source's lock (shared) until the copy is done.
        let _held = source.hold()?;
        let rt = runtime::prepare(&source.lib, &dir, purpose)?;
        if keep && !rt.created {
            status!("keeping the game data from the last sandbox run (--keep)");
        } else {
            status!(
                "fresh copy of {} in {}",
                source.lib.display(),
                rt.lib.display()
            );
        }
        rt
    };
    serve::report_recovery(&rt.recovery);

    let sanitizer_logs = rt.logs.join("sanitizer");
    if sanitizer_logs.exists() {
        fs::remove_dir_all(&sanitizer_logs)
            .context(format_args!("removing {}", sanitizer_logs.display()))?;
    }
    fs::create_dir(&sanitizer_logs)
        .context(format_args!("creating {}", sanitizer_logs.display()))?;
    let footprints = rt.logs.join("footprint.tsv");
    let _ = fs::remove_file(&footprints);

    let extra_read = toolchain
        .as_ref()
        .and_then(|t| t.runtime_dir.clone())
        .into_iter()
        .collect();
    let confinement = serve::confinement(access.confine, &dir, &binary, bind, port, extra_read);
    serve::announce_ceiling(max_memory);
    access.announce();
    travel.announce(&rt.dir);

    let server = Server {
        env: sanitizer_env(&sanitizer_logs, leaks),
        binary,
        rt,
        bind,
        port,
        lock,
        confinement,
        passwords: access.passwords,
        max_memory: max_memory.0,
        travel,
    };
    let (code, runs) = serve::supervise(&server)?;

    let report_path = server.rt.logs.join("report.txt");
    let summary = report::write(
        &report::Inputs {
            sanitizer_logs: &sanitizer_logs,
            footprints: &footprints,
            binary: &server.binary,
            sources: &compile::build_dir(&repo, Variant::Sanitize, rules).join("stage"),
            leak_detection: leaks,
            runs: &runs,
        },
        &report_path,
    )
    .context(format_args!("writing {}", report_path.display()))?;
    status!("{}", summary.text);
    status!("report: {}", report_path.display());
    // Undefined behaviour and leaks are only reported: the old code has plenty of both.
    let crashes = runs.iter().filter(|r| r.crashed).count();
    if summary.memory_errors > 0 || crashes > 0 {
        status!(
            "exit status 1: {} memory error report(s) and {crashes} crash(es)",
            summary.memory_errors
        );
        return Ok(ExitCode::FAILURE);
    }
    Ok(code)
}

/// `path` with symbolic links resolved, as far as it exists.
fn resolved(path: &Path) -> PathBuf {
    match (fs::canonicalize(path), path.parent(), path.file_name()) {
        (Ok(path), _, _) => path,
        (Err(_), Some(parent), Some(name)) => resolved(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// Sanitizer settings: keep running after an error, write reports to `logs`, and leave
/// symbolization to the report (the confined server may not run a symbolizer).
fn sanitizer_env(logs: &Path, leaks: bool) -> Vec<(String, String)> {
    let log_path = logs.join("report").display().to_string();
    let common = format!("halt_on_error=0:symbolize=0:log_path={log_path}");
    vec![
        (
            "ASAN_OPTIONS".into(),
            // allow_user_segv_handler=0: the game installs its own SIGSEGV handler
            // (panic_save), which would hide ASan's report of the crash. In the
            // sandbox the stack matters more than saving disposable characters.
            format!(
                "{common}:detect_leaks={}:print_summary=1:allow_user_segv_handler=0",
                u8::from(leaks)
            ),
        ),
        (
            "UBSAN_OPTIONS".into(),
            format!("{common}:print_stacktrace=1"),
        ),
        // Without this, macOS's malloc warns that ASan's shadow memory took its zone.
        ("MallocNanoZone".into(), "0".into()),
    ]
}

/// Game data to copy into the sandbox, and the runtime directory whose lock guards it.
struct Source {
    lib: PathBuf,
    lock_dirs: Vec<PathBuf>,
}

impl Source {
    fn repository(repo: &Path) -> Source {
        Source {
            lib: repo.join("lib"),
            lock_dirs: Vec::new(),
        }
    }

    /// `from` is a runtime directory (with `lib/`) or a game data directory itself.
    fn other(from: &Path, sandbox: &Path) -> Result<Source> {
        let from = fs::canonicalize(from).context(format_args!("--from {}", from.display()))?;
        let lib = if from.join("lib").is_dir() {
            from.join("lib")
        } else if from.join("players.d").is_dir() {
            from.clone()
        } else {
            return Err(Error::msg(format!(
                "{} has no game data (neither lib/ nor players.d/)",
                from.display()
            )));
        };
        // A runtime directory's lock is beside its lib/: in `from` or, when `from` is
        // a lib/ itself, in its parent.
        let mut lock_dirs = vec![from.clone()];
        if let Some(parent) = lib.parent().filter(|p| p.join(runtime::LOCK_FILE).exists()) {
            lock_dirs.push(parent.to_path_buf());
        }
        lock_dirs.dedup();
        // The sandbox replaces its lib/ and writes its logs: it must neither lie
        // inside the source nor contain it.
        for source in &lock_dirs {
            if sandbox.starts_with(source) || source.starts_with(sandbox) {
                return Err(Error::msg(format!(
                    "the sandbox directory {} overlaps {}, which --from copies; choose another --dir",
                    sandbox.display(),
                    source.display()
                )));
            }
        }
        Ok(Source { lib, lock_dirs })
    }

    /// Shared locks on the source's runtime directories, failing if a server runs
    /// there. Nothing is created or changed in them.
    fn hold(&self) -> Result<Vec<fs::File>> {
        let mut held = Vec::new();
        for dir in &self.lock_dirs {
            held.extend(runtime::hold_unused(dir)?);
        }
        Ok(held)
    }
}

/// `path` made absolute with symlinks resolved, as far as it exists.
fn absolute(path: &Path) -> Result<PathBuf> {
    let path = std::env::current_dir()?.join(path);
    let mut existing = path.as_path();
    let mut rest = Vec::new();
    loop {
        if let Ok(real) = fs::canonicalize(existing) {
            let mut out = real;
            out.extend(rest.iter().rev());
            return Ok(out);
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                existing = parent;
            }
            _ => return Ok(path),
        }
    }
}
