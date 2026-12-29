//! Connections to the C++ server, one pulse at a time: the other end of `drive/session.c`,
//! which has the whole server in it, and says what its requests and answers are.

pub mod both;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::Value;

use crate::compile::{Build, driver};
use crate::fileops::{self, Fault};
use crate::server::{World, tail};

/// What a connection is in the middle of, as `structs.h` has it.
pub mod state {
    pub const PLAYING: u8 = 0;
    pub const NAME: u8 = 1;
    pub const NEWS: u8 = 7;
    pub const MENU: u8 = 8;
    pub const DESCRIBING: u8 = 9;
    pub const REFUSED: u8 = 14;
}

/// The server offers every client GMCP. No client here takes it.
const OFFER: &[u8] = b"\xff\xfb\xc9";

/// The password of everybody that [`Game::make`] makes.
pub const PASSWORD: &str = "secret";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    /// What the connection is in the middle of, or none if the server has closed it.
    pub state: Option<u8>,
    /// What was received since the last answer.
    pub got: Vec<u8>,
}

impl Client {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.got).into_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    pub name: String,
    pub room: i64,
    /// The room that it was pulled from into the void.
    pub pulled_from: Option<i64>,
    pub home: i64,
    /// The highest of all classes.
    pub level: i32,
    pub trust: i32,
    /// The client that controls it.
    pub by: Option<u32>,
    pub title: Vec<u8>,
    /// `PLR_` in `structs.h`.
    pub flags: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub clients: BTreeMap<u32, Client>,
    /// The characters of players that are in the world.
    pub bodies: Vec<Body>,
}

/// The server.
pub struct Game {
    program: PathBuf,
    local_time: bool,
    world: World,
    process: Child,
    requests: ChildStdin,
    answers: BufReader<ChildStdout>,
    /// The bytes of the offer that each client has still to get.
    offers: BTreeMap<u32, usize>,
    last: u32,
    /// Whose files the recorder watches, as FILEOPS_WATCH has it, and what goes wrong there.
    watched: Option<(String, Fault)>,
}

pub fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_owned();
    }
    bytes.iter().fold(String::new(), |mut hex, byte| {
        write!(hex, "{byte:02x}").unwrap();
        hex
    })
}

pub fn unhex(hex: &str) -> Vec<u8> {
    if hex == "-" {
        return Vec::new();
    }
    let digits = hex.as_bytes().chunks(2);
    let byte = |pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    digits.map(byte).collect()
}

/// A client that speaks GMCP does not show this: IAC SB GMCP to IAC SE, which the server writes
/// whole.
fn without_gmcp(got: &[u8]) -> Vec<u8> {
    let mut rest: Vec<u8> = Vec::new();
    for part in got.split(|byte| *byte == 0xf0) {
        let from = part.windows(3).position(|w| w == b"\xff\xfa\xc9");
        rest.extend(&part[..from.unwrap_or(part.len())]);
    }
    rest
}

impl Game {
    pub fn start(build: Build) -> Game {
        Game::of(driver("session", build))
    }

    /// A comparison of the local clock uses the same time zone as the caller.
    pub fn in_local_time(build: Build) -> Game {
        Game::starting(driver("session", build), None, true)
    }

    /// With drive/session.c built before.
    pub fn of(program: PathBuf) -> Game {
        Game::watching(program, None)
    }

    /// One whose file operations are recorded, for [`Game::operations`], if they are about somebody whose
    /// name begins like this. Its first letter names the folder.
    pub fn recorded(build: Build, name: &str) -> Game {
        Game::recorded_of(driver("session", build), name)
    }

    /// The same with drive/session.c built before.
    pub fn recorded_of(program: PathBuf, name: &str) -> Game {
        let watched = format!("{}/{name}", &name[..1]);
        Game::watching(program, Some((watched, Fault::None)))
    }

    /// The same for the files that FILEOPS_WATCH calls `watched`, with a fault that comes once.
    pub fn with_a_fault(build: Build, watched: &str, fault: Fault) -> Game {
        Game::watching(driver("session", build), Some((watched.to_owned(), fault)))
    }

    fn watching(program: PathBuf, watched: Option<(String, Fault)>) -> Game {
        Game::starting(program, watched, false)
    }

    fn starting(program: PathBuf, watched: Option<(String, Fault)>, local_time: bool) -> Game {
        let world = World::new("session");
        let (process, requests, answers) =
            Game::launch(&program, &world, watched.as_ref(), local_time);
        let mut game = Game {
            program,
            local_time,
            world,
            process,
            requests,
            answers,
            offers: BTreeMap::new(),
            last: 0,
            watched,
        };
        assert_eq!(game.answer(), ["ready"]);
        game
    }

    /// What the recorder of a [`Game::recorded`] has seen up to now.
    pub fn operations(&self) -> Vec<Value> {
        fileops::read(&self.world.root.join("operations"))
    }

    /// Does this while the disk refuses the operation with this number, from 1 on, of those that come of it.
    /// Which one that was, unless there were fewer.
    pub fn refused<T>(
        &mut self,
        operation: u64,
        then: impl FnOnce(&mut Game) -> T,
    ) -> (Option<Value>, T) {
        let number = |event: &Value| event["n"].as_u64().unwrap();
        let at = self.operations().last().map_or(0, number) + operation;
        self.see(&format!("disk fails {at}"));
        let done = then(self);
        self.see("disk works -");
        let all = self.operations();
        (all.into_iter().find(|event| number(event) == at), done)
    }

    fn launch(
        program: &Path,
        world: &World,
        watched: Option<&(String, Fault)>,
        local_time: bool,
    ) -> (Child, ChildStdin, BufReader<ChildStdout>) {
        let output = fs::File::create(world.root.join("output")).unwrap();
        let mut command = Command::new(program);
        if let Some((watched, fault)) = watched {
            fileops::record(&mut command, &world.root.join("operations"));
            command.env("FILEOPS_WATCH", watched);
            fault.give(&mut command);
        }
        if !local_time {
            command.env("TZ", "UTC");
        }
        let mut process = command
            .current_dir(world.lib())
            // As World::launch_with has it. And without `verify_asan_link_order=0` the sanitizer does not
            // start when the recorder is loaded before it. With it, the recorder still refuses a write, and
            // a use after free is still reported.
            .env(
                "ASAN_OPTIONS",
                "halt_on_error=0:detect_leaks=0:alloc_dealloc_mismatch=0:verify_asan_link_order=0",
            )
            .env("UBSAN_OPTIONS", "print_stacktrace=0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(output)
            .spawn()
            .expect("start the driver");
        let requests = process.stdin.take().unwrap();
        let answers = BufReader::new(process.stdout.take().unwrap());
        (process, requests, answers)
    }

    fn answer(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            if self.answers.read_line(&mut line).unwrap() == 0 {
                let end = self.process.wait().unwrap();
                panic!(
                    "the server ended, {end}, after {lines:?}:\n{}\n{}",
                    tail(&self.world.log(), 30),
                    tail(&self.output(), 20)
                );
            }
            match line.trim_end_matches('\n') {
                "" => return lines,
                line => lines.push(line.to_owned()),
            }
        }
    }

    /// One request, as drive/session.c has them.
    ///
    /// # Panics
    ///
    /// If the server ends, with what it has logged.
    pub fn ask(&mut self, request: &str) -> Vec<String> {
        assert!(!request.contains('\n'));
        // If it has ended, answer() says so.
        let _ = writeln!(self.requests, "{request}");
        self.answer()
    }

    /// The same if a [`Fault`] may end the server. Whether it is still there.
    pub fn survives(&mut self, request: &str) -> bool {
        let _ = writeln!(self.requests, "{request}");
        let mut line = String::new();
        while self.answers.read_line(&mut line).unwrap() > 0 {
            if line == "\n" {
                return true;
            }
            line.clear();
        }
        false
    }

    /// One that is answered with how things stand.
    pub fn see(&mut self, request: &str) -> Seen {
        let mut seen = Seen::default();
        for line in self.ask(request) {
            let words: Vec<&str> = line.split(' ').collect();
            match words[..] {
                ["client", number, state, bytes] => {
                    let number = number.parse().unwrap();
                    let mut got = unhex(bytes);
                    let missing = self.offers.entry(number).or_insert(OFFER.len());
                    let offer = got.len().min(*missing);
                    assert_eq!(got[..offer], OFFER[OFFER.len() - *missing..][..offer]);
                    *missing -= offer;
                    got.drain(..offer);
                    let got = without_gmcp(&got);
                    let state = match state {
                        "closed" => None,
                        state => Some(state.parse().unwrap()),
                    };
                    seen.clients.insert(number, Client { state, got });
                }
                [
                    "body",
                    name,
                    room,
                    from,
                    home,
                    level,
                    trust,
                    by,
                    flags,
                    title,
                ] => seen.bodies.push(Body {
                    name: name.to_owned(),
                    room: room.parse().unwrap(),
                    pulled_from: Some(from.parse().unwrap()).filter(|room| *room != -1),
                    home: home.parse().unwrap(),
                    level: level.parse().unwrap(),
                    trust: trust.parse().unwrap(),
                    title: unhex(title),
                    by: Some(by.parse().unwrap()).filter(|by| *by != 0),
                    flags: flags.parse().unwrap(),
                }),
                _ => panic!("{request}: {line}"),
            }
        }
        seen
    }

    /// What it has written besides its log.
    fn output(&self) -> String {
        let output = fs::read(self.world.root.join("output")).unwrap();
        String::from_utf8_lossy(&output).into_owned()
    }

    /// Nobody is connected, and nobody has a character. A server that has ended is started again,
    /// so that a shorter history can be looked for that ends it.
    pub fn start_again(&mut self, seed: u64) {
        if self.process.try_wait().unwrap().is_some() {
            *self = Game::starting(self.program.clone(), self.watched.take(), self.local_time);
        }
        self.ask(&format!("new {seed}"));
        self.clear_history();
        self.offers.clear();
        self.last = 0;
    }

    /// Only between histories, after the last disconnect can no longer write.
    /// The recorder and its faults belong to the game, never to this cleanup.
    fn clear_history(&self) {
        use std::io::{ErrorKind, Result};

        fn clear(folder: &Path) -> Result<()> {
            let entries = fs::read_dir(folder)?.collect::<Result<Vec<_>>>()?;
            for entry in entries {
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    clear(&entry.path())?;
                } else if kind.is_file() {
                    fs::remove_file(entry.path())?;
                }
            }
            Ok(())
        }

        let lib = self.world.lib();
        assert!(fs::symlink_metadata(&lib).unwrap().is_dir());
        for name in ["players.d", "gods.d", "eqlist.d", "trackchar.list"] {
            let path = lib.join(name);
            let kind = match fs::symlink_metadata(&path) {
                Ok(info) => info.file_type(),
                Err(error)
                    if error.kind() == ErrorKind::NotFound
                        && matches!(name, "eqlist.d" | "trackchar.list") =>
                {
                    continue;
                }
                Err(error) => panic!("checking {name} between histories: {error}"),
            };
            if kind.is_symlink() {
                continue;
            }
            if name == "trackchar.list" {
                assert!(kind.is_file());
                fs::remove_file(path).unwrap();
            } else {
                assert!(kind.is_dir());
                clear(&path).unwrap();
            }
        }
    }

    /// The server is gone at once, and one like it starts with the saves that there are.
    pub fn crash(&mut self) {
        self.crash_by(libc::SIGKILL);
    }

    /// The same by another signal, for which the server may have an answer: it makes a crash save.
    pub fn crash_by(&mut self, signal: i32) {
        // SAFETY: plain kill(2) on our own child, which has not been waited for.
        unsafe { libc::kill(self.process.id().cast_signed(), signal) };
        self.starts_after_an_end();
    }

    /// This client types a line that ends the server, as `disk kills PATH` has it, and one like it
    /// starts with the files that there are.
    ///
    /// # Panics
    ///
    /// If the server goes on.
    #[must_use]
    pub fn dies_of(&mut self, client: u32, line: &str) -> bool {
        self.send(client, line);
        for _ in 0..40 {
            let _ = writeln!(self.requests, "pulse");
            let mut answer = String::new();
            let is_whole = |answer: &str| answer == "\n" || answer.ends_with("\n\n");
            while !is_whole(&answer) {
                if self.answers.read_line(&mut answer).unwrap_or(0) == 0 {
                    self.starts_after_an_end();
                    return true;
                }
            }
        }
        false
    }

    fn starts_after_an_end(&mut self) {
        self.process.wait().unwrap();
        if let Some((_, fault)) = &mut self.watched {
            *fault = Fault::None;
        }
        (self.process, self.requests, self.answers) = Game::launch(
            &self.program,
            &self.world,
            self.watched.as_ref(),
            self.local_time,
        );
        assert_eq!(self.answer(), ["ready"]);
        self.offers.clear();
        self.last = 0;
    }

    /// Somebody new, who is asked for a name after the next pulse. Also gives the greeting.
    pub fn connect(&mut self, address: &str) -> (u32, Vec<u8>) {
        let answer = self.ask(&format!("connect {address}"));
        self.last += 1;
        (
            self.last,
            unhex(answer[0].strip_prefix("greeting ").unwrap()),
        )
    }

    /// This client types a line, and a pulse goes by.
    pub fn types(&mut self, client: u32, line: &str) -> Client {
        self.send(client, line);
        let mut seen = self.see("pulse");
        seen.clients.remove(&client).expect("connected")
    }

    pub fn send(&mut self, client: u32, line: &str) {
        self.see(&format!(
            "send {client} {}",
            hex(format!("{line}\n").as_bytes())
        ));
    }

    /// Somebody new makes a character with this name and stands at the menu.
    pub fn make(&mut self, name: &str) -> u32 {
        let (client, _) = self.connect("10.0.0.1");
        self.see("pulse");
        for line in [name, "y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", ""] {
            self.types(client, line);
        }
        assert_eq!(self.types(client, "x").state, Some(state::MENU), "{name}");
        client
    }

    /// The directory with the files of the world and the saves.
    pub fn lib(&self) -> PathBuf {
        self.world.lib()
    }

    /// What the save of this character has, by the names that drive/session.c gives them, or
    /// nothing if there is none.
    pub fn saved(&mut self, name: &str) -> BTreeMap<String, String> {
        let lines = self.ask(&format!("saved {name}"));
        let parts = lines.iter().map(|line| line.split_once(' ').unwrap());
        parts
            .map(|(what, value)| (what.to_owned(), value.to_owned()))
            .collect()
    }

    /// What the C library makes of a password.
    pub fn crypt(&mut self, typed: &[u8], salt: &[u8]) -> Vec<u8> {
        let question = format!("hash {} {}", hex(typed), hex(salt));
        self.ask(&question).remove(0).into_bytes()
    }

    /// What the server says of this topic, without colors and all at once.
    pub fn help(&mut self, topic: &[u8]) -> Vec<u8> {
        let answer = self.ask(&format!("help {}", hex(topic)));
        unhex(answer[0].strip_prefix("text ").unwrap())
    }

    /// What the sanitizers have said until now.
    pub fn sanitizer_reports(&self) -> Vec<String> {
        self.world.sanitizer_reports()
    }

    pub fn log(&self) -> String {
        self.world.log()
    }

    /// It ends, and what it has written goes. A test that fails leaves that to look at.
    pub fn end(self) {
        let Game {
            world,
            mut process,
            requests,
            answers,
            ..
        } = self;
        drop((requests, answers));
        assert!(process.wait().unwrap().success());
        world.delete();
    }
}
