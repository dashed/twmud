//! `server [options] PORT`: starts the game in a folder with a world, as the C++ server does.

use std::process::ExitCode;

use ::machine::recording::{
    launch::{Mode, Replay, Task},
    operator::Control,
};
use game::gods::shutdown::End;
use server::host::history::{Difference, Finish, Playback, branch::Turns, record};
use server::host::machine::{self, Clock, Port};
use server::missing;
use server::options::{Options, USAGE};
use server::server::Server;

fn main() -> ExitCode {
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    if words == ["--missing"] {
        for what in missing::all() {
            println!("{what}");
        }
        return ExitCode::SUCCESS;
    }
    let mode = match Task::read(|key| std::env::var_os(key)) {
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
        Ok(Task::Live(Mode::Ordinary)) => Mode::Ordinary,
        Ok(_) if !cfg!(target_os = "macos") => {
            eprintln!("time travel and recording need macOS");
            return ExitCode::FAILURE;
        }
        Ok(Task::PlayBack(job)) => {
            return match replay(job, &words) {
                Ok(how) => machine::exit_code(how),
                Err(why) => {
                    let _ = tell(format_args!("{why}"));
                    eprintln!("{why}");
                    ExitCode::FAILURE
                }
            };
        }
        Ok(Task::Live(mode)) => mode,
    };
    let options = match machine::options(words) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(options, mode) {
        Ok(how) => machine::exit_code(how),
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: Options, mode: Mode) -> Result<End, String> {
    machine::hears_signals()?;
    let port = Port::listen(&options)?;
    let clock = Clock::start(machine::PULSE);
    let now = clock.started();
    match mode {
        Mode::Ordinary => {
            let server = Server::begin(port, &options, now)?;
            machine::plays(server, clock, machine::PATIENCE)
        }
        Mode::Record(path) => {
            let file = server::files::new_recording(&path)?;
            let (host, progress) = record(port, file).map_err(|why| why.to_string())?;
            let server = Server::begin(host, &options, now)?;
            progress.status()?;
            machine::plays(server, clock, machine::PATIENCE)
        }
        Mode::Timeline(history) => {
            let control = Control::inherited().map_err(|why| format!("Time travel: {why}"))?;
            let game = Turns::capture(port, options.once_listening(), now, history)?;
            game.plays(control, clock, machine::PATIENCE)
        }
    }
}

/// A replay is never passed to the live server's startup function.
fn replay(job: Replay, flags: &[std::ffi::OsString]) -> Result<End, Difference> {
    let options = Options::replay(job.lib, flags)?;
    let source = server::files::recording(&job.session)?;
    let mut play = if job.showing {
        Playback::watch(source, &options, server::files::viewer()?)?
    } else {
        Playback::start(source, &options)?
    };
    if let Some(before) = job.before {
        play.before(before)?;
        tell(format_args!("stopped {before}"))?;
        ::machine::signals::pause_replay().map_err(|why| why.to_string())?;
    }
    let how = match play.finish()? {
        Finish::Ended(how) => how,
        Finish::Parked(_) => End::Stops,
    };
    tell(format_args!("end"))?;
    Ok(how)
}

fn tell(message: std::fmt::Arguments<'_>) -> Result<(), String> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    writeln!(out, "{message}")
        .and_then(|()| out.flush())
        .map_err(|why| why.to_string())
}
