//! What the real server does to a character's files, checked against spec/save.spock.
//!
//! The recorder (interpose/fileops.c) logs each operation the server makes and what is in
//! the four files afterwards. [`trace`] gives those operations the names of the spec's
//! steps. It knows nothing of the spec's rules or of which step may follow which: spock
//! decides that.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

use crate::side_by_side;
use conformance::compile::Build;
use conformance::fileops;
use conformance::playable::{PASSWORD, character, named};
use conformance::server::{Client, Server, World};
use ephyra::Source;
use serde_json::{Value, json};
use spock_trace::{CoverageSuite, Spec, Trace};
use std::os::unix::process::ExitStatusExt;

const NAME: &str = "proptrace";
const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/save.spock");

fn spec(model: &'static str) -> Spec<'static> {
    Spec::new(SPEC, Some(model))
}

/// One character on one runtime directory, over any number of servers.
struct Run {
    world: World,
    log: PathBuf,
}

#[derive(Clone, Copy, Default)]
struct Fault {
    /// Kill the server before this file operation.
    kill: Option<usize>,
    /// Make this one, a flush, fail.
    fail: Option<usize>,
}

impl Run {
    /// `trust` above 0 makes a god, whose saves are also copied to `gods.d`. `None` starts
    /// without the character.
    fn new(label: &str, trust: Option<u8>) -> Run {
        let world = World::new(label);
        let run = Run {
            log: world.root.join("fileops"),
            world,
        };
        if let Some(trust) = trust {
            let mut save = named(character(&mut Source::new(7, 30)), NAME);
            save.trust = trust;
            // Older than any save the server makes, so that no two saves are the same.
            save.logon -= 60;
            fs::write(run.path("players.d", ""), save.encode()).unwrap();
            if trust > 0 {
                fs::write(run.path("gods.d", ""), save.encode()).unwrap();
            }
        }
        run.note("start");
        run
    }

    fn path(&self, dir: &str, suffix: &str) -> PathBuf {
        self.world
            .lib()
            .join(dir)
            .join("p")
            .join(format!("{NAME}{suffix}"))
    }

    /// Log something the server's file operations do not show, with the files as they are.
    fn note(&self, op: &str) {
        let files = json!({
            "live": fileops::describe(&self.path("players.d", "")),
            "tmp": fileops::describe(&self.path("players.d", ".tmp")),
            "bak": fileops::describe(&self.path("players.d", ".bak")),
            "god": fileops::describe(&self.path("gods.d", "")),
        });
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
            .unwrap();
        writeln!(log, "{}", json!({"op": op, "files": files})).unwrap();
    }

    fn server(&self, fault: Fault) -> Server<'_> {
        let mut server = self.world.launch(Build::Normal, |command| {
            fileops::record(command, &self.log);
            command.env("FILEOPS_WATCH", format!("p/{NAME}"));
            if let Some(n) = fault.kill {
                command.env("FILEOPS_KILL", n.to_string());
            }
            if let Some(n) = fault.fail {
                command.env("FILEOPS_FAIL", n.to_string());
            }
        });
        assert!(server.wait_until_ready(), "{}", self.world.log());
        server
    }

    /// What src/autorun did before it started a server.
    fn clean_up(&self) {
        let _ = fs::remove_file(self.path("players.d", ".tmp"));
        self.note("cleanup");
    }

    /// Type the name at a new server. True when the server knows the character.
    fn find(&self, client: &mut Client) -> bool {
        client.send(NAME);
        let known = client.wait_for(&["Password: ", "(Y/N)? "], Duration::from_secs(10));
        self.note("login");
        known.expect("an answer to the name").0 == 0
    }

    fn finish(self) -> Vec<Value> {
        let events = fileops::read(&self.log);
        self.world.delete();
        events
    }
}

/// From the password to the menu.
fn password(client: &mut Client) {
    client.send(PASSWORD);
    client.expect("PRESS RETURN: ");
    client.send("");
    client.expect("Pick one: ");
}

/// Saves made in the same second can have the same contents, and then the recording could
/// not tell them apart.
fn next_second() {
    sleep(Duration::from_millis(1100));
}

/// Enter the game, save once, and quit to the menu: three saves.
fn play(client: &mut Client) {
    client.send("1");
    client.expect("watch your back!");
    next_second();
    client.send("save");
    client.expect("Saving.");
    next_second();
    client.send("quit");
    client.expect("Pick one: ");
}

/// Name each recorded operation. Panics on one the spec has no step for.
fn trace(events: &[Value], god: bool) -> Trace {
    let trace = Trace::new();
    let mut version = 0;
    let mut known = HashMap::from([(events[0]["files"]["live"].clone(), 0)]);
    let (mut flushed, mut written, mut copied, mut replaced) = (false, false, false, false);
    let mut failed = false;
    for event in events {
        let op = event["op"].as_str().unwrap();
        let ok = event["ok"] != json!(false);
        let from = event["a"].as_str().unwrap_or_default();
        let is = |path: &str, suffix: &str| path.ends_with(&format!("{NAME}{suffix}"));
        let action = match op {
            "start" => "init",
            "open" => {
                version += 1;
                (flushed, written, copied, replaced) = (false, false, false, false);
                "open_tmp"
            }
            "flush" if !ok => {
                failed = true;
                "write_fails"
            }
            // The first flush is in write_player, before it fills in the header's offsets,
            // so the file is not a save yet. SaveChar's own flush completes it.
            "flush" if !flushed => {
                flushed = true;
                continue;
            }
            "flush" => {
                written = true;
                let old = known.insert(event["files"]["tmp"].clone(), version);
                assert_eq!(old, None, "two saves with the same contents");
                "write_tmp"
            }
            "system" if failed => {
                failed = false;
                "copy_after_failed_write"
            }
            // LoadChar copies too, when a god logs in: the `login` line shows the result.
            "system" if !written || copied => continue,
            "system" => {
                copied = true;
                "copy_to_gods"
            }
            "rename" if is(from, "") => "move_live_to_bak",
            "rename" if !ok => "replace_fails",
            "rename" => {
                replaced = true;
                "move_tmp_to_live"
            }
            "unlink" if is(from, ".bak") && replaced => "unlink_bak_after",
            "unlink" if is(from, ".bak") => "unlink_bak",
            // DelChar removes the god's copy first, and the character right after it.
            "unlink" if from.starts_with("gods.d") => continue,
            "unlink" if is(from, "") => "delete_char",
            "cleanup" => "delete_tmp",
            "kill" | "panic" => {
                // Whatever comes next is not part of the save it interrupted.
                (written, failed) = (false, false);
                op
            }
            "restart" | "login" => op,
            _ => panic!("no step for {event}"),
        };
        let file = |which: &str| match &event["files"][which] {
            Value::Null => json!("Absent"),
            contents => known
                .get(contents)
                .map_or(json!("Torn"), |v| json!({"Save": v})),
        };
        let mut state = json!({"live": file("live"), "tmp": file("tmp"), "bak": file("bak")});
        if god {
            state["god"] = file("god");
        }
        if action == "init" {
            trace.init(state)
        } else {
            trace.step(action, (), state)
        }
    }
    trace
}

/// A new character is made, plays, comes back, plays again and is deleted.
fn whole_life() -> Vec<Value> {
    let run = Run::new("life", None);
    let server = run.server(Fault::default());
    let mut client = server.connect();
    client.create(NAME, PASSWORD);
    next_second();
    play(&mut client);
    client.send("5");
    client.expect("delete");
    client.send("y");
    let gone = client.wait_for(&["\0never"], Duration::from_secs(5));
    assert!(gone.is_none() && client.closed);
    server.stop();
    run.finish()
}

/// The second save fails if `full_disk`, the next one works, and then the server crashes and
/// is started again.
fn crash(trust: u8, full_disk: bool) -> Vec<Value> {
    let run = Run::new("crash", Some(trust));
    // The operation after the second save opens its file.
    let flush = 2 + last_step(trust);
    let fail = full_disk.then_some(flush);
    let mut server = run.server(Fault {
        fail,
        ..Fault::default()
    });
    let mut client = server.connect();
    client.send(NAME);
    client.expect("Password: ");
    password(&mut client);
    client.send("1");
    client.expect("watch your back!");
    next_second();
    client.send("save");
    client.expect(if full_disk { "SAVE FAILED" } else { "Saving." });
    next_second();
    client.send("save");
    client.expect("Saving.");
    next_second();
    run.note("panic");
    server.signal(libc::SIGSEGV);
    let status = server
        .wait(Duration::from_secs(20))
        .expect("the server ends");
    assert_eq!(status.signal(), Some(libc::SIGABRT));
    drop(server);
    run.note("restart");
    let server = run.server(Fault::default());
    let mut client = server.connect();
    assert!(run.find(&mut client), "the character is still there");
    password(&mut client);
    next_second();
    play(&mut client);
    server.stop();
    run.finish()
}

/// Kill the server before its file operation `n`, clean up, start it again, and look for the
/// character. Also returns whether it was still there.
fn killed_at(n: usize, trust: u8) -> (Vec<Value>, bool) {
    let run = Run::new(&format!("kill{n}"), Some(trust));
    let mut server = run.server(Fault {
        kill: Some(n),
        ..Fault::default()
    });
    let mut client = server.connect();
    client.send(NAME);
    if client
        .wait_for(&["Password: "], Duration::from_secs(10))
        .is_some()
    {
        client.send(PASSWORD);
        if client
            .wait_for(&["PRESS RETURN: "], Duration::from_secs(10))
            .is_some()
        {
            client.send("");
            client.wait_for(&["Pick one: "], Duration::from_secs(10));
            client.send("1");
        }
    }
    let status = server
        .wait(Duration::from_secs(20))
        .expect("the server is killed");
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    drop(server);
    run.clean_up();
    let server = run.server(Fault::default());
    let mut client = server.connect();
    let found = run.find(&mut client);
    // The last kill leaves a .bak file behind, for the next save to remove.
    if n == last_step(trust) {
        password(&mut client);
        play(&mut client);
    }
    server.stop();
    (run.finish(), found)
}

/// File operations from the name to the end of the first save: open, two flushes, two renames
/// and an unlink. A god's login copies the file twice before that, and the save once more.
const MORTAL_STEPS: usize = 6;
const GOD_STEPS: usize = 9;

fn last_step(trust: u8) -> usize {
    if trust > 0 { GOD_STEPS } else { MORTAL_STEPS }
}

/// Steps these models rule out by their constants, so no recording can show them.
const IMPOSSIBLE: [&str; 11] = [
    "keep_previous",
    "kill_tw",
    "open_crash_save",
    "replace_fails",
    "restore_bak",
    "restore_tmp",
    "second_tw_deletes_tmp",
    "set_crash_save_aside",
    "sweep_bak",
    "use_crash_save",
    "write_crash_save",
];

type Job = Box<dyn FnOnce() -> (Vec<Value>, u8) + Send>;

fn short(actions: Vec<String>) -> Vec<String> {
    actions
        .into_iter()
        .map(|a| a.rsplit("::").next().unwrap().to_owned())
        .collect()
}

/// Every recording of the real server is a behavior of the original save order, and together
/// they take every step it has.
#[test]
fn the_original_save_order_conforms() {
    let mut jobs: Vec<Job> = vec![
        Box::new(|| (whole_life(), 0)),
        Box::new(|| (crash(0, true), 0)),
        Box::new(|| (crash(1, true), 1)),
    ];
    for (trust, steps) in [(0, MORTAL_STEPS), (1, GOD_STEPS)] {
        for n in 1..=steps {
            jobs.push(Box::new(move || {
                let (events, _) = killed_at(n, trust);
                if n == steps {
                    let killed = events.iter().find(|e| e["op"] == "kill").unwrap();
                    assert!(
                        !killed["files"]["live"].is_null() && !killed["files"]["bak"].is_null(),
                        "operation {n} is not the last of the save: {killed}"
                    );
                }
                (events, trust)
            }));
        }
    }
    let (mut mortal, mut god) = (CoverageSuite::new(), CoverageSuite::new());
    for (events, trust) in side_by_side(jobs) {
        let (model, suite) = match trust {
            0 => ("trace_original", &mut mortal),
            _ => ("trace_original_god", &mut god),
        };
        let trace = trace(&events, trust > 0);
        let matched = spec(model)
            .check(&trace)
            .unwrap_or_else(|e| panic!("{e}\n{}", trace.text()));
        suite.record(&matched);
    }
    let missing = |suite: &CoverageSuite| {
        let mut names = short(suite.missing_actions());
        names.retain(|name| !IMPOSSIBLE.contains(&name.as_str()));
        names.sort();
        names
    };
    // Only a god has a copy in gods.d.
    assert_eq!(
        missing(&mortal),
        ["copy_after_failed_write", "copy_to_gods"]
    );
    // The recorded god is never new, so there is always a file to move, and never deleted.
    let never = [
        "delete_char",
        "skip_copy",
        "skip_move_live",
        "skip_unlink_bak_after",
    ];
    assert_eq!(missing(&god), never);
}

/// The check can fail: the same recordings do not fit the fixed save order, a recording with
/// two steps exchanged fits neither, and nor does one where the login finds less than it did.
#[test]
fn wrong_recordings_are_rejected() {
    let (events, found) = killed_at(MORTAL_STEPS, 0);
    assert!(found);
    let real = trace(&events, false);
    spec("trace_original").assert_conforms(&real);
    let report = spec("trace_fixed").assert_diverges(&real).to_string();
    assert!(report.contains("move_live_to_bak"), "{report}");

    let renames: Vec<usize> = (0..events.len())
        .filter(|&i| events[i]["op"] == "rename")
        .collect();
    let mut exchanged = events.clone();
    exchanged.swap(renames[0], renames[1]);
    spec("trace_original").assert_diverges(&trace(&exchanged, false));

    let mut lost = events.clone();
    lost.last_mut().unwrap()["files"]["live"] = Value::Null;
    spec("trace_original").assert_diverges(&trace(&lost, false));
}

/// A server that dies at any moment leaves the character playable, with the last finished
/// save or a newer one.
#[test]
#[ignore = "SaveChar in src/recept.c renames the live file away before the new one is in place"]
fn a_crash_at_any_moment_keeps_the_character() {
    let jobs: Vec<Box<dyn FnOnce() -> (usize, bool) + Send>> = (1..=MORTAL_STEPS)
        .map(|n| Box::new(move || (n, killed_at(n, 0).1)) as Box<_>)
        .collect();
    let lost: Vec<usize> = side_by_side(jobs)
        .into_iter()
        .filter(|(_, found)| !found)
        .map(|(n, _)| n)
        .collect();
    assert_eq!(
        lost,
        [] as [usize; 0],
        "the character is gone after a kill before these operations"
    );
}
