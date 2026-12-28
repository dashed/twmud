//! Lets `spock test` drive a real `tw serve`: the driver for `supervisor_drive` in
//! spec/supervisor.spock. Spock chooses each step from the model and compares the state this
//! program reports with the model's.
//!
//! What it reports is what it can see: whether each `tw` is alive, how it ended and what it
//! said, and what the stand-in servers say of themselves. It never works out what `tw` should
//! have done. After a step it waits for something to happen, and if nothing does, it reports
//! things as they are.
//!
//! `TW_BIN` is the `tw` to drive and `STAND_IN` the stand-in server. `--bug-no-lock`
//! drives a `tw` that cannot take its lock, which spock must notice.
//!
//! With `RECORDINGS`, it leaves there, for each `reset`, what every `tw` logged of its own
//! steps (`TW_EVENTS`), with the two steps that only this driver sees. `stop_in_pause`,
//! `stop_twice`, `interrupt_save` and `run_tw_killed` are extra actions. The model that spock
//! drives does not have them.

use std::fs::{self, File};
use std::io::{BufRead, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use conformance::server::Ports;
use serde_json::{Value, json};

/// How many times faster than ours the clock of `tw` runs, unless `CLOCK_SPEED` says so.
const SPEED: &str = "10";
/// Longer than any deadline in `tw` at that speed.
const PATIENCE: Duration = Duration::from_secs(12);

/// One `tw serve`.
struct Tw {
    child: Child,
    said: PathBuf,
    signals: usize,
}

/// One stand-in server, from its own file.
#[derive(Clone, Debug, PartialEq)]
struct Server {
    pid: i32,
    start: u128,
    state: String,
}

struct World {
    root: PathBuf,
    ports: [Ports; 2],
    runs: [Option<Tw>; 2],
}

fn need(name: &str) -> PathBuf {
    std::env::var_os(name)
        .unwrap_or_else(|| panic!("{name} is not set"))
        .into()
}

/// Whether the process still runs. One that has ended does not, even if nobody has waited for
/// it: where process 1 does not do that, as in some containers, an orphan stays in the list of
/// processes, with its files closed.
fn alive(pid: i32) -> bool {
    // A reaped zombie disappears from /proc. Check for its disappearance
    // last, or the two observations can make it look alive again.
    if cfg!(target_os = "linux") && ended(pid) {
        return false;
    }
    // SAFETY: signal 0 only asks whether the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Linux: whether /proc lists the process as a zombie. Its state follows its name, which is in
/// parentheses.
fn ended(pid: i32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|stat| stat.rsplit(')').next().unwrap().starts_with(" Z"))
}

/// Ctrl-C for a `tw` that is our own child and has not been waited for.
fn interrupt(tw: i32) {
    // SAFETY: only sends a signal.
    unsafe { libc::kill(tw, libc::SIGINT) };
}

impl World {
    /// A checkout with next to nothing in it, and an empty directory for `tw serve --dir`.
    fn new() -> World {
        let root = conformance::scratch("supervisor");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/Makefile"), "").unwrap();
        fs::create_dir_all(root.join("lib/players.d")).unwrap();
        fs::create_dir_all(root.join("lib/gods.d")).unwrap();
        fs::create_dir_all(root.join("game/logs/stand-in")).unwrap();
        World {
            root,
            ports: [Ports::reserve(), Ports::reserve()],
            runs: [None, None],
        }
    }

    fn control(&self) -> PathBuf {
        self.root.join("game/logs/stand-in")
    }

    fn events(&self) -> PathBuf {
        self.root.join("events")
    }

    /// Add a step of `tw` that it cannot log itself.
    fn note(&self, t: usize, event: &str) {
        let tw = self.runs[t].as_ref().unwrap().child.id();
        let mut log = File::options().append(true).open(self.events()).unwrap();
        writeln!(log, "{}", json!({"tw": tw, "event": event})).unwrap();
    }

    /// Do `cause`, wait until `tw` logs `event` once more, and send it a stop signal then.
    fn stop_after(&mut self, t: usize, event: &str, cause: impl FnOnce(&World, i32)) {
        let count = |w: &World| {
            let log = fs::read_to_string(w.events()).unwrap_or_default();
            log.matches(event).count()
        };
        let before = count(self);
        let tw = self.runs[t].as_ref().unwrap().child.id() as i32;
        cause(self, tw);
        self.wait(|w| count(w) > before);
        interrupt(tw);
        self.wait(|w| w.phase(t) != json!("Watching"));
    }

    /// The last server that `tw` started.
    fn server(&self, t: usize) -> Option<Server> {
        let run = t.to_string();
        fs::read_dir(self.control())
            .ok()?
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                let pid: i32 = path.file_name()?.to_str()?.parse().ok()?;
                let text = fs::read_to_string(path).ok()?;
                let mut words = text.splitn(3, ' ');
                if words.next()? != run {
                    return None;
                }
                let start = words.next()?.parse().ok()?;
                let mut state = words.next()?.to_owned();
                match (state.starts_with("Ended"), alive(pid)) {
                    (false, false) => state = "Ended Killed".into(),
                    // It has said so, but until it is gone it holds the lock.
                    (true, true) => state = "Ending".into(),
                    _ => {}
                }
                Some(Server { pid, start, state })
            })
            .max_by_key(|s| s.start)
    }

    fn server_is(&self, t: usize, states: &[&str]) -> bool {
        self.server(t)
            .is_some_and(|s| states.contains(&s.state.as_str()))
    }

    fn said(&self, t: usize) -> String {
        let read = |tw: &Tw| fs::read_to_string(&tw.said).unwrap_or_default();
        self.runs[t].as_ref().map(read).unwrap_or_default()
    }

    fn phase(&mut self, t: usize) -> Value {
        let Some(tw) = &mut self.runs[t] else {
            return json!("NotRun");
        };
        // Its last line may have been written just before it exited.
        let Some(status) = tw.child.try_wait().unwrap() else {
            return json!("Watching");
        };
        let said = self.said(t);
        if status.signal() == Some(libc::SIGKILL) {
            json!("TwKilled")
        } else if status.success() {
            if said.contains("shut down from inside") {
                json!({"Done": "ShutDown"})
            } else {
                json!({"Done": "Stopped"})
            }
        } else if said.contains("is in use") {
            json!({"Done": "InUse"})
        } else {
            json!({"Done": "Failed"})
        }
    }

    fn state(&mut self) -> Value {
        let mut state = serde_json::Map::new();
        for (t, name) in ["A", "B"].into_iter().enumerate() {
            let server = match self.server(t).map(|s| s.state) {
                None => json!("None"),
                Some(s) => match s.strip_prefix("Ended ") {
                    Some(end) => json!({"Ended": end}),
                    None => json!(s),
                },
            };
            state.insert(format!("runs[{name}].phase"), self.phase(t));
            state.insert(format!("runs[{name}].server"), server);
        }
        Value::Object(state)
    }

    fn wait(&mut self, done: impl Fn(&mut World) -> bool) {
        let start = Instant::now();
        while !done(self) && start.elapsed() < PATIENCE {
            sleep(Duration::from_millis(5));
        }
    }

    fn order(&self, t: usize, order: &str) {
        let pid = self.server(t).expect("a server").pid;
        let new = self.control().join(format!("{pid}.order"));
        fs::write(&new, order).unwrap();
        fs::rename(new, self.control().join(format!("{pid}.do"))).unwrap();
    }

    /// With `killed`, this `tw` is killed the moment its server starts.
    fn run_tw(&mut self, t: usize, lock: bool, killed: bool) {
        let said = self.root.join(format!("tw-{t}"));
        let file = File::create(&said).unwrap();
        let speed = std::env::var("CLOCK_SPEED").unwrap_or(SPEED.into());
        let mut command = Command::new(need("TW_BIN"));
        command
            .args(["serve", "--max-memory", "100M", "--dir"])
            .arg(self.root.join("game"))
            .args(["--port", &self.ports[t].first.to_string()])
            .current_dir(&self.root)
            .env("TW_SERVER", need("STAND_IN"))
            .env("STAND_IN_RUN", t.to_string())
            .env("CLOCK_SPEED", speed)
            .env("TW_EVENTS", self.events())
            .stdin(Stdio::null())
            .stdout(file.try_clone().unwrap())
            .stderr(file)
            .process_group(0);
        conformance::insert(&mut command, &need("CLOCK"));
        if !lock {
            command.env("CLOCK_NO_LOCK", "1");
        }
        if killed {
            command.env("CLOCK_DIE_AT_START", "1");
        }
        let child = command.spawn().expect("start tw");
        self.runs[t] = Some(Tw {
            child,
            said,
            signals: 0,
        });
    }

    /// Wait for a later server or for both the launcher and its game to end.
    /// A scan can miss the latest report and find an earlier game or none at all.
    fn replaced(&mut self, t: usize, old: &Server) {
        self.wait(|w| {
            let Some(s) = w.server(t) else {
                return false;
            };
            // Even an orphan holds the lock until its process has gone.
            s.start > old.start
                || (s.start == old.start
                    && s.pid == old.pid
                    && s.state.starts_with("Ended ")
                    && w.phase(t) != json!("Watching"))
        });
    }

    /// Take a step, or return false when things are not as the step needs them.
    fn step(&mut self, action: &str, t: usize, end: &str, lock: bool) -> Option<bool> {
        let phase = self.phase(t);
        let watching = phase == json!("Watching");
        let live = self.server_is(t, &["Booting", "Up", "Stuck"]);
        let possible = match action {
            "run_tw" | "run_tw_killed" => phase == json!("NotRun"),
            "let_ready" | "fail_boot" => self.server_is(t, &["Booting"]),
            "end_from_inside" => self.server_is(t, &["Up"]) && ["Saved", "Reboot"].contains(&end),
            "crash_server" => live,
            "interrupt_save" => watching && self.server_is(t, &["Up"]),
            "stop_in_pause" => watching && live,
            "stop_twice" => watching && self.server_is(t, &["Stuck"]),
            "hang_server" => self.server_is(t, &["Booting", "Up"]),
            "signal_tw" | "kill_tw" => watching,
            "stop_orphan" => phase == json!("TwKilled") && self.server_is(t, &["Booting", "Up"]),
            "exceed_limit" => watching && live,
            _ => return None,
        };
        if !possible {
            return Some(false);
        }
        let old = self.server(t);
        match action {
            "run_tw" => {
                self.run_tw(t, lock, false);
                self.wait(|w| w.server(t).is_some() || w.phase(t) != json!("Watching"));
                // Not something that `tw` did wrong, so not something to compare.
                let said = self.said(t);
                assert!(!said.contains("already listening"), "setup: {said}");
            }
            "run_tw_killed" => {
                self.run_tw(t, lock, true);
                self.wait(|w| w.server(t).is_some() && w.phase(t) != json!("Watching"));
                self.note(t, "tw_is_killed");
            }
            "let_ready" => {
                let ready = |w: &World| w.said(t).matches("server is ready").count();
                let before = ready(self);
                self.order(t, "ready");
                self.wait(|w| w.server_is(t, &["Up"]) && (!watching || ready(w) > before));
            }
            "interrupt_save" => {
                let old = old.unwrap();
                self.order(t, "leave_tmp");
                self.replaced(t, &old);
                let restored = self.control().join("restored").is_file();
                if !restored {
                    // A refused start ends normally. Wait for tw to reap it
                    // before reporting a failed comparison.
                    self.wait(|w| w.phase(t) != json!("Watching"));
                }
                assert!(
                    restored
                        && self.phase(t) == json!("Watching")
                        && self
                            .server(t)
                            .is_some_and(|s| s.pid != old.pid && s.state == "Booting"),
                    "the replacement did not start with the whole save: {}",
                    self.said(t)
                );
            }
            "hang_server" => {
                self.order(t, "hang");
                self.wait(|w| w.server_is(t, &["Stuck"]));
            }
            "fail_boot" | "end_from_inside" | "crash_server" | "exceed_limit" => {
                self.order(
                    t,
                    match action {
                        "fail_boot" => "refuse",
                        "crash_server" => "crash",
                        "exceed_limit" => "grow",
                        _ => end,
                    },
                );
                self.replaced(t, &old.unwrap());
            }
            "signal_tw" => {
                let tw = self.runs[t].as_mut().unwrap();
                let signal = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP][(tw.signals + t) % 3];
                tw.signals += 1;
                // SAFETY: our own child, which has not been waited for.
                unsafe { libc::kill(tw.child.id() as i32, signal) };
                self.replaced(t, &old.unwrap());
            }
            "kill_tw" => {
                self.runs[t].as_mut().unwrap().child.kill().unwrap();
                self.wait(|w| w.phase(t) != json!("Watching"));
                self.note(t, "tw_is_killed");
            }
            "stop_in_pause" => self.stop_after(t, "tw_restarts", |w, _| w.order(t, "crash")),
            "stop_twice" => self.stop_after(t, "tw_sends_term", |_, tw| interrupt(tw)),
            "stop_orphan" => {
                let old = old.unwrap();
                // SAFETY: the process said a moment ago that it is our stand-in.
                unsafe { libc::kill(old.pid, libc::SIGTERM) };
                self.note(t, "orphan_gets_term");
                self.replaced(t, &old);
            }
            _ => unreachable!(),
        }
        Some(true)
    }
}

impl Drop for World {
    /// Stop everything this world started. The servers stop themselves.
    fn drop(&mut self) {
        if let Some(folder) = std::env::var_os("RECORDINGS") {
            let name = self.root.file_name().unwrap();
            // Nothing to copy when no `tw` was started.
            let _ = fs::copy(self.events(), PathBuf::from(folder).join(name));
        }
        for tw in self.runs.iter_mut().flatten() {
            let _ = tw.child.kill();
            let _ = tw.child.wait();
        }
        let _ = fs::write(self.control().join("quit"), "");
        self.wait(|w| {
            let Ok(entries) = fs::read_dir(w.control()) else {
                return true;
            };
            !entries
                .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
                .any(alive)
        });
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn main() {
    let lock = !std::env::args().any(|a| a == "--bug-no-lock");
    let mut world = World::new();
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let answer = match request["op"].as_str() {
            Some("reset") => {
                world = World::new();
                json!({"state": world.state()})
            }
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let action = action.rsplit("::").next().unwrap();
                let arg = |i: usize| request["args"][i].as_str().unwrap_or_default();
                let t = usize::from(arg(0) == "B");
                let outcome = match world.step(action, t, arg(1), lock) {
                    Some(true) => "took",
                    Some(false) => "refused",
                    None => "unsupported",
                };
                json!({"outcome": outcome, "state": world.state()})
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        };
        println!("{answer}");
        std::io::stdout().flush().unwrap();
    }
}
