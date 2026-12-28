//! `tw`: build, run and connect to the Thieves' World MUD on this machine.
//!
//! The game server is the C++ program in `src/`; this tool builds it from a patched
//! copy, prepares a runtime directory, supervises it the way `src/autorun` used to,
//! and supplies a telnet client and a player-save checker. The `tw` binary is
//! [`main`]; the public modules are for tests that check these parts from outside:
//!
//! - [`telnet`]: the client's telnet parser and input encoding, GMCP included;
//! - [`saves`]: the player-save checker;
//! - [`mend`]: mending a save that was cut off;
//! - [`runtime`]: the runtime directory, its lock and save recovery;
//! - [`patch`]: strict application of a unified diff to files held in memory;
//! - [`compile`]: building (or reusing) the patched server binary;
//! - [`rules`]: whether that server decides by its own rules or by those ported to Rust.

/// A status line on stderr: see [`write_line`].
macro_rules! status {
    ($($arg:tt)*) => {
        crate::write_line(std::io::stderr(), format_args!("tw: {}", format_args!($($arg)*)))
    };
}

pub mod compile;
pub mod error;
pub mod mend;
pub mod patch;
pub mod replay;
pub mod rules;
pub mod runtime;
pub mod saves;
pub mod telnet;
pub mod timeline;

/// Writes a line for whoever reads along. It goes out in one piece: stderr has no buffer, so
/// `writeln!` would write each part by itself, and what another thread or program writes to the same
/// place could end up in the middle of a word. Write errors are ignored rather than panicking as
/// `eprintln!` would, so a closed terminal cannot stop `tw` while it stops the server.
fn write_line(mut to: impl std::io::Write, line: std::fmt::Arguments) {
    let _ = to.write_all(format!("{line}\n").as_bytes());
}

mod backups;
mod characters;
mod client;
mod confine;
mod events;
mod memory;
mod own_pid;
mod repo;
mod report;
mod sandbox;
mod serve;
mod term;
#[cfg(test)]
mod testutil;
mod web;

use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "tw",
    version,
    about = "Run the Thieves' World MUD on this machine"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Build the server, prepare the runtime directory, then run and supervise it.
    Serve {
        /// Port players connect to (the server also opens PORT+1 for whod).
        #[arg(long, default_value_t = 6000, value_parser = clap::value_parser!(u16).range(1025..=65534))]
        port: u16,
        /// Address to listen on.
        #[arg(long, default_value_t = Ipv4Addr::LOCALHOST)]
        bind: Ipv4Addr,
        /// Runtime directory: game data and characters in DIR/lib, logs in DIR/logs
        /// [default: run/ in the repository].
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
        #[command(flatten)]
        rules: Choice,
        #[command(flatten)]
        limits: Limits<{ serve::DEFAULT_MIB }>,
        /// Keep a frozen copy of the game every 10 seconds, so that `tw rewind` can take
        /// it back in time (macOS).
        #[arg(long)]
        time_travel: bool,
        /// Keep everything players type, passwords too, in DIR/recordings (readable only
        /// by you), for `tw replay` (macOS).
        #[arg(long)]
        record: bool,
    },
    /// Run a disposable copy of the game for testing, with a build that checks for
    /// memory errors and leaks. Writes a report to DIR/logs when it stops.
    Sandbox {
        /// Port players connect to (the server also opens PORT+1 for whod).
        #[arg(long, default_value_t = 6010, value_parser = clap::value_parser!(u16).range(1025..=65534))]
        port: u16,
        /// Sandbox directory [default: sandbox/ in the repository].
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
        /// Keep the game data from the last sandbox run instead of starting fresh.
        #[arg(long, conflicts_with = "from")]
        keep: bool,
        /// Copy the game data from this runtime directory (such as run/) instead of
        /// the repository's lib/. DIR itself is only read.
        #[arg(long, value_name = "DIR")]
        from: Option<PathBuf>,
        #[command(flatten)]
        rules: Choice,
        #[command(flatten)]
        limits: Limits<2048>,
        /// Do not keep frozen copies for `tw rewind --dir DIR` (kept by default on macOS).
        #[arg(long)]
        no_time_travel: bool,
        /// Do not record the run in DIR/recordings (recorded by default on macOS).
        #[arg(long)]
        no_record: bool,
    },
    /// Build the server from src/ with the patches in compat/ applied (src/ is not written).
    Build {
        /// Build the AddressSanitizer/UBSan variant used by `tw sandbox`.
        #[arg(long)]
        sanitize: bool,
        #[command(flatten)]
        rules: Choice,
    },
    /// Connect to a running server (line-based telnet client).
    Connect {
        /// Host the server runs on.
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Port the server listens on.
        #[arg(long, default_value_t = 6000)]
        port: u16,
    },
    /// Play in a browser, with a map: serve the page on 127.0.0.1 and join it to the game.
    Web {
        /// Port the page is served on, on 127.0.0.1 only unless --bind is given.
        #[arg(long, default_value_t = web::DEFAULT_PORT, value_parser = clap::value_parser!(u16).range(1025..))]
        port: u16,
        /// Port of the game on 127.0.0.1, as given to `tw serve --port`.
        #[arg(long, default_value_t = serve::DEFAULT_PORT)]
        game_port: u16,
        /// Serve other people, behind a proxy that has this https address and signs them in.
        /// No key is needed then: the proxy decides who may play, and nobody else may be able
        /// to reach this server.
        #[arg(long, value_name = "https://HOST", requires = "user_header")]
        public_url: Option<web::PublicHost>,
        /// Header in which the proxy says who signed in, such as X-authentik-username. A game
        /// without it is refused.
        #[arg(long, value_name = "NAME", requires = "public_url")]
        user_header: Option<String>,
        /// Address to listen on for the proxy [default: 127.0.0.1].
        #[arg(long, requires = "public_url")]
        bind: Option<IpAddr>,
    },
    /// Give a character every god command. The server must be stopped.
    MakeGod {
        /// The character, who must exist already.
        name: String,
        /// Runtime directory [default: run/ in the repository].
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
    },
    /// Set a character's password, which is asked for twice. The server must be stopped.
    SetPassword {
        /// The character, who must exist already.
        name: String,
        /// Runtime directory [default: run/ in the repository].
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
    },
    /// List the moments that `tw rewind` can take the running game back to.
    Timeline {
        /// Runtime directory of a server started with --time-travel
        /// [default: run/ in the repository].
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
    },
    /// Take the running game back in time, players and all, or undo the last rewind.
    Rewind {
        /// How far back, such as 30s, 5m or 1h.
        #[arg(value_parser = timeline::parse_ago, required_unless_present = "undo")]
        ago: Option<std::time::Duration>,
        /// Go back to the present that the last rewind left.
        #[arg(long, conflicts_with = "ago")]
        undo: bool,
        /// Runtime directory of a server started with --time-travel
        /// [default: run/ in the repository].
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
    },
    /// Run a recording again, exactly, with no players: to see a crash happen again, to
    /// stop before it for a debugger, or to watch what players saw (macOS; record with
    /// --record).
    #[command(group = clap::ArgGroup::new("stop").args(["back", "at"]))]
    Replay {
        /// A recording such as 3, or 3.2 for what followed its first rewind; the latest
        /// if left out.
        run: Option<String>,
        /// List the recordings instead.
        #[arg(long, conflicts_with_all = ["run", "back", "at", "debug"])]
        list: bool,
        /// Stop this long before the end, such as 30s or 5m (with --watch: start there).
        #[arg(long, value_name = "AGO", value_parser = timeline::parse_ago)]
        back: Option<std::time::Duration>,
        /// Stop just before this pulse (with --watch: start there).
        #[arg(long, value_name = "PULSE", conflicts_with = "back")]
        at: Option<u64>,
        /// Attach lldb where it stops.
        #[arg(long, requires = "stop")]
        debug: bool,
        /// Show what the game sent to connection WHO (1 for the first that connected), as
        /// the player saw it, at the speed it was played; without WHO, to every connection.
        #[arg(long, value_name = "WHO", num_args = 0..=1, conflicts_with_all = ["list", "debug"])]
        watch: Option<Option<u64>>,
        /// With --watch: this many times as fast, such as 4 or 0.5.
        #[arg(long, value_name = "TIMES", requires = "watch", value_parser = replay::parse_speed)]
        speed: Option<f64>,
        /// The server ran with --no-passwords: only for a recording that does not say how
        /// the server ran, which those made before 2026-12-23 do not.
        #[arg(long, conflicts_with = "list")]
        no_passwords: bool,
        /// Runtime directory with the recordings [default: run/ in the repository].
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
    },
    /// Verify player save files against the offsets in their headers.
    CheckSaves {
        /// Directories to scan recursively
        /// [default: players.d and gods.d in run/lib of the repository].
        dirs: Vec<PathBuf>,
    },
}

/// The option of `build`, `serve` and `sandbox` for the server that they build.
#[derive(clap::Args)]
struct Choice {
    /// Who decides the rules of the game that are ported to Rust.
    #[arg(long = "rules", value_name = "WHO", value_enum, default_value_t)]
    who: rules::Rules,
}

/// Options shared by `serve` and `sandbox`; `DEFAULT_MIB` is the default ceiling.
#[derive(clap::Args)]
struct Limits<const DEFAULT_MIB: u64> {
    /// Run the server without confinement (macOS sandbox-exec), which otherwise keeps
    /// it from reading or writing outside DIR and from making outbound connections.
    #[arg(long)]
    no_confine: bool,
    /// Do not ask for passwords: whoever connects can play any character. The passwords in
    /// the saves stay as they are. Only for a server that other machines cannot reach.
    #[arg(long)]
    no_passwords: bool,
    /// Stop and restart the server when its memory footprint exceeds this, such as
    /// 256M or 2G, or "off" [default: 256M for serve, 2G for sandbox].
    #[arg(long, value_name = "SIZE", value_parser = memory::parse_ceiling)]
    max_memory: Option<memory::Ceiling>,
}

impl<const DEFAULT_MIB: u64> Limits<DEFAULT_MIB> {
    fn access(&self) -> serve::Access {
        serve::Access {
            confine: !self.no_confine,
            passwords: !self.no_passwords,
        }
    }

    fn ceiling(&self) -> memory::Ceiling {
        self.max_memory
            .unwrap_or(memory::Ceiling(Some(DEFAULT_MIB << 20)))
    }
}

/// The `tw` command line: parse the arguments and run the command.
pub fn main() -> ExitCode {
    events::start_clock();
    let result = match Cli::parse().command {
        Command::Serve {
            port,
            bind,
            dir,
            rules,
            limits,
            time_travel,
            record,
        } => serve::run(
            port,
            bind,
            dir,
            rules.who,
            limits.access(),
            limits.ceiling(),
            serve::Travel {
                timeline: time_travel,
                record,
            },
        ),
        Command::Sandbox {
            port,
            dir,
            keep,
            from,
            rules,
            limits,
            no_time_travel,
            no_record,
        } => {
            // On by default where the library exists.
            let macos = cfg!(target_os = "macos");
            let travel = serve::Travel {
                timeline: macos && !no_time_travel,
                record: macos && !no_record,
            };
            sandbox::run(
                port,
                dir,
                sandbox::Data { keep, from },
                rules.who,
                limits.access(),
                limits.ceiling(),
                travel,
            )
        }
        Command::Replay {
            run,
            list,
            back,
            at,
            debug,
            watch,
            speed,
            no_passwords,
            dir,
        } => runtime_dir(dir).and_then(|dir| {
            if list {
                return replay::list(&dir);
            }
            let stop = match (back, at) {
                (Some(ago), _) => replay::Stop::Before(ago),
                (None, Some(pulse)) => replay::Stop::Pulse(pulse),
                (None, None) => replay::Stop::End,
            };
            match watch {
                Some(who) => {
                    let how = replay::Watch {
                        who,
                        speed: speed.unwrap_or(1.0),
                    };
                    replay::watch(&dir, run.as_deref(), no_passwords, stop, how)
                }
                None => replay::run(&dir, run.as_deref(), no_passwords, stop, debug),
            }
        }),
        Command::Timeline { dir } => runtime_dir(dir).and_then(|dir| timeline::list(&dir)),
        Command::Rewind { ago, undo, dir } => runtime_dir(dir).and_then(|dir| {
            let to = match (ago, undo) {
                (Some(ago), _) => timeline::To::Ago(ago),
                (None, _) => timeline::To::Undo,
            };
            timeline::rewind(&dir, to)
        }),
        Command::Build { sanitize, rules } => {
            let variant = match sanitize {
                true => compile::Variant::Sanitize,
                false => compile::Variant::Normal,
            };
            compile::run(variant, rules.who)
        }
        Command::Connect { host, port } => client::run(&host, port),
        Command::Web {
            port,
            game_port,
            public_url,
            user_header,
            bind,
        } => web::run(
            port,
            game_port,
            public_url
                .zip(user_header)
                .map(|(host, user_header)| web::Public {
                    host,
                    user_header,
                    bind: bind.unwrap_or(Ipv4Addr::LOCALHOST.into()),
                }),
        ),
        Command::MakeGod { name, dir } => characters::make_god(&name, dir),
        Command::SetPassword { name, dir } => characters::set_password(&name, dir),
        Command::CheckSaves { dirs } => saves::run(dirs),
    };
    result.unwrap_or_else(|e| {
        eprintln!("tw: {e}");
        ExitCode::FAILURE
    })
}

/// `dir`, or the repository's run/.
fn runtime_dir(dir: Option<PathBuf>) -> error::Result<PathBuf> {
    match dir {
        Some(dir) => Ok(dir),
        None => Ok(repo::root()?.join("run")),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};

    /// What each write brings, as another program that writes to the same place would find it.
    struct Pieces<'a>(&'a mut Vec<String>);

    impl Write for Pieces<'_> {
        fn write(&mut self, piece: &[u8]) -> io::Result<usize> {
            self.0.push(String::from_utf8_lossy(piece).into_owned());
            Ok(piece.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_status_line_is_never_torn() {
        let mut pieces = Vec::new();
        let (name, from) = ("t/tester", ".bak");
        super::write_line(
            Pieces(&mut pieces),
            format_args!("tw: restored {name} from {name}{from}"),
        );
        assert_eq!(pieces, ["tw: restored t/tester from t/tester.bak\n"]);
    }
}
