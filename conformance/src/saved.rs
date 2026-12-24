//! A player's save in the C++ server: `drive/save.c`.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use crate::compile::{Build, driver};
use crate::server::World;

/// The C++ server, as far as it reads and writes saves. It runs in the folder of a [`World`], and
/// finds them there. If a request ends it, a new one is there for the next.
pub struct Server {
    program: PathBuf,
    lib: PathBuf,
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

/// Items that hold each other would have no end. The most that a save can have are fewer lines.
const LONGEST_ANSWER: usize = 2_000_000;

/// What it says of a request: a line for each value, with a tab after its name.
pub type Answer = Result<Vec<String>, Ended>;

/// The server was gone, after it had answered this much.
#[derive(Debug)]
pub struct Ended {
    pub status: String,
    pub after: Vec<String>,
}

impl Server {
    pub fn start(world: &World, build: Build) -> Server {
        Server::run(&driver("save", build), &world.lib())
    }

    /// The driver at `program`, in the folder `lib`.
    pub fn run(program: &Path, lib: &Path) -> Server {
        let mut process = Command::new(program)
            .current_dir(lib)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Server {
            program: program.to_owned(),
            lib: lib.to_owned(),
            input: process.stdin.take().unwrap(),
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
        }
    }

    /// The character `name` logs in, up to where the game begins.
    pub fn login(&mut self, name: &str) -> Answer {
        self.ask(&format!("login {name}"))
    }

    /// The character who logged in last is saved, as somebody who leaves the game in `room` now.
    pub fn save(&mut self, room: i32, now: i32) -> Answer {
        self.ask(&format!("save {room} {now}"))
    }

    pub(crate) fn ask(&mut self, request: &str) -> Answer {
        let asked = writeln!(self.input, "{request}").and_then(|()| self.input.flush());
        let mut after = Vec::new();
        loop {
            let mut line = String::new();
            if asked.is_err() || self.output.read_line(&mut line).unwrap() == 0 {
                let status = self.process.wait().unwrap().to_string();
                *self = Server::run(&self.program, &self.lib);
                return Err(Ended { status, after });
            }
            assert!(
                after.len() < LONGEST_ANSWER,
                "the server does not end its answer"
            );
            match line.trim_end_matches('\n') {
                "" => return Ok(after),
                line => after.push(line.to_owned()),
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
