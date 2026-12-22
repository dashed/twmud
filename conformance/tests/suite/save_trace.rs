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
use spock_trace::{CoverageSuite, Spec, Trace};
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
                "proptrace{}",
                label.replace(|c: char| !c.is_ascii_lowercase(), "")
            ),
            build,
            world,
        };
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
    for event in events {
        let op = event["op"].as_str().unwrap();
        let ok = event["ok"] != json!(false);
        let from = event["a"].as_str().unwrap_or_default();
        let is = |path: &str, suffix: &str| path.ends_with(&format!("{name}{suffix}"));
        let action = match op {
            "start" => "init",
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
const NOT_SHOWN: [(&str, &str); 18] = [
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
    ("kill_tw", "no `tw` runs here"),
    ("second_tw_deletes_tmp", "a `tw` without a lock"),
    ("panic", "see `a_crash_leaves_the_last_save_alone`"),
    ("open_crash_save", "the server has no crash saves yet"),
    ("write_crash_save", "the server has no crash saves yet"),
    ("keep_previous", "the server has no crash saves yet"),
    ("use_crash_save", "the server has no crash saves yet"),
    ("set_crash_save_aside", "the server has no crash saves yet"),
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
        Box::new(|| {
            let (events, found) = killed_at_the_end();
            assert!(found, "the character is gone");
            vec![(events.clone(), 0)]
        }),
        Box::new(killed_everywhere),
    ];
    let recordings: Vec<_> = side_by_side(jobs).into_iter().flatten().collect();
    // The last operation is the last: a mortal's rename, and a god's copy after it.
    for (events, trust) in &recordings {
        let end = events[0]["name"].as_str().unwrap();
        let last = (b'a' + last_step(Build::Normal, *trust) as u8) as char;
        if end.starts_with(&format!("proptracekill{last}")) {
            let ops = events.iter().map(|e| e["op"].as_str().unwrap());
            let renames = ops
                .take_while(|op| *op != "kill")
                .filter(|op| *op == "rename");
            assert_eq!(renames.count(), usize::from(*trust), "{end}");
        }
    }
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
        .filter(|a| !NOT_SHOWN.iter().any(|(name, _)| name == a))
        .collect();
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

/// What a crashing server has in memory may be damaged, so it must not replace the last save.
#[test]
fn a_crash_leaves_the_last_save_alone() {
    let run = Run::new("crash", Build::Normal, Some(0));
    let mut server = run.server(Fault::default());
    let mut client = enter(&server, &run.name);
    client.send("save");
    client.expect("Saving.");
    next_second();
    let before = fs::read(run.path("players.d", "")).unwrap();
    server.signal(libc::SIGSEGV);
    let status = server
        .wait(Duration::from_secs(20))
        .expect("the server ends");
    assert_eq!(status.signal(), Some(libc::SIGABRT));
    let after = fs::read(run.path("players.d", "")).unwrap();
    assert!(before == after, "the crash replaced the save");
    drop(server);
    run.finish();
}
