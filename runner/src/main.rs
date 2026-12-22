//! `tw`: build, run and connect to the Thieves' World MUD on this machine.
//!
//! The game server is the C++ program in `src/`; this tool builds it,
//! prepares a runtime directory, supervises it the way `src/autorun` used to,
//! and supplies a telnet client and a player-save checker.

mod client;
mod error;
mod repo;
mod runtime;
mod saves;
mod serve;
mod signals;
mod telnet;
mod term;
#[cfg(test)]
mod testutil;

use std::net::Ipv4Addr;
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
    /// Verify player save files against the offsets in their headers.
    CheckSaves {
        /// Directories to scan recursively
        /// [default: players.d and gods.d in run/lib of the repository].
        dirs: Vec<PathBuf>,
    },
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Serve { port, bind, dir } => serve::run(port, bind, dir),
        Command::Connect { host, port } => client::run(&host, port),
        Command::CheckSaves { dirs } => saves::run(dirs),
    };
    result.unwrap_or_else(|e| {
        eprintln!("tw: {e}");
        ExitCode::FAILURE
    })
}
