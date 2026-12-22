//! From a step that the spec rejects to a server that stops just before it: `tw serve
//! --record`, `tw replay` with the file recorder, `spock_trace`, and `tw replay --at`.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::save_trace::{next_second, spec, trace_with_events};
use crate::supervisor::tw;
use conformance::compile::{self, Build};
use conformance::playable::PASSWORD;
use conformance::server::{Client, Ports, World};
use conformance::{fileops, repo};
use serde_json::{Value, json};

const NAME: &str = "propreplay";

/// A `tw` command that works on `world`, and what it says.
struct Tw {
    child: Child,
    said: PathBuf,
}

impl Tw {
    fn run(world: &World, label: &str, adjust: impl FnOnce(&mut Command)) -> Tw {
        let said = world.root.join(label);
        let file = File::create(&said).unwrap();
        let mut command = Command::new(tw());
        command
            .current_dir(repo())
            .stdin(Stdio::null())
            .stdout(file.try_clone().unwrap())
            .stderr(file);
        adjust(&mut command);
        command.arg("--dir").arg(&world.root);
        let child = command.spawn().expect("start tw");
        Tw { child, said }
    }

    fn said(&self) -> String {
        fs::read_to_string(&self.said).unwrap()
    }

    fn wait_until_it_says(&mut self, text: &str) {
        let start = Instant::now();
        while !self.said().contains(text) {
            let ended = self.child.try_wait().unwrap();
            assert!(
                ended.is_none() && start.elapsed() < Duration::from_secs(40),
                "tw never said {text:?} ({ended:?}):\n{}",
                self.said()
            );
            sleep(Duration::from_millis(20));
        }
    }

    fn interrupt(&self) {
        // SAFETY: our own child, which has not been waited for.
        unsafe { libc::kill(self.child.id() as i32, libc::SIGINT) };
    }

    fn ends_well(mut self) -> String {
        let status = self.child.wait().unwrap();
        assert!(status.success(), "{status}:\n{}", self.said());
        self.said()
    }
}

/// Replay the recording with the file recorder in the server. `broken` is the operation
/// before which the save that was there is moved away.
fn replay(world: &World, label: &str, broken: Option<usize>, at: Option<u64>) -> (Tw, PathBuf) {
    let log = world.root.join(format!("{label}.fileops"));
    let run = Tw::run(world, label, |command| {
        command
            .arg("replay")
            .env("TW_REPLAY_INSERT", fileops::library())
            .env("FILEOPS_LOG", &log)
            .env("FILEOPS_WATCH", format!("p/{NAME}"));
        if let Some(n) = broken {
            command.env("FILEOPS_BREAK", n.to_string());
        }
        if let Some(pulse) = at {
            command.args(["--at", &pulse.to_string()]);
        }
    });
    (run, log)
}

/// The operations in a log, after a first event that says there was no character yet.
fn events(log: &Path) -> Vec<Value> {
    let none = json!({"live": null, "tmp": null, "bak": null, "god": null});
    let start = json!({"op": "start", "name": NAME, "files": none});
    [vec![start], fileops::read(log)].concat()
}

#[test]
fn a_replay_stops_before_the_step_that_the_spec_rejects() {
    let world = World::new("replay");
    let ports = Ports::reserve();
    let mut serve = Tw::run(&world, "serve", |command| {
        command
            .args(["serve", "--record", "--port", &ports.first.to_string()])
            .env("TW_SERVER", compile::server(Build::Normal));
    });
    serve.wait_until_it_says("server is ready");
    let mut client = Client::connect(ports.first).expect("connect");
    client.create(NAME, PASSWORD);
    client.send("1");
    client.expect("watch your back!");
    for _ in 0..2 {
        next_second();
        client.send("save");
        client.expect("Saving.");
    }
    next_second();
    serve.interrupt();
    serve.ends_well();

    // The game as it was: every step is allowed.
    let (whole, log) = replay(&world, "whole", None, None);
    whole.ends_well();
    let good = events(&log);
    let (trace, _) = trace_with_events(&good, false);
    spec("trace_fixed").assert_conforms(&trace);

    // The same game, in which one save goes wrong.
    let renames = good.iter().filter(|e| e["op"] == "rename");
    let renames: Vec<u64> = renames.map(|e| e["n"].as_u64().unwrap()).collect();
    assert!(renames.len() > 3, "{good:?}");
    let broken = Some(renames[2] as usize);
    let (whole, log) = replay(&world, "broken", broken, None);
    whole.ends_well();
    let bad = events(&log);
    let (trace, about) = trace_with_events(&bad, false);
    let rejected = spec("trace_fixed").assert_diverges(&trace);
    let wrong = about[rejected.line.expect("a line") as usize - 1];
    let moved = format!("{NAME}.bak");
    assert_eq!(wrong["n"].as_u64(), Some(renames[2]), "{rejected}");
    assert!(wrong["b"].as_str().unwrap().ends_with(&moved), "{wrong}");

    // Stop there. What was done by then is all that came before that pulse.
    let pulse = wrong["pulse"].as_u64().expect("a pulse");
    let (mut stopped, log) = replay(&world, "stopped", broken, Some(pulse));
    stopped.wait_until_it_says("the server waits as process");
    assert!(
        stopped
            .said()
            .contains(&format!("stopped before pulse {pulse},")),
        "{}",
        stopped.said()
    );
    let before = bad.iter().take_while(|e| e["pulse"].as_u64() < Some(pulse));
    assert_eq!(events(&log), before.cloned().collect::<Vec<_>>());
    stopped.interrupt();
    stopped.ends_well();
    world.delete();
}
