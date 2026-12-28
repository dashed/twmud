//! A real `tw serve --time-travel`, rewound, undone, crashed and stopped in orders that a seed
//! generates, while one character plays. `tw` logs its own steps (`TW_TIMELINE_EVENTS`), and
//! spock checks every log against the model `recording` of spec/timetravel_trace.slow.
//!
//! `tw` writes that log, so the test also checks what the log cannot vouch for:
//!
//! - one live server: of the server's processes, live and frozen, exactly one runs its game
//!   loop (uses the processor), and it is the one that `tw` names in its lock file;
//! - one moment: the save on the disk and the character in the game are a pair that the test
//!   saw together in this timeline, and after an undo the very pair that the undo returns to.
//!
//! The character marks each moment with an alias, `mark N`, which `play` sets to a new number:
//! the game lists it, and the save holds it. Connections are never closed while the character
//! plays, because closing one saves the character. After a rewind, a connection that the past
//! does not know is left open and unused, since an undo may bring it back.
//!
//! Each check is shown to fail: logs with a step removed or changed are rejected, and libraries
//! built with a bug on purpose (`TW_BREAK` in runner/native/timetravel.c) are caught at the
//! step where the bug shows.
//!
//! The last tests watch a replay (`tw replay --watch`) of two players, recorded with
//! `tw serve --record`, and one made with an older library.
//!
//! `TIMELINE_RUNS=N` plays N runs instead of 3, from the seeds `TIMELINE_SEED` (1 by default)
//! and up. A failure names the seed of its run: `TIMELINE_SEED=S TIMELINE_RUNS=1` plays it
//! again, though the moments that a rewind finds depend on timing.
#![cfg(target_os = "macos")]

use std::fmt;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::side_by_side;
use crate::supervisor::tw;
use conformance::asked::Asked;
use conformance::compile::{self, Build};
use conformance::playable::{PASSWORD, character, named};
use conformance::save::Save;
use conformance::server::{Client, Ports, World, tail};
use conformance::{repo, scratch_for_process};
use ephyra::Source;
use serde_json::Value;
use spock_trace::{CoverageSuite, Matched, Rejected};

const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/timetravel_trace.slow");
const MODEL: &str = "recording";
const NAME: &str = "proptime";
/// A copy every second, instead of every 10, so that a short run has moments to go back to.
const EVERY_MS: &str = "1000";
const PATIENCE: Duration = Duration::from_secs(20);
/// How long a server that wakes may take to greet the connections it knows.
const GREETING: Duration = Duration::from_millis(500);

// ---- Steps ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Whichever of log in, play, save or quit the character can, as the seed chooses.
    Game,
    /// Connect, if no connection reaches the live server, and enter the game from the menu.
    LogIn,
    /// Set the mark to a new number.
    Play,
    Save,
    /// Leave the game for the menu, which saves the character.
    Quit,
    /// Wait for `tw` to make a copy of the server.
    Copy,
    /// `tw rewind` this many seconds.
    Rewind(u64),
    Undo,
    /// The live server ends with this signal, and `tw` starts another.
    Crash(i32),
    /// A rewind that fails because the live server does not freeze in time.
    StuckPresent,
    /// A rewind that fails because the copy does not wake.
    StuckPast,
}

#[derive(Clone, Copy, Debug)]
enum Block {
    /// A rewind, an undo and an undo of the undo, with play between them.
    RewindUndoUndo,
    RewindRewind,
    Crash(i32),
    StuckPresent,
    StuckPast,
}

/// What each run does at least, in an order and with play between that the seed chooses. A
/// crash and a rewind that misses each make `tw` wait 5 seconds; the default runs (seeds 1 to
/// 3) have one each, side by side, and show every step of the log between them.
const RUNS: [&[Block]; 6] = [
    &[Block::StuckPresent, Block::Crash(libc::SIGKILL)],
    &[Block::RewindRewind, Block::Crash(libc::SIGSEGV)],
    &[Block::RewindUndoUndo, Block::StuckPresent],
    &[Block::RewindUndoUndo, Block::StuckPast],
    &[Block::Crash(libc::SIGKILL), Block::RewindUndoUndo],
    &[Block::StuckPast, Block::RewindRewind],
];

fn plan(g: &mut Source, blocks: &[Block]) -> Vec<Step> {
    let mut blocks = blocks.to_vec();
    for i in (1..blocks.len()).rev() {
        blocks.swap(i, g.index(i + 1));
    }
    let ago = |g: &mut Source| *g.pick(&[0, 1, 2, 3, 5]);
    let game = |g: &mut Source, steps: &mut Vec<Step>, most: usize| {
        steps.extend((0..g.int(0..=most)).map(|_| Step::Game));
    };
    let mut steps = vec![Step::Game];
    for block in blocks {
        game(g, &mut steps, 2);
        match block {
            Block::RewindUndoUndo => {
                steps.push(Step::Rewind(ago(g)));
                game(g, &mut steps, 2);
                steps.push(Step::Undo);
                game(g, &mut steps, 1);
                steps.push(Step::Undo);
            }
            Block::RewindRewind => {
                steps.push(Step::Rewind(ago(g)));
                game(g, &mut steps, 1);
                steps.push(Step::Rewind(ago(g)));
            }
            Block::Crash(signal) => steps.push(Step::Crash(signal)),
            Block::StuckPresent => steps.push(Step::StuckPresent),
            Block::StuckPast => steps.push(Step::StuckPast),
        }
    }
    game(g, &mut steps, 2);
    steps
}

// ---- Checks --------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check {
    /// spock accepts the log.
    Log,
    OneLiveServer(usize),
    OneMoment,
}

/// A check that failed, and what it saw.
type Broken = (Check, String);

#[derive(Debug)]
struct Failure {
    seed: u64,
    /// The step, from 0, which is starting `tw`.
    step: usize,
    name: String,
    check: Check,
    detail: String,
    /// The line of the log that spock rejected.
    line: Option<String>,
    /// The run's directory, left to look at.
    root: PathBuf,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TIMELINE_SEED={}: {:?} fails at step {} ({}) in {}: {}",
            self.seed,
            self.check,
            self.step,
            self.name,
            self.root.display(),
            self.detail
        )
    }
}

/// The character in the game, and its save, by their marks. 0 is no mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Moment {
    /// The mark in the game, while the character plays.
    playing: Option<u32>,
    saved: u32,
}

// ---- `tw serve` ---------------------------------------------------------------------------

struct Serve {
    child: Child,
    said: PathBuf,
    root: PathBuf,
    /// The server binary, which names the server's processes.
    server: PathBuf,
    port: u16,
    stopped: bool,
    _ports: Ports,
}

impl Serve {
    /// `tw serve` with `options`, such as `--time-travel`.
    fn start(world: &World, server: &Path, options: &[&str]) -> Serve {
        let ports = Ports::reserve();
        let said = world.root.join("tw.out");
        let file = File::create(&said).unwrap();
        let child = Command::new(tw())
            .current_dir(repo())
            .arg("serve")
            .args(options)
            .args(["--port", &ports.first.to_string()])
            .arg("--dir")
            .arg(&world.root)
            .env("TW_SERVER", server)
            .env("TW_TIMELINE_EVENTS", world.root.join("timeline.jsonl"))
            .env("TW_EVENTS", world.root.join("tw.jsonl"))
            .env("TW_TIMELINE_EVERY_MS", EVERY_MS)
            .stdin(Stdio::null())
            .stdout(file.try_clone().unwrap())
            .stderr(file)
            .spawn()
            .unwrap();
        let serve = Serve {
            child,
            said,
            root: world.root.clone(),
            server: fs::canonicalize(server).unwrap(),
            port: ports.first,
            stopped: false,
            _ports: ports,
        };
        serve.wait_until_it_says("server is ready", 1);
        serve
    }

    fn said(&self) -> String {
        fs::read_to_string(&self.said).unwrap_or_default()
    }

    fn wait_until_it_says(&self, text: &str, times: usize) {
        self.wait_for(&format!("tw to say {text:?}"), || {
            self.said().matches(text).count() >= times
        });
    }

    fn wait_for(&self, what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(
                start.elapsed() < PATIENCE,
                "waited for {what}; tw said:\n{}",
                tail(&self.said(), 20)
            );
            sleep(Duration::from_millis(20));
        }
    }

    fn next_copy(&self) {
        let copies = self.logged("snapshot");
        self.wait_for("a copy", || self.logged("snapshot") > copies);
    }

    /// How many times `tw` has logged `action`, in all its logs.
    fn logged(&self, action: &str) -> usize {
        let action = format!("\"action\":\"{action}\"");
        logs(&self.root)
            .iter()
            .map(|l| l.matches(&action).count())
            .sum()
    }

    /// `tw rewind ARGS`: whether it went well, and what it said.
    fn rewind(&self, args: &[&str]) -> (bool, String) {
        let output = Command::new(tw())
            .current_dir(repo())
            .arg("rewind")
            .args(args)
            .arg("--dir")
            .arg(&self.root)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned()
            + &String::from_utf8_lossy(&output.stderr);
        (output.status.success(), text)
    }

    /// The server that `tw` says is live, from its lock file.
    fn live(&self) -> i32 {
        let lock = fs::read_to_string(self.root.join("tw.lock")).unwrap();
        let line = lock.lines().find_map(|l| l.strip_prefix("server "));
        line.expect("a server in the lock file").parse().unwrap()
    }

    /// Every server that `tw` started. Each began a process group, which its copies share.
    fn groups(&self) -> Vec<i32> {
        let text = fs::read_to_string(self.root.join("tw.jsonl")).unwrap_or_default();
        let events = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok());
        let starts = events.filter(|e| e["event"] == "server_starts");
        starts
            .map(|e| e["server"].as_i64().unwrap() as i32)
            .collect()
    }

    /// The server's processes, live and frozen.
    fn servers(&self) -> Vec<i32> {
        let groups = self.groups();
        let pids = groups.iter().flat_map(|g| group(*g));
        pids.filter(|pid| program(*pid).as_deref() == Some(self.server.as_path()))
            .collect()
    }

    /// A frozen copy waits in read(2). Require processor time to advance in two
    /// separate intervals for the same process. A 250 ms pulse
    /// can miss a 300 ms interval when the machine is busy. Keep every advance
    /// we saw, including advances by another server, across six samples.
    fn running(&self) -> Vec<i32> {
        let mut clocks: Vec<_> = self
            .servers()
            .into_iter()
            .filter_map(|pid| Some((pid, cpu_time(pid)?, 0)))
            .collect();
        for _ in 0..6 {
            sleep(Duration::from_millis(300));
            for (pid, last, advances) in &mut clocks {
                if let Some(now) = cpu_time(*pid) {
                    if now > *last {
                        *advances += 1;
                    }
                    *last = now;
                }
            }
            // A second process may just be settling into its wait. If it
            // moved once, watch for another advance before accepting one.
            if clocks.iter().any(|c| c.2 >= 2) && !clocks.iter().any(|c| c.2 == 1) {
                break;
            }
        }
        clocks
            .into_iter()
            .filter_map(|(pid, _, n)| (n >= 2).then_some(pid))
            .collect()
    }

    /// Ctrl-C, which saves the character. False if `tw` did not end well.
    fn stop(&mut self) -> bool {
        let held = self.root.join("lib/.tw-held");
        let release = held.with_file_name(".tw-free");
        let mut expected = held.exists().then(|| {
            let group = self.groups()[0];
            format!("waiting for the remaining processes in server group {group}")
        });
        // SAFETY: our own child, which has not been waited for.
        unsafe { libc::kill(self.child.id() as i32, libc::SIGINT) };
        let start = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                self.stopped = status.success();
                assert!(
                    expected.is_none(),
                    "tw never waited for the unannounced copy"
                );
                assert!(!release.exists(), "the unannounced copy did not leave");
                return self.stopped;
            }
            if expected.as_ref().is_some_and(|s| self.said().contains(s)) {
                assert_eq!(self.logged("server_is_gone"), 1);
                assert_eq!(self.logged("restart"), 0);
                assert!(!self.servers().is_empty());
                fs::rename(&held, &release).unwrap();
                expected = None;
            }
            assert!(start.elapsed() < PATIENCE, "tw does not stop");
            sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Serve {
    /// Leave nothing running when a run fails: copies outlive a `tw` that is killed.
    fn drop(&mut self) {
        if !self.stopped {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        // A successful exit can itself be the bug: the assertion in
        // finish may just have found one of this run's copies left.
        for pid in self.servers() {
            // SAFETY: kill(2) on a process that runs our server binary, in a group of ours.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
}

/// The time travel logs in `root`, one for each server that `tw` started, each up to its last
/// whole line.
fn logs(root: &Path) -> Vec<String> {
    let first = root.join("timeline.jsonl");
    let others = (2..).map(|n| first.with_extension(format!("jsonl.{n}")));
    let whole = |text: String| match text.rfind('\n') {
        Some(end) => text[..=end].to_owned(),
        None => String::new(),
    };
    [first.clone()]
        .into_iter()
        .chain(others)
        .map_while(|f| fs::read_to_string(f).ok())
        .map(whole)
        .collect()
}

/// Where the logs end: how many there are, and how many lines the last one has.
fn position(logs: &[String]) -> (usize, usize) {
    let lines = logs.last().map_or(0, |l| l.lines().count());
    (logs.len(), lines)
}

/// Check logs side by side: each check takes a second in a test build.
fn check(logs: &[String]) -> Vec<Result<Matched, Rejected>> {
    let checks = logs
        .iter()
        .map(|log| Box::new(move || spock_trace::check_str(SPEC, Some(MODEL), log)) as Box<_>);
    side_by_side(checks.collect())
}

fn group(pgid: i32) -> Vec<i32> {
    let mut pids = vec![0i32; 4096];
    let size = (pids.len() * size_of::<i32>()) as i32;
    // SAFETY: the buffer is as large as we say.
    unsafe { libc::proc_listpgrppids(pgid, pids.as_mut_ptr().cast(), size) };
    pids.retain(|pid| *pid > 0);
    pids
}

pub(super) fn program(pid: i32) -> Option<PathBuf> {
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is as large as we say.
    let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    if n <= 0 {
        return None;
    }
    path.truncate(n as usize);
    Some(PathBuf::from(String::from_utf8(path).ok()?))
}

/// The processor time that `pid` has used, in the kernel's units.
fn cpu_time(pid: i32) -> Option<u64> {
    // SAFETY: rusage_info_v0 is plain data, and the kernel fills in that flavor.
    unsafe {
        let mut info: libc::rusage_info_v0 = std::mem::zeroed();
        let buffer = (&mut info as *mut libc::rusage_info_v0).cast();
        match libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V0, buffer) {
            0 => Some(info.ri_user_time + info.ri_system_time),
            _ => None,
        }
    }
}

fn signal(pid: i32, signal: i32) {
    // SAFETY: kill(2) on a server of the run.
    unsafe { libc::kill(pid, signal) };
}

// ---- A run ---------------------------------------------------------------------------------

/// Where the connection that the live server knows is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Menu,
    Game,
}

struct Run {
    seed: u64,
    world: World,
    serve: Serve,
    g: Source,
    /// Every connection that some server may still know. `current` is the live server's.
    connections: Vec<Client>,
    current: Option<(usize, At)>,
    now: Moment,
    /// The moments of the live server's timeline, oldest first.
    history: Vec<Moment>,
    /// Those of the timeline that `tw rewind --undo` returns to.
    undo: Option<Vec<Moment>>,
    marks: u32,
    /// How many servers `tw` has started.
    servers: usize,
    /// Each step from "start", and the [`position`] of the logs after it.
    done: Vec<(String, (usize, usize))>,
}

impl Run {
    fn start(seed: u64, server: &Path) -> Result<Run, Failure> {
        let world = World::new("timeline");
        let mut save = named(character(&mut Source::new(seed, 30)), NAME);
        save.aliases.clear();
        fs::write(world.save_path(NAME), save.encode()).unwrap();
        let serve = Serve::start(&world, server, &["--time-travel"]);
        serve.wait_for("a copy", || serve.logged("snapshot") > 0);
        let now = Moment {
            playing: None,
            saved: 0,
        };
        let mut run = Run {
            seed,
            world,
            serve,
            g: Source::new(seed, 30),
            connections: Vec::new(),
            current: None,
            now,
            history: vec![now],
            undo: None,
            marks: 0,
            servers: 1,
            done: Vec::new(),
        };
        run.done("start".into(), Ok(()))?;
        Ok(run)
    }

    /// What the run did, for a failure.
    fn report(&self) -> String {
        let steps: Vec<&str> = self.done.iter().map(|(name, _)| name.as_str()).collect();
        let seen = match self.current {
            Some((i, _)) => tail(&self.connections[i].transcript(), 30),
            None => String::new(),
        };
        let servers = self.serve.servers();
        let ps = Command::new("ps")
            .args(["-o", "pid,stat,time,etime"])
            .args(
                servers
                    .iter()
                    .flat_map(|p| ["-p".to_owned(), p.to_string()]),
            )
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        format!(
            "\nsteps: {}\ntw said:\n{}\nthe connection:\n{seen}\nservers (live {}):\n{ps}",
            steps.join(", "),
            tail(&self.serve.said(), 15),
            self.serve.live()
        )
    }

    fn failure(&self, step: usize, (check, detail): Broken, line: Option<String>) -> Failure {
        Failure {
            seed: self.seed,
            step,
            name: self.done[step].0.clone(),
            check,
            detail: detail + &self.report(),
            line,
            root: self.world.root.clone(),
        }
    }

    /// Note a step as done, and what its checks found.
    fn done(&mut self, name: String, checked: Result<(), Broken>) -> Result<(), Failure> {
        self.done.push((name, position(&logs(&self.serve.root))));
        checked.map_err(|broken| self.failure(self.done.len() - 1, broken, None))
    }

    fn take(&mut self, step: Step) -> Result<(), Failure> {
        let step = match (step, self.current) {
            (Step::Game, Some((_, At::Game))) => {
                *self
                    .g
                    .weighted(&[(3, Step::Play), (2, Step::Save), (1, Step::Quit)])
            }
            (Step::Game, _) => Step::LogIn,
            (step, _) => step,
        };
        let (name, checked) = self.act(step);
        self.done(name, checked)?;
        let saved = self.saved();
        if saved != self.now.saved {
            let detail = format!("the save has mark {saved}, in {:?}", self.now);
            return Err(self.failure(self.done.len() - 1, (Check::OneMoment, detail), None));
        }
        Ok(())
    }

    /// Take a step, and check what the log does not show.
    fn act(&mut self, step: Step) -> (String, Result<(), Broken>) {
        match step {
            Step::Game => unreachable!(),
            Step::LogIn => ("log in".into(), self.log_in()),
            Step::Play => {
                self.marks += 1;
                let mark = self.marks;
                self.client(At::Game).send(format!("alias mark {mark}"));
                let listed = self.listed();
                self.moved(Moment {
                    playing: Some(mark),
                    ..self.now
                });
                let checked = match listed == mark {
                    true => Ok(()),
                    false => Err((Check::OneMoment, format!("the game lists mark {listed}"))),
                };
                (format!("play {mark}"), checked)
            }
            Step::Save => {
                self.client(At::Game).send("save");
                self.client(At::Game).expect("Saving.");
                self.moved(Moment {
                    saved: self.now.playing.unwrap(),
                    ..self.now
                });
                ("save".into(), Ok(()))
            }
            Step::Quit => {
                self.client(At::Game).send("quit");
                self.client(At::Game).expect("Pick one: ");
                self.current = self.current.map(|(i, _)| (i, At::Menu));
                self.moved(Moment {
                    playing: None,
                    saved: self.now.playing.unwrap(),
                });
                ("quit".into(), Ok(()))
            }
            Step::Copy => {
                self.serve.next_copy();
                ("a copy".into(), Ok(()))
            }
            Step::Rewind(ago) => {
                let name = format!("rewind {ago}s");
                let (ok, said) = self.serve.rewind(&[&format!("{ago}s")]);
                assert!(ok, "{name}: {said}");
                (
                    name,
                    self.one_live().and_then(|()| self.travelled(false, &said)),
                )
            }
            Step::Undo => {
                let (ok, said) = self.serve.rewind(&["--undo"]);
                assert!(ok, "undo: {said}");
                let checked = self.one_live().and_then(|()| self.travelled(true, &said));
                ("undo".into(), checked)
            }
            Step::Crash(number) => (format!("crash ({number})"), self.crash(number)),
            Step::StuckPresent => {
                // `tw` sends the order to freeze only when it is not waiting for a copy:
                // just after one, and again if it was waiting all the same.
                let returned = self.serve.logged("returned");
                for attempt in 1.. {
                    self.serve.next_copy();
                    let live = self.serve.live();
                    let gave_up = self.serve.logged("give_up_on_present");
                    signal(live, libc::SIGSTOP);
                    let (ok, said) = self.serve.rewind(&["1s"]);
                    signal(live, libc::SIGCONT);
                    assert!(!ok && said.contains("does not answer"), "{said}");
                    if self.serve.logged("give_up_on_present") > gave_up {
                        break;
                    }
                    assert!(attempt < 3, "`tw` was waiting for a copy each time");
                }
                // It freezes late, and `tw` lets it go on.
                let serve = &self.serve;
                serve.wait_for("the present to go on", || {
                    serve.logged("returned") > returned
                });
                let checked = self.one_live().and_then(|()| self.unchanged());
                ("a rewind that the present misses".into(), checked)
            }
            Step::StuckPast => {
                let live = self.serve.live();
                let frozen: Vec<i32> = self.serve.servers();
                let frozen: Vec<i32> = frozen.into_iter().filter(|p| *p != live).collect();
                frozen.iter().for_each(|p| signal(*p, libc::SIGSTOP));
                let (ok, said) = self.serve.rewind(&["1s"]);
                frozen.iter().for_each(|p| signal(*p, libc::SIGCONT));
                assert!(!ok && said.contains("cannot run"), "{said}");
                let checked = self.one_live().and_then(|()| self.unchanged());
                ("a rewind that the past misses".into(), checked)
            }
        }
    }

    fn moved(&mut self, next: Moment) {
        self.now = next;
        self.history.push(next);
    }

    fn saved(&self) -> u32 {
        let bytes = fs::read(self.world.save_path(NAME)).expect("the save");
        let save = Save::decode(&bytes).expect("a save that reads");
        let marked = save.aliases.iter().find(|(p, _)| p == b"mark");
        marked.map_or(0, |(_, a)| String::from_utf8_lossy(a).parse().unwrap())
    }

    /// The connection that the live server knows, which must be `at` there.
    fn client(&mut self, at: At) -> &mut Client {
        let (i, now) = self.current.expect("a connection");
        assert_eq!(now, at, "a step for elsewhere");
        &mut self.connections[i]
    }

    /// The mark that the game lists.
    fn listed(&mut self) -> u32 {
        let client = self.client(At::Game);
        client.send("alias");
        client.expect("Your aliases:");
        let list = client.expect("/20)");
        let marked = list.lines().find_map(|l| l.trim().strip_prefix("mark: "));
        marked.map_or(0, |n| n.trim().parse().unwrap())
    }

    fn log_in(&mut self) -> Result<(), Broken> {
        if self.current.is_none() {
            let mut client = Client::connect(self.serve.port).expect("connect");
            client.log_in(NAME, PASSWORD);
            self.connections.push(client);
            self.current = Some((self.connections.len() - 1, At::Menu));
        }
        let client = self.client(At::Menu);
        client.send("1");
        client.expect("watch your back!");
        self.current = self.current.map(|(i, _)| (i, At::Game));
        let listed = self.listed();
        self.moved(Moment {
            playing: Some(listed),
            ..self.now
        });
        match listed == self.now.saved {
            true => Ok(()),
            false => Err((Check::OneMoment, format!("the game loaded mark {listed}"))),
        }
    }

    fn one_live(&self) -> Result<(), Broken> {
        let running = self.serve.running();
        let live = self.serve.live();
        match running == [live] {
            true => Ok(()),
            false => Err((
                Check::OneLiveServer(running.len()),
                format!("the servers that run: {running:?}; `tw` names {live}"),
            )),
        }
    }

    /// After a rewind or an undo: which connection does the live server know, and where is
    /// it? Then the moment must be one of this timeline, or, after an undo, the one it left.
    fn travelled(&mut self, undone: bool, said: &str) -> Result<(), Broken> {
        let saved = self.saved();
        self.current = None;
        let start = Instant::now();
        'greeted: while start.elapsed() < GREETING {
            for (i, client) in self.connections.iter_mut().enumerate() {
                let greetings = ["*** Time goes back", "*** The rewind is undone"];
                if let Some((_, first)) = client.wait_for(&greetings, Duration::from_millis(20)) {
                    let greeting = if undone {
                        "The rewind is undone. Time goes on where it was.".to_owned()
                    } else {
                        let time = said
                            .strip_prefix("went back ")
                            .and_then(|line| line.split_once("; "))
                            .ok_or_else(|| (Check::OneMoment, "missing rewind duration".into()))?;
                        format!("Time goes back {}.", time.0)
                    };
                    let end = client.wait_for(&[" ***\r\n"], GREETING);
                    let expected = format!("\r\n*** {greeting} ***\r\n");
                    if !end.is_some_and(|(_, rest)| (first + &rest).ends_with(&expected)) {
                        return Err((Check::OneMoment, "incomplete timeline greeting".into()));
                    }
                    // A moment can hold a command that came in one read with the one before
                    // it, and the past runs it first. It has, since `one_live` saw it run for
                    // two pulses: skip what it printed, or the probe takes it for its answer.
                    while client
                        .wait_for(&["> "], Duration::from_millis(50))
                        .is_some()
                    {}
                    self.current = Some((i, At::Menu));
                    break 'greeted;
                }
            }
        }
        let playing = match self.current {
            Some(_) => self.probe(),
            None => None,
        };
        let seen = Moment { playing, saved };
        let broken = |what: String| Err((Check::OneMoment, what));
        if undone {
            let mut other = self.undo.take().expect("a rewind to undo");
            std::mem::swap(&mut other, &mut self.history);
            self.undo = Some(other);
            let left = *self.history.last().unwrap();
            if seen != left {
                return broken(format!("{seen:?} after the undo, which left {left:?}"));
            }
        } else {
            let Some(at) = self.history.iter().rposition(|m| *m == seen) else {
                return broken(format!("{seen:?} is none of {:?}", self.history));
            };
            let mut past = self.history[..=at].to_vec();
            std::mem::swap(&mut past, &mut self.history);
            self.undo = Some(past);
        }
        self.now = seen;
        Ok(())
    }

    /// Bring the current connection to the menu or into the game, from wherever the past has
    /// it, and return the mark in the game.
    fn probe(&mut self) -> Option<u32> {
        let (i, _) = self.current.unwrap();
        let client = &mut self.connections[i];
        client.send("alias");
        let places = ["/20)", "Pick one: ", "(Y/N)? ", "Password: "];
        let (place, text) = client.wait_for(&places, PATIENCE).expect("an answer");
        match place {
            0 => {
                self.current = Some((i, At::Game));
                let marked = text.lines().find_map(|l| l.trim().strip_prefix("mark: "));
                Some(marked.map_or(0, |n| n.trim().parse().unwrap()))
            }
            1 => None,
            2 => {
                // At the greeting, it took the word for a name.
                client.send("n");
                client.expect("what IS it, then? ");
                client.log_in(NAME, PASSWORD);
                None
            }
            _ => {
                // At the password, it took the word for a wrong one.
                client.send(PASSWORD);
                client.expect("PRESS RETURN: ");
                client.send("");
                client.expect("Pick one: ");
                None
            }
        }
    }

    /// After a rewind that failed, the game is where it was.
    fn unchanged(&mut self) -> Result<(), Broken> {
        if let Some((_, At::Game)) = self.current {
            let listed = self.listed();
            if Some(listed) != self.now.playing {
                let what = format!("the game lists mark {listed}, in {:?}", self.now);
                return Err((Check::OneMoment, what));
            }
        }
        Ok(())
    }

    fn crash(&mut self, number: i32) -> Result<(), Broken> {
        signal(self.serve.live(), number);
        self.servers += 1;
        self.serve
            .wait_until_it_says("server is ready", self.servers);
        // A server that crashes saves the characters in the game first; one that is killed
        // cannot.
        let saved = match (number, self.now.playing) {
            (libc::SIGSEGV, Some(mark)) => mark,
            _ => self.now.saved,
        };
        self.connections.clear();
        self.current = None;
        self.now = Moment {
            playing: None,
            saved,
        };
        self.history = vec![self.now];
        self.undo = None;
        self.one_live()
    }

    /// Check every log. A line that spock rejects belongs to the step during which `tw`
    /// wrote it.
    fn check_logs(&self) -> Result<Played, Failure> {
        let logs = logs(&self.serve.root);
        let mut matched = Vec::new();
        for (i, (log, checked)) in logs.iter().zip(check(&logs)).enumerate() {
            let rejected = match checked {
                Ok(one) => {
                    matched.push(one);
                    continue;
                }
                Err(rejected) => rejected,
            };
            let n = rejected.line.unwrap_or_else(|| panic!("{rejected}")) as usize;
            let line = log.lines().nth(n - 1).map(str::to_owned);
            let step = self.done.iter().position(|(_, end)| *end >= (i + 1, n));
            let step = step.unwrap_or(self.done.len() - 1);
            let detail = format!("log {} line {n}: {rejected}", i + 1);
            return Err(self.failure(step, (Check::Log, detail), line));
        }
        Ok(Played { logs, matched })
    }

    /// Ctrl-C, which saves the character, and the last checks.
    fn finish(mut self) -> Result<Played, Failure> {
        if let Some(mark) = self.now.playing {
            self.now.saved = mark;
        }
        assert!(self.serve.stop(), "tw ended badly{}", self.report());
        let saved = self.saved();
        let checked = match saved == self.now.saved {
            true => Ok(()),
            false => Err((Check::OneMoment, format!("stopped with mark {saved}"))),
        };
        self.done("stop".into(), checked)?;
        let left = self.serve.servers();
        assert!(left.is_empty(), "servers left: {left:?}");
        let played = self.check_logs()?;
        assert_eq!(played.logs.len(), self.servers, "a log for each server");
        let Run { world, serve, .. } = self;
        drop(serve);
        world.delete();
        Ok(played)
    }
}

/// The logs of a run, which spock accepts.
struct Played {
    logs: Vec<String>,
    matched: Vec<Matched>,
}

/// Play `steps` with `server`: the logs, or the first check that failed.
fn play(
    seed: u64,
    server: &Path,
    steps: impl FnOnce(&mut Source) -> Vec<Step>,
) -> Result<Played, Failure> {
    let mut run = Run::start(seed, server)?;
    for step in steps(&mut run.g) {
        run.take(step)?;
    }
    run.finish()
}

// ---- The runs ------------------------------------------------------------------------------

/// The generated runs, played once for the tests that need them.
fn played() -> &'static [Played] {
    static PLAYED: OnceLock<Vec<Played>> = OnceLock::new();
    PLAYED.get_or_init(|| {
        let server = compile::server(Build::Normal);
        let first = Asked::TimelineSeed.number().unwrap_or(1);
        let runs = Asked::TimelineRuns.number().unwrap_or(3);
        let seeds: Vec<u64> = (first..first + runs).collect();
        let mut played = Vec::new();
        for some in seeds.chunks(3) {
            let jobs: Vec<Box<dyn FnOnce() -> Played + Send + '_>> = some
                .iter()
                .map(|&seed| {
                    let server = &server;
                    Box::new(move || {
                        let blocks = RUNS[(seed % RUNS.len() as u64) as usize];
                        play(seed, server, |g| plan(g, blocks)).unwrap_or_else(|f| panic!("{f}"))
                    }) as Box<_>
                })
                .collect();
            played.extend(side_by_side(jobs));
        }
        played
    })
}

/// Steps of the model that no recording shows, and why.
const NOT_SHOWN: [(&str, &str); 8] = [
    (
        "pick_up",
        "the model `recording` leaves the game out; the test checks it instead (one moment)",
    ),
    ("drop_item", "the game, as above"),
    ("save", "the game, as above"),
    ("quit", "the game, as above"),
    ("log_in", "the game, as above"),
    ("read_data", "the game, as above"),
    (
        "stray_signal",
        "a frozen server ignores signals (STOPPED_BY_SIGNAL is false), so none wakes it",
    ),
    (
        "tw_is_killed",
        "`tw` writes the log, so it cannot log its own death",
    ),
];

/// Every run conforms, and together they take every step that a recording can show.
#[test]
fn rewinds_conform_to_the_spec() {
    let mut suite = CoverageSuite::new();
    for matched in played().iter().flat_map(|p| &p.matched) {
        suite.record(matched);
    }
    let mut missing: Vec<String> = suite
        .missing_actions()
        .into_iter()
        .map(|a| a.rsplit("::").next().unwrap().to_owned())
        .collect();
    missing.sort();
    let mut not_shown: Vec<&str> = NOT_SHOWN.iter().map(|(a, _)| *a).collect();
    not_shown.sort();
    assert_eq!(missing, not_shown, "the steps that no recording shows");
}

/// The log check can fail: a real log with a step taken out or changed is rejected there.
#[test]
fn wrong_logs_are_rejected() {
    let logs = played().iter().flat_map(|p| &p.logs);
    let log = logs.into_iter().find(|l| l.contains("\"swap\""));
    let lines: Vec<Value> = log
        .expect("a log with a rewind")
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let at = |action: &str| lines.iter().position(|l| l["action"] == action).unwrap();

    // The past wakes before the files are swapped.
    let mut no_swap = lines.clone();
    no_swap.remove(at("swap"));

    // The past arrives, and the live server stays the same.
    let mut no_arrival = lines.clone();
    let arrive = at("arrive");
    no_arrival[arrive]["state"]["live"] = lines[arrive - 1]["state"]["live"].clone();

    // A copy whose files are those at lib/.
    let mut shared = lines.clone();
    let snapshot = at("snapshot");
    let copy = lines[snapshot]["args"][1].as_str().unwrap();
    shared[snapshot]["state"][format!("trees[{copy}].at")] = "Lib".into();

    let logs = [&lines, &no_swap, &no_arrival, &shared];
    let text = |lines: &Vec<Value>| lines.iter().map(|l| format!("{l}\n")).collect();
    let checked = check(&logs.map(text));
    let rejected_at: Vec<Option<usize>> = checked
        .into_iter()
        .map(|c| c.err().map(|r| r.line.unwrap() as usize - 1))
        .collect();
    let expected = [None, Some(at("swap")), Some(arrive), Some(snapshot)];
    assert_eq!(rejected_at, expected, "the real log, then the wrong ones");
}

// ---- Libraries with a bug ------------------------------------------------------------------

/// The bugs that `TW_BREAK` puts in the library: the steps that show each, the check that
/// must catch it, and the step at which it must.
const BUGS: [(u32, &[Step], Check, usize); 3] = [
    // The log says that the first copy's files are at lib/: at the start.
    (1, &[Step::LogIn], Check::Log, 0),
    // The present goes on beside the past: at the rewind.
    (
        2,
        &[Step::LogIn, Step::Copy, Step::Rewind(0)],
        Check::OneLiveServer(2),
        3,
    ),
    // The past plays in the files of the present, which are no longer at lib/. Nothing differs
    // until it writes them: at the first save.
    (
        3,
        &[
            Step::LogIn,
            Step::Copy,
            Step::Rewind(0),
            Step::Play,
            Step::Save,
        ],
        Check::OneMoment,
        5,
    ),
];

/// The server, with a library built with bug `n`.
fn with_bug(n: u32) -> PathBuf {
    let dir = scratch_for_process(&format!("timeline-bug-{n}"));
    let source = repo().join("runner/native/timetravel.c");
    with_library(&dir, &source, &[&format!("-DTW_BREAK={n}")])
}

/// The server in `dir`, with a library built there from `source`.
fn with_library(dir: &Path, source: &Path, options: &[&str]) -> PathBuf {
    let server = dir.join("thievesworld");
    fs::copy(compile::server(Build::Normal), &server).unwrap();
    let library = "libtwtime.dylib";
    let built = Command::new("cc")
        .args(["-std=gnu11", "-O1", "-g", "-dynamiclib", "-lc++"])
        .args(options)
        .args(["-install_name", &format!("@loader_path/{library}"), "-o"])
        .arg(dir.join(library))
        .arg(source)
        .status()
        .unwrap();
    assert!(
        built.success(),
        "could not build {} {options:?}",
        source.display()
    );
    server
}

/// Each check fails at the step where the bug shows, and not before.
#[test]
fn broken_libraries_are_caught_where_they_go_wrong() {
    let jobs: Vec<Box<dyn FnOnce() -> (u32, Failure) + Send>> = BUGS
        .iter()
        .map(|&(n, steps, _, _)| {
            Box::new(move || {
                let Err(failure) = play(1, &with_bug(n), |_| steps.to_vec()) else {
                    panic!("bug {n} goes unnoticed");
                };
                // The first broken library believes a copy owns the live directory.
                // On an orderly stop it must retire without ever resuming.
                if n == 1 {
                    assert!(failure.root.join("lib/.tw-retired").is_file());
                }
                let _ = fs::remove_dir_all(&failure.root);
                (n, failure)
            }) as Box<_>
        })
        .collect();
    for ((n, failure), (_, _, check, step)) in side_by_side(jobs).into_iter().zip(BUGS) {
        assert_eq!(
            (failure.check, failure.step),
            (check, step),
            "bug {n}: {failure}"
        );
        if check == Check::Log {
            let line = failure.line.unwrap_or_default();
            assert!(line.contains("\"snapshot\""), "bug {n}: {line}");
        }
    }

    // Only the notice writer is made to take 27 bytes at a time,
    // interrupted between successive parts. Ordinary play is unchanged.
    // The oldest copy predates the connection. Going back to the newest
    // copy later on keeps it. The same player must hear all three lines.
    let dir = scratch_for_process("timeline-short-notice");
    let source = repo().join("runner/native/timetravel.c");
    let server = with_library(&dir, &source, &["-DTW_SHORT_NOTICE", "-DTW_LAST_COPY"]);
    let mut run = Run::start(1, &server).unwrap();
    run.take(Step::LogIn).unwrap();
    run.take(Step::Rewind(60)).unwrap();
    assert!(run.current.is_none());
    let left =
        "\r\n*** Time has gone back to before you connected. Connect again to play on. ***\r\n";
    assert!(run.connections[0].wait_for(&[left], GREETING).is_some());
    for step in [
        Step::Undo,
        Step::Copy,
        Step::Rewind(0),
        Step::Play,
        Step::Save,
    ] {
        run.take(step).unwrap();
    }
    let heard = run.connections[0].transcript();
    let mut notices = heard.lines().filter(|line| {
        line.starts_with("*** Time has gone back ")
            || line.starts_with("*** Time goes back ")
            || line.starts_with("*** The rewind is undone")
    });
    assert_eq!(notices.next(), Some(left.trim()));
    assert_eq!(
        notices.next(),
        Some("*** The rewind is undone. Time goes on where it was. ***")
    );
    let back = notices.next().expect("the greeting on return");
    assert!(back.starts_with("*** Time goes back ") && back.ends_with(". ***"));
    assert!(notices.next().is_none());

    // The last copy has forked, but has yet to announce itself when we stop.
    let marker = run.world.lib().join(".tw-last-copy");
    fs::write(&marker, []).unwrap();
    run.serve.wait_for("a copy in flight", || !marker.exists());
    let before = run.serve.logged("snapshot");
    let played = run.finish().unwrap();
    let copies = played.logs[0].matches("\"action\":\"snapshot\"").count();
    assert_eq!(copies, before + 1, "the last fork was accounted for");

    // This time the live process exits without announcing the fork. Rewind
    // first so its pid no longer names the original process group.
    let mut run = Run::start(1, &server).unwrap();
    for step in [Step::LogIn, Step::Copy, Step::Rewind(0), Step::Play] {
        run.take(step).unwrap();
    }
    assert_ne!(run.serve.groups()[0], run.serve.live());
    let held = run.world.lib().join(".tw-held");
    fs::write(run.world.lib().join(".tw-no-pid"), []).unwrap();
    run.serve.wait_for("an unannounced copy", || held.exists());
    let before = run.serve.logged("snapshot");
    let played = run.finish().unwrap();
    let copies = played.logs[0].matches("\"action\":\"snapshot\"").count();
    assert_eq!(copies, before, "the last fork was never announced");
}

// ---- Watching a replay ---------------------------------------------------------------------

const GODS: [&str; 2] = ["watcha", "watchb"];
/// Not in the game, so that a god may change their password.
const OTHER: &str = "watchc";
const OWN: &str = "w4tchpass";
const WRONG: &str = "wr0ngpass";
const NEW: &str = "n3wsecret";
/// A commit from before `tw replay --watch`, whose library cannot be watched.
const BEFORE_WATCHING: &str = "da146a5d0f464fed87071705b740a1332154b6b6";

/// `tw replay ARGS` with the recordings in `root`: whether it went well, what it showed, and
/// what it said.
fn replay(root: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(tw())
        .current_dir(repo())
        .arg("replay")
        .args(args)
        .arg("--dir")
        .arg(root)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let success = output.status.success();
    (success, text(&output.stdout), text(&output.stderr))
}

/// What `tw replay` says when it went on as the recording did, up to where the server was
/// stopped.
fn to_the_end(said: &str) -> bool {
    said.contains("reached the end of the recording")
        || said.contains("the server ended in the replay as well (exit status: 0")
}

/// The processes that run `program`.
fn running(program_path: &Path) -> Vec<i32> {
    let mut pids = vec![0i32; 16384];
    let size = (pids.len() * size_of::<i32>()) as i32;
    // SAFETY: the buffer is as large as we say.
    unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
    pids.retain(|pid| *pid > 0 && program(*pid).as_deref() == Some(program_path));
    pids
}

/// Two gods play, and one snoops the other, who changes a third character's password with
/// `chpwd`. Watching the replay shows each connection exactly what its player saw, with that
/// password hidden, and nothing that either typed. It goes on from where `--at` says, and
/// Ctrl-C ends it, also when the output is not a terminal, with no server left running.
#[test]
fn watching_a_replay_shows_what_players_saw() {
    let world = World::new("watch");
    for (i, name) in GODS.iter().chain([&OTHER]).enumerate() {
        let mut save = named(character(&mut Source::new(i as u64, 30)), name);
        save.password = conformance::playable::hash(OWN);
        fs::write(world.save_path(name), save.encode()).unwrap();
    }
    for god in GODS {
        let made = Command::new(tw())
            .current_dir(repo())
            .args(["make-god", god, "--dir"])
            .arg(&world.root)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }
    let mut serve = Serve::start(&world, &compile::server(Build::Normal), &["--record"]);
    let mut a = Client::connect(serve.port).expect("a greeting");
    a.send(GODS[0]);
    a.expect("Password: ");
    a.send(WRONG);
    a.expect("Wrong password.");
    a.expect("Password: ");
    a.send(OWN);
    a.expect("PRESS RETURN: ");
    a.send("");
    a.expect("Pick one: ");
    a.enter_game();
    let mut b = Client::connect(serve.port).expect("a greeting");
    b.log_in(GODS[1], OWN);
    b.enter_game();
    a.send(format!("snoop {}", GODS[1]));
    a.expect("Ok.");
    let typed = format!("chpwd {OTHER} {NEW}");
    b.send(&typed);
    a.expect(&format!("% {typed}"));
    b.leave();
    a.leave();
    assert!(serve.stop(), "tw serve did not end well");

    let root = &world.root;
    let saw = |client: &Client| client.transcript().replace('\r', "");
    let hidden = format!("% chpwd {OTHER} ********");
    let (ok, first, said) = replay(root, &["--watch", "1", "--speed", "100"]);
    assert!(ok, "{said}");
    assert_eq!(first, saw(&a).replace(&format!("% {typed}"), &hidden));
    assert!(first.contains("Password: \nWrong password.\nPassword: \n"));
    let (ok, second, said) = replay(root, &["--watch", "2", "--speed", "100"]);
    assert!(ok, "{said}");
    assert_eq!(second, saw(&b));
    let (ok, all, said) = replay(root, &["--watch", "--speed", "100"]);
    assert!(ok, "{said}");
    for (n, connection) in [(1, &first), (2, &second)] {
        let opens = format!("connection {n} opens");
        assert!(said.contains(&opens) && to_the_end(&said), "{said}");
        let prefix = format!("{n}| ");
        let mut marked = all.lines().filter_map(|l| l.strip_prefix(&prefix));
        assert!(marked.clone().count() > 10, "{all}");
        // A line that sets a colour ends with a reset, so that the next one has none.
        let line = |l: &str| l.strip_suffix("\x1b[0m").unwrap_or(l).to_owned();
        assert!(marked.all(|l| connection.contains(&line(l))), "{all}");
    }
    assert!(
        all.lines()
            .all(|l| l.starts_with("1| ") || l.starts_with("2| "))
    );
    assert!(all.contains(&format!("1| {hidden}\n")), "{all}");
    for shown in [&first, &second, &all] {
        assert!(![OWN, WRONG, NEW].iter().any(|typed| shown.contains(typed)));
    }

    let notes = said;
    let pulse = |n: u64, what: &str| -> u64 {
        let at = notes
            .split(&format!("connection {n} {what}, at pulse "))
            .nth(1);
        at.and_then(|at| at.split_whitespace().next()?.parse().ok())
            .unwrap_or_else(|| panic!("{notes}"))
    };

    // From halfway through the second player's connection.
    let halfway = ((pulse(2, "opens") + pulse(2, "closes")) / 2).to_string();
    let (ok, later, said) = replay(root, &["--watch", "2", "--speed", "100", "--at", &halfway]);
    assert!(ok, "{said}");
    assert!(!later.is_empty() && later.len() < second.len() && second.ends_with(&later));

    // Four times as fast as it was played: a quarter of the time the first player was there,
    // at a quarter of a second for each pulse.
    let start = Instant::now();
    let (ok, _, said) = replay(root, &["--watch", "1", "--speed", "4"]);
    let there = Duration::from_millis(250 * (pulse(1, "closes") - pulse(1, "opens")));
    let took = start.elapsed();
    assert!(
        ok && took >= there.mul_f64(0.8) / 4,
        "{took:?} for {there:?}: {said}"
    );

    // Ctrl-C, at the speed it was played, with the output in a pipe.
    let mut watching = Command::new(tw())
        .current_dir(repo())
        .args(["replay", "--watch", "--dir"])
        .arg(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut shown = watching.stdout.take().unwrap();
    let (tell, first_text) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = [0u8; 64];
        let _ = tell.send(std::io::Read::read(&mut shown, &mut text).map(|_| shown));
    });
    let shown = first_text
        .recv_timeout(PATIENCE)
        .expect("something to watch");
    signal(watching.id() as i32, libc::SIGINT);
    let start = Instant::now();
    let status = loop {
        if let Some(status) = watching.try_wait().unwrap() {
            break status;
        }
        assert!(start.elapsed() < PATIENCE, "Ctrl-C does not end it");
        sleep(Duration::from_millis(20));
    };
    drop(shown);
    let mut said = String::new();
    std::io::Read::read_to_string(&mut watching.stderr.take().unwrap(), &mut said).unwrap();
    assert!(
        status.success() && said.contains("stopped at pulse"),
        "{said}"
    );
    let replayed = fs::canonicalize(root.join("recordings/1/server")).unwrap();
    assert_eq!(running(&replayed), [] as [i32; 0], "a server is left");
    world.delete();
}

/// A recording made with the library from before `tw replay --watch` still replays. That
/// library does not say where a replay ended, so `tw` cannot vouch for the end and says so;
/// `--watch` says why it cannot show it.
#[test]
fn recordings_from_before_watching_still_replay() {
    let dir = scratch_for_process("timeline-before-watching");
    let source = Command::new("git")
        .current_dir(repo())
        .args([
            "show",
            &format!("{BEFORE_WATCHING}:runner/native/timetravel.c"),
        ])
        .output()
        .unwrap();
    assert!(source.status.success(), "{source:?}");
    fs::write(dir.join("timetravel.c"), source.stdout).unwrap();
    let server = with_library(&dir, &dir.join("timetravel.c"), &[]);
    let world = World::new("before-watching");
    let mut serve = Serve::start(&world, &server, &["--record"]);
    drop(Client::connect(serve.port).expect("a greeting"));
    assert!(serve.stop(), "tw serve did not end well");

    let (ok, _, said) = replay(&world.root, &[]);
    let ended = "the server ended in the replay (exit status: 0)";
    assert!(
        !ok && said.contains(ended) && said.contains("not known"),
        "{said}"
    );
    let (ok, shown, said) = replay(&world.root, &["--watch"]);
    assert!(!ok && shown.is_empty(), "{said}");
    assert!(
        said.contains("was recorded before `tw replay --watch`"),
        "{said}"
    );
    world.delete();
}

/// A game recorded with `tw serve --no-passwords`, in which a character that has a save logs
/// in without a password. The replay runs the server with the options that the recording
/// keeps, and repeats the game. Without them, as in an older recording, it does not, and `tw`
/// says how to replay it.
#[test]
fn a_replay_runs_the_server_as_it_ran() {
    let world = World::new("options");
    let name = "optplayer";
    let save = named(character(&mut Source::new(7, 30)), name);
    fs::write(world.save_path(name), save.encode()).unwrap();
    let server = compile::server(Build::Normal);
    let mut serve = Serve::start(&world, &server, &["--record", "--no-passwords"]);
    let mut player = Client::connect(serve.port).expect("a greeting");
    player.send(name);
    player.expect("PRESS RETURN: ");
    player.send("");
    player.expect("Pick one: ");
    player.enter_game();
    player.leave();
    assert!(serve.stop(), "tw serve did not end well");

    let root = &world.root;
    let (ok, _, said) = replay(root, &[]);
    assert!(ok && to_the_end(&said), "{said}");
    let kept = root.join("recordings/1/options");
    assert_eq!(fs::read_to_string(&kept).unwrap(), "-a\n-n\n");
    let (ok, _, said) = replay(root, &["--no-passwords"]);
    assert!(!ok && said.contains("says how the server ran"), "{said}");

    fs::remove_file(&kept).unwrap();
    let (ok, _, said) = replay(root, &[]);
    assert!(!ok && said.contains("tw replay --no-passwords"), "{said}");
    let (ok, _, said) = replay(root, &["--no-passwords"]);
    assert!(ok && to_the_end(&said), "{said}");
    world.delete();
}

/// A player whose line drops as they say something, to another player. The game reads what
/// they said, and writes first to the other player, who connected later, and then to them,
/// which fails. The recording says which write failed, so the replay fails that one too, and
/// not the first of its pulse.
#[test]
fn a_replay_repeats_a_line_that_dropped() {
    let world = World::new("dropped");
    let names = ["dropper", "witness"];
    for (i, name) in names.iter().enumerate() {
        let save = named(character(&mut Source::new(40 + i as u64, 30)), name);
        fs::write(world.save_path(name), save.encode()).unwrap();
    }
    let server = compile::server(Build::Normal);
    let mut serve = Serve::start(&world, &server, &["--record"]);
    let [mut dropper, mut witness] = names.map(|name| {
        let mut player = Client::connect(serve.port).expect("a greeting");
        player.log_in(name, PASSWORD);
        player.enter_game();
        player
    });
    dropper.send("say the drop");
    dropper.reset();
    witness.expect("Dropper says 'the drop'");
    witness.expect("Dropper has lost");
    witness.leave();
    assert!(serve.stop(), "tw serve did not end well");

    let recording = fs::read(world.root.join("recordings/1/1.rec")).unwrap();
    let entries = tw::replay::entries(&recording).unwrap();
    let failed: Vec<_> = entries.iter().filter(|e| e.tag == b'X').collect();
    assert!(
        matches!(failed[..], [failed] if recording[failed.at.start + 1] > 0),
        "one write failed, after others: {failed:?}"
    );
    let (ok, _, said) = replay(&world.root, &[]);
    assert!(ok && to_the_end(&said), "{said}");
    world.delete();
}
