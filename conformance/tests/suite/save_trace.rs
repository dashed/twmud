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
use std::process::Command;
use std::sync::OnceLock;
use std::thread::sleep;
use std::time::Duration;

use crate::side_by_side;
use conformance::compile::Build;
use conformance::fileops;
use conformance::playable::{PASSWORD, character, named};
use conformance::server::{Client, QUICK, Server, World};
use ephyra::Source;
use serde_json::{Value, json};
use spock_trace::{CoverageSuite, Rejected, Spec, Trace};
use std::os::unix::process::ExitStatusExt;

const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/save.spock");

pub fn spec(model: &'static str) -> Spec<'static> {
    Spec::new(SPEC, Some(model))
}

/// One character on one runtime directory, over any number of servers.
struct Run {
    world: World,
    /// Where the character's files are: in `world`, until it moves.
    lib: PathBuf,
    name: String,
    build: Build,
    log: PathBuf,
}

#[derive(Clone, Copy, Default)]
struct Fault {
    /// Kill the server before this file operation.
    kill: Option<usize>,
    /// Use this signal for it instead of SIGKILL.
    signal: Option<i32>,
    /// Make this one, a flush, fail.
    fail: Option<usize>,
}

impl Run {
    /// `trust` above 0 makes a god, whose saves are also copied to `gods.d`. `None` starts
    /// without the character.
    fn new(label: &str, build: Build, trust: Option<u8>) -> Run {
        let world = World::new(label);
        let run = Run {
            log: world.root.join("fileops"),
            lib: world.lib(),
            name: format!(
                "prop{}",
                label.replace(|c: char| !c.is_ascii_lowercase(), "")
            ),
            build,
            world,
        };
        assert!(run.name.len() <= 16, "the server refuses {}", run.name);
        if let Some(trust) = trust {
            let mut save = named(character(&mut Source::new(7, 30)), &run.name);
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
        self.lib
            .join(dir)
            .join("p")
            .join(format!("{}{suffix}", self.name))
    }

    /// Log something the server's file operations do not show, with the files as they are.
    fn note(&self, op: &str) {
        let files = json!({
            "live": fileops::describe(&self.path("players.d", "")),
            "tmp": fileops::describe(&self.path("players.d", ".tmp")),
            "bak": fileops::describe(&self.path("players.d", ".bak")),
            "god": fileops::describe(&self.path("gods.d", "")),
            "crash": fileops::describe(&self.lib.join("panic.d").join(&self.name)),
        });
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
            .unwrap();
        writeln!(
            log,
            "{}",
            json!({"op": op, "name": self.name, "files": files})
        )
        .unwrap();
    }

    fn server(&self, fault: Fault) -> Server<'_> {
        let mut server = self.world.launch(self.build, |command| {
            World::hurry(command, QUICK);
            fileops::record(command, &self.log);
            command.env("FILEOPS_WATCH", format!("p/{}", self.name));
            if let Some(n) = fault.kill {
                command.env("FILEOPS_KILL", n.to_string());
            }
            if let Some(signal) = fault.signal {
                command.env("FILEOPS_SIGNAL", signal.to_string());
            }
            if let Some(n) = fault.fail {
                command.env("FILEOPS_FAIL", n.to_string());
            }
        });
        assert!(server.wait_until_ready(), "{}", self.world.log());
        server
    }

    /// Take the character's files to another directory, for a server that many share.
    fn move_to(&mut self, world: &World) {
        let from = self.lib.clone();
        for dir in ["players.d", "gods.d"] {
            for suffix in ["", ".tmp", ".bak"] {
                let file = self.path(dir, suffix);
                if file.exists() {
                    let to = world.lib().join(file.strip_prefix(&from).unwrap());
                    fs::copy(file, to).unwrap();
                }
            }
        }
        self.lib = world.lib();
    }

    /// Delete an unfinished save, before a server starts again. To `tw` this is a step of its
    /// own, `cleanup`. To src/autorun it was part of the `restart`.
    fn clean_up(&self, op: &str) {
        let _ = fs::remove_file(self.path("players.d", ".tmp"));
        self.note(op);
    }

    /// What `tw` does before it starts a server. Killed before operation `kill`, if it has as
    /// many, which is returned.
    fn recover(&self, kill: Option<usize>) -> bool {
        self.note("recovery");
        let mut command = Command::new(env!("CARGO_BIN_EXE_prepare"));
        command.args([&self.lib, &self.world.root]).arg("serve");
        command.current_dir(&self.lib);
        fileops::record(&mut command, &self.log);
        command.env("FILEOPS_WATCH", format!("p/{}", self.name));
        if let Some(n) = kill {
            command.env("FILEOPS_KILL", n.to_string());
        }
        let status = command.status().unwrap();
        if status.signal() == Some(libc::SIGKILL) {
            return true;
        }
        assert!(status.success());
        self.note("cleanup");
        false
    }

    /// Everything that `tw` has kept of this character.
    fn kept(&self) -> Vec<Vec<u8>> {
        let folder = self.world.root.join("character-backups");
        let files = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
        files.map(|file| fs::read(file).unwrap()).collect()
    }

    /// Type the name at a new server. True when the server knows the character.
    fn find(&self, client: &mut Client) -> bool {
        client.send(&self.name);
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
pub fn next_second() {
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
    trace_with_events(events, god).0
}

/// Also returns, for each line of the trace, the event that it is about.
pub fn trace_with_events(events: &[Value], god: bool) -> (Trace, Vec<&Value>) {
    let trace = Trace::new();
    let mut about = Vec::new();
    let name = events[0]["name"].as_str().unwrap();
    let mut version = 0;
    let mut known = HashMap::from([(events[0]["files"]["live"].clone(), 0)]);
    let (mut flushed, mut written, mut copied, mut replaced) = (false, false, false, false);
    let mut failed = false;
    let (mut recovering, mut cleaned) = (false, false);
    for event in events {
        let op = event["op"].as_str().unwrap();
        let ok = event["ok"] != json!(false);
        let from = event["a"].as_str().unwrap_or_default();
        let to = event["b"].as_str().unwrap_or_default();
        let crash_save = from.contains("panic.d/");
        let is = |path: &str, suffix: &str| path.ends_with(&format!("{name}{suffix}"));
        let action = match op {
            "start" => "init",
            // panic_save writes panic.d/NAME.tmp, and its rename makes the save.
            "open" if crash_save => {
                version += 1;
                "open_crash_save"
            }
            "flush" if crash_save => continue,
            "rename" if crash_save && to.contains("panic.d/") => {
                let old = known.insert(event["files"]["crash"].clone(), version);
                assert_eq!(old, None, "a crash save with the contents of another");
                "write_crash_save"
            }
            // `tw`, before it starts a server again.
            "recovery" => {
                (recovering, cleaned) = (true, false);
                continue;
            }
            "create" if from.contains("character-backups/") => "keep_previous",
            "rename" if crash_save && to.contains("character-backups/") => "set_crash_save_aside",
            "rename" if crash_save => "use_crash_save",
            "unlink" if recovering && is(from, ".tmp") => {
                cleaned = true;
                "delete_tmp"
            }
            "kill" if recovering => "kill_tw",
            "cleanup" if cleaned => continue,
            "open" => {
                version += 1;
                (flushed, written, copied, replaced) = (false, false, false, false);
                failed = false;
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
            "restart" | "login" => {
                recovering = false;
                op
            }
            _ => panic!("no step for {event}"),
        };
        let file = |which: &str| match &event["files"][which] {
            Value::Null => json!("Absent"),
            contents => known
                .get(contents)
                .map_or(json!("Torn"), |v| json!({"Save": v})),
        };
        let mut state = json!({
            "live": file("live"),
            "tmp": file("tmp"),
            "bak": file("bak"),
            "crash": file("crash"),
        });
        if god {
            state["god"] = file("god");
        }
        if action == "init" {
            trace.init(state)
        } else {
            trace.step(action, (), state)
        }
        about.push(event);
    }
    (trace, about)
}

/// A new character is made, plays and is deleted.
fn whole_life() -> Vec<Value> {
    let run = Run::new("life", Build::Normal, None);
    let server = run.server(Fault::default());
    let mut client = server.connect();
    client.create(&run.name, PASSWORD);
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

fn enter(server: &Server, name: &str) -> Client {
    let mut client = server.connect();
    client.send(name);
    client.expect("Password: ");
    password(&mut client);
    client.send("1");
    client.expect("watch your back!");
    next_second();
    client
}

/// The second save fails, and the next one works.
fn full_disk(trust: u8) -> Vec<Value> {
    let run = Run::new(
        if trust > 0 { "fullgod" } else { "full" },
        Build::Normal,
        Some(trust),
    );
    let server = run.server(Fault {
        // The operation after the first save opens the file of the second.
        fail: Some(last_step(Build::Normal, trust) + 2),
        ..Fault::default()
    });
    let mut client = enter(&server, &run.name);
    client.send("save");
    client.expect("SAVE FAILED");
    next_second();
    client.send("save");
    client.expect("Saving.");
    next_second();
    server.stop();
    run.finish()
}

/// The server crashes, and its crash save takes the place of the last one, although `tw` is
/// killed at its first attempt. Then it crashes again, and is started without `tw` and
/// plays on, so that the second crash save is older than the last save.
fn crashes(trust: u8) -> Vec<Value> {
    let label = if trust > 0 { "crashgod" } else { "crash" };
    let run = Run::new(label, Build::Normal, Some(trust));
    let live = || fs::read(run.path("players.d", "")).unwrap();
    let crash = |mut server: Server| {
        next_second();
        let before = live();
        run.note("panic");
        server.signal(libc::SIGSEGV);
        let status = server.wait(Duration::from_secs(20)).expect("an end");
        assert_eq!(status.signal(), Some(libc::SIGABRT));
        assert!(before == live(), "the crash replaced the save");
        next_second();
        before
    };
    let server = run.server(Fault::default());
    let client = enter(&server, &run.name);
    let before = crash(server);
    drop(client);
    assert!(run.recover(Some(2)), "tw did less than expected");
    run.recover(None);
    assert!(before != live() && run.kept().contains(&before));

    let server = run.server(Fault::default());
    assert!(run.find(&mut server.connect()), "the character is gone");
    let client = enter(&server, &run.name);
    crash(server);
    drop(client);
    run.clean_up("restart");
    let server = run.server(Fault::default());
    let mut client = server.connect();
    assert!(run.find(&mut client), "the character is gone");
    password(&mut client);
    play(&mut client);
    run.note("kill");
    server.signal(libc::SIGKILL);
    drop(server);
    let before = live();
    run.recover(None);
    assert!(before == live());
    let server = run.server(Fault::default());
    assert!(run.find(&mut server.connect()), "the character is gone");
    server.stop();
    run.finish()
}

fn mortal_crashes() -> &'static Vec<Value> {
    static RECORDING: OnceLock<Vec<Value>> = OnceLock::new();
    RECORDING.get_or_init(|| crashes(0))
}

/// The server crashes in the middle of a save, when the character's equipment is off. There
/// must be no crash save then, so to the spec this is a kill.
fn crash_during_a_save() -> Vec<Value> {
    let run = Run::new("interrupted", Build::Normal, Some(0));
    let mut server = run.server(Fault {
        kill: Some(2),
        signal: Some(libc::SIGSEGV),
        ..Fault::default()
    });
    let mut client = server.connect();
    client.send(&run.name);
    client.expect("Password: ");
    password(&mut client);
    client.send("1");
    let status = server.wait(Duration::from_secs(20)).expect("an end");
    assert_eq!(status.signal(), Some(libc::SIGABRT));
    drop(server);
    run.recover(None);
    let server = run.server(Fault::default());
    assert!(run.find(&mut server.connect()), "the character is gone");
    server.stop();
    run.finish()
}

/// Kill the server before its file operation `n`.
fn kill_at(build: Build, n: usize, trust: u8) -> Run {
    let letter = |i: usize| (b'a' + i as u8) as char;
    let label = format!("kill{}{}", letter(n), letter(trust.into()));
    let run = Run::new(&label, build, Some(trust));
    let mut server = run.server(Fault {
        kill: Some(n),
        ..Fault::default()
    });
    let mut client = server.connect();
    for (line, prompt) in [
        (run.name.as_str(), "Password: "),
        (PASSWORD, "PRESS RETURN: "),
        ("", "Pick one: "),
        ("1", "watch your back!"),
    ] {
        client.send(line);
        if client
            .wait_for(&[prompt], Duration::from_secs(10))
            .is_none()
        {
            break;
        }
    }
    let status = server
        .wait(Duration::from_secs(20))
        .expect("the server is killed");
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    drop(server);
    run
}

/// Start the server again after [`kill_at`], and look for the character. If it is there, it
/// plays on. Also returns whether it was.
fn killed_at(build: Build, n: usize, trust: u8) -> (Vec<Value>, bool) {
    let run = kill_at(build, n, trust);
    run.clean_up("cleanup");
    next_second();
    let server = run.server(Fault::default());
    let mut client = server.connect();
    let found = run.find(&mut client);
    if found {
        password(&mut client);
        play(&mut client);
    }
    server.stop();
    (run.finish(), found)
}

/// File operations from the name to the end of the first save: open, two flushes and a rename,
/// or in the old order two renames and an unlink. A god's login copies the file twice before
/// that, and the save once more.
fn last_step(build: Build, trust: u8) -> usize {
    let save = if build == Build::OldSaveOrder { 6 } else { 4 };
    if trust > 0 { save + 3 } else { save }
}

/// A mortal, killed at the last operation of a save.
fn killed_at_the_end() -> &'static (Vec<Value>, bool) {
    static RECORDING: OnceLock<(Vec<Value>, bool)> = OnceLock::new();
    RECORDING.get_or_init(|| killed_at(Build::Normal, last_step(Build::Normal, 0), 0))
}

/// Steps that the recordings do not show, and why.
const NOT_SHOWN: [(&str, &str); 11] = [
    ("copy_after_failed_write", "only in the old save order"),
    ("move_live_to_bak", "only in the old save order"),
    ("replace_fails", "only in the old save order"),
    ("skip_move_live", "only in the old save order"),
    ("skip_unlink_bak", "only in the old save order"),
    ("unlink_bak", "only in the old save order"),
    ("unlink_bak_after", "only in the old save order"),
    ("restore_tmp", "`tw` recovers files of the old order"),
    ("restore_bak", "`tw` recovers files of the old order"),
    ("sweep_bak", "`tw` recovers files of the old order"),
    ("second_tw_deletes_tmp", "a `tw` without a lock"),
];

type Job<T> = Box<dyn FnOnce() -> T + Send>;
/// The events, and the character's trust.
type Recording = (Vec<Value>, u8);

/// A server is killed before each file operation of a save, and then one server finds all
/// the characters.
fn killed_everywhere() -> Vec<Recording> {
    let mut jobs: Vec<Job<(Run, u8)>> = Vec::new();
    for trust in [0, 1] {
        let last = last_step(Build::Normal, trust);
        // The mortal killed at the last one is `killed_at_the_end`.
        for n in 1..last + usize::from(trust) {
            jobs.push(Box::new(move || {
                let run = kill_at(Build::Normal, n, trust);
                run.clean_up(["cleanup", "restart"][n % 2]);
                (run, trust)
            }));
        }
    }
    let mut runs = side_by_side(jobs);
    let after = World::new("after");
    runs.iter_mut().for_each(|(run, _)| run.move_to(&after));
    let server = after.start();
    for (run, _) in &runs {
        let found = run.find(&mut server.connect());
        assert!(found, "{} is gone", run.name);
    }
    server.stop();
    let recordings = runs.into_iter().map(|(run, trust)| (run.finish(), trust));
    let recordings = recordings.collect();
    after.delete();
    recordings
}

/// Wherever the server dies, the character is still there, and every recording is a behavior
/// of the fixed save order. Together they take every step they can.
#[test]
fn saves_conform_wherever_the_server_dies() {
    let jobs: Vec<Job<Vec<Recording>>> = vec![
        Box::new(|| vec![(whole_life(), 0)]),
        Box::new(|| vec![(full_disk(0), 0)]),
        Box::new(|| vec![(full_disk(1), 1)]),
        Box::new(|| vec![(mortal_crashes().clone(), 0)]),
        Box::new(|| vec![(crashes(1), 1)]),
        Box::new(|| vec![(crash_during_a_save(), 0)]),
        Box::new(|| {
            let (events, found) = killed_at_the_end();
            assert!(found, "the character is gone");
            vec![(events.clone(), 0)]
        }),
        Box::new(killed_everywhere),
    ];
    let recordings: Vec<_> = side_by_side(jobs).into_iter().flatten().collect();
    // The last operation is the last: a mortal's rename, and a god's copy after it.
    let mut ends = 0;
    for (events, trust) in &recordings {
        let end = events[0]["name"].as_str().unwrap();
        let last = (b'a' + last_step(Build::Normal, *trust) as u8) as char;
        if end.starts_with(&format!("propkill{last}")) {
            ends += 1;
            let ops = events.iter().map(|e| e["op"].as_str().unwrap());
            let renames = ops
                .take_while(|op| *op != "kill")
                .filter(|op| *op == "rename");
            assert_eq!(renames.count(), usize::from(*trust), "{end}");
        }
    }
    assert_eq!(
        ends, 2,
        "a mortal and a god are killed at the last operation"
    );
    let (mut mortal, mut god) = (CoverageSuite::new(), CoverageSuite::new());
    for (events, trust) in recordings {
        let (model, suite) = match trust {
            0 => ("trace_fixed", &mut mortal),
            _ => ("trace_fixed_god", &mut god),
        };
        let trace = trace(&events, trust > 0);
        let matched = spec(model)
            .check(&trace)
            .unwrap_or_else(|e| panic!("{e}\n{}", trace.text()));
        suite.record(&matched);
    }
    // Only a god has a copy in gods.d.
    assert_eq!(missing(&mortal), ["copy_to_gods"]);
    // Each save of a god ends with the copy, and the recorded god is never deleted.
    assert_eq!(missing(&god), ["delete_char", "finish_save"]);
}

/// The steps that no recording took, without those in [`NOT_SHOWN`].
fn missing(suite: &CoverageSuite) -> Vec<String> {
    let mut names: Vec<String> = suite
        .missing_actions()
        .into_iter()
        .map(|a| a.rsplit("::").next().unwrap().to_owned())
        .collect();
    for (name, _) in NOT_SHOWN {
        assert!(names.iter().any(|a| a == name), "{name} is shown after all");
    }
    names.retain(|a| !NOT_SHOWN.iter().any(|(name, _)| name == a));
    names.sort();
    names
}

/// The check can fail: these say that something else happened than what did.
#[test]
fn wrong_recordings_are_rejected() {
    let (events, _) = killed_at_the_end();
    spec("trace_fixed").assert_conforms(&trace(events, false));

    let at = |op: &str| events.iter().position(|e| e["op"] == op).unwrap();
    let mut too_early = events.clone();
    too_early.remove(at("rename") - 1);
    spec("trace_fixed").assert_diverges(&trace(&too_early, false));

    let mut lost = events.clone();
    lost[at("login")]["files"]["live"] = Value::Null;
    spec("trace_fixed").assert_diverges(&trace(&lost, false));

    let events = mortal_crashes();
    spec("trace_fixed").assert_conforms(&trace(events, false));
    let is_crash_save =
        |e: &Value| e["op"] == "rename" && e["b"].as_str().unwrap().contains("panic.d/");

    // As the original did: the crash save replaces the character's own.
    let mut over_the_last = events.clone();
    let files = &mut over_the_last[events.iter().position(is_crash_save).unwrap()]["files"];
    files["live"] = files["crash"].take();
    let rejected = spec("trace_fixed").assert_diverges(&trace(&over_the_last, false));
    assert_eq!(step(&over_the_last, &rejected), "write_crash_save");

    // The save that the crash save replaces is not kept.
    let mut not_kept = events.clone();
    not_kept.retain(|e| e["op"] != "create");
    let rejected = spec("trace_fixed").assert_diverges(&trace(&not_kept, false));
    assert_eq!(step(&not_kept, &rejected), "use_crash_save");
}

/// The action on the line that was rejected.
fn step(events: &[Value], rejected: &Rejected) -> String {
    let text = trace(events, false).text().to_string();
    let line = text.lines().nth(rejected.line.unwrap() as usize - 1);
    let line: Value = serde_json::from_str(line.unwrap()).unwrap();
    line["action"].as_str().unwrap().to_owned()
}

/// The check finds the real mistake in a real server: one built without the patch that fixed
/// the order loses the character when it dies between its two renames.
#[test]
#[ignore = "builds a second server, from the patches before 0014"]
fn the_old_save_order_is_rejected() {
    let (events, found) = killed_at(Build::OldSaveOrder, 5, 0);
    assert!(!found);
    let real = trace(&events, false);
    spec("trace_original").assert_conforms(&real);
    let report = spec("trace_fixed").assert_diverges(&real).to_string();
    assert!(report.contains("move_live_to_bak"), "{report}");
}
