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
use conformance::save::Save;
use conformance::server::{Client, QUICK, Server, World};
use ephyra::Source;
use serde_json::{Value, json};
use spock_trace::{Coverage, CoverageSuite, Rejected, Spec, Trace};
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
    /// What the files that a recording starts with are, for one that starts with a save that
    /// was cut off: (what the recorder gives for the file, the spec's name for it).
    labels: Vec<(Value, Value)>,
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
        let run = Run::empty(label, build);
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

    fn empty(label: &str, build: Build) -> Run {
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
            labels: Vec::new(),
        };
        assert!(run.name.len() <= 16, "the server refuses {}", run.name);
        run
    }

    /// A character whose save was cut off 20 bytes into its last item, as krin's and maxx's
    /// were further in, and a god's readable copy in gods.d if `god_copy`. Also returns what
    /// step 4 of recovery makes of the save: the items before the cut, and no aliases.
    fn cut(label: &str, trust: u8, god_copy: bool) -> (Run, Vec<u8>, Vec<u8>) {
        let mut run = Run::empty(label, Build::Normal);
        let mut save = named(character(&mut Source::new(7, 30)), &run.name);
        save.trust = trust;
        save.logon -= 60;
        let whole = save.objects.len().checked_sub(1).expect("an item to cut");
        let mended = Save {
            objects: save.objects[..whole].to_vec(),
            aliases: Vec::new(),
            ..save.clone()
        }
        .encode();
        let cut = save.encode()[..mended.len() - 1 + 20].to_vec();
        let describe = |bytes: &[u8]| {
            let file = run.world.root.join("described");
            fs::write(&file, bytes).unwrap();
            fileops::describe(&file)
        };
        run.labels = vec![
            (describe(&cut), json!({"Cut": 0})),
            (describe(&mended), json!({"Mended": 0})),
        ];
        fs::write(run.path("players.d", ""), &cut).unwrap();
        if god_copy {
            save.logon -= 60;
            let copy = save.encode();
            run.labels.push((describe(&copy), json!({"Save": 0})));
            fs::write(run.path("gods.d", ""), copy).unwrap();
        }
        run.note("start");
        (run, cut, mended)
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
        let mut line = json!({"op": op, "name": self.name, "files": files});
        if op == "start" && !self.labels.is_empty() {
            line["labels"] = json!(self.labels);
        }
        writeln!(log, "{line}").unwrap();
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
    // The spec's name for each file the recording has seen, by what the recorder gives for it.
    let mut known = HashMap::from([(events[0]["files"]["live"].clone(), json!({"Save": 0}))]);
    if let Some(labels) = events[0]["labels"].as_array() {
        known = labels
            .iter()
            .map(|l| (l[0].clone(), l[1].clone()))
            .collect();
    }

    let (mut flushed, mut written, mut copied, mut replaced) = (false, false, false, false);
    let mut failed = false;
    let (mut recovering, mut cleaned) = (false, false);
    // The file that recovery has put in place, until it goes.
    let mut source = None;
    for event in events {
        let op = event["op"].as_str().unwrap();
        let ok = event["ok"] != json!(false);
        let from = event["a"].as_str().unwrap_or_default();
        let to = event["b"].as_str().unwrap_or_default();
        let crash_save = from.contains("panic.d/");
        let is = |path: &str, suffix: &str| path.ends_with(&format!("{name}{suffix}"));
        let kind = |which: &str| {
            known
                .get(&event["files"][which])
                .and_then(|l| l.as_object())
        };
        let is_kind = |which: &str, of: &str| kind(which).is_some_and(|l| l.contains_key(of));
        // Each save becomes NAME by way of NAME.mended. In step 4 the others are gone.
        let of = [
            ("tmp", "restore_tmp"),
            ("bak", "restore_bak"),
            ("crash", "use_crash_save"),
        ];
        let restoring = recovering
            && is(from, ".mended")
            && of.iter().any(|(file, _)| !event["files"][file].is_null());
        // A copy in the backups that is made again takes its own place.
        let again = recovering && is(from, ".new");
        // Step 4 of recovery comes after step 3, which a recorder does not always see.
        // A NAME.mended that a kill left is emptied: with the create after it, one step.
        let emptied = recovering && op == "unlink" && is(from, ".mended");
        let mending = recovering
            && !(emptied || restoring || again)
            // Step 2 copies NAME there too, while the crash save is still beside it.
            && ((op == "create" && from.contains("character-backups/") && event["files"]["crash"].is_null())
                || is(from, ".mended"));
        let step_3 = mending && !cleaned;
        if mending {
            cleaned = true;
        }
        let action = match op {
            "start" => "init",
            // What a loss of power leaves is in spec/install.spock, and not here.
            "fsync" => continue,
            // panic_save writes panic.d/NAME.tmp, and its rename makes the save.
            "open" if crash_save => {
                version += 1;
                "open_crash_save"
            }
            "flush" if crash_save => continue,
            "rename" if crash_save && to.contains("panic.d/") => {
                let old = known.insert(event["files"]["crash"].clone(), json!({"Save": version}));
                assert_eq!(old, None, "a crash save with the contents of another");
                "write_crash_save"
            }
            // `tw`, before it starts a server again.
            "recovery" => {
                (recovering, cleaned, source) = (true, false, None);
                continue;
            }
            "create" | "unlink" | "rename" if again => continue,
            "create" | "unlink" if restoring => continue,
            "rename" if restoring => {
                // The one that NAME is now. If it is none of them, the spec says so.
                let files = &event["files"];
                let there = of.into_iter().filter(|(file, _)| !files[file].is_null());
                let (file, step) = there
                    .clone()
                    .find(|(file, _)| files[file] == files["live"])
                    .or(there.clone().next())
                    .unwrap();
                source = Some(file);
                step
            }
            "unlink" if recovering && source.take().is_some() => "delete_source",
            "create" if mending && is_kind("live", "Cut") && is_kind("god", "Save") => {
                "keep_gods_copy"
            }
            "create" if mending && from.contains("character-backups/") => "keep_cut",
            "unlink" if emptied => continue,
            "create" if mending => "open_mended",
            "rename" if mending => "use_mended",
            "create" if from.contains("character-backups/") => "keep_previous",
            "rename" if crash_save && to.contains("character-backups/") => "set_crash_save_aside",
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
                let old = known.insert(event["files"]["tmp"].clone(), json!({"Save": version}));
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
            // DelChar removes what a save that failed has left, and the god's copy, and the
            // character right after them.
            "unlink" if !ok && is(from, ".tmp") => continue,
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
            // A god's save was cut off: LoadChar copies it over gods.d, then refuses it.
            "refused" => {
                recovering = false;
                "login_refused"
            }
            _ => panic!("no step for {event}"),
        };
        let file = |which: &str| match &event["files"][which] {
            Value::Null => json!("Absent"),
            contents => known.get(contents).cloned().unwrap_or(json!("Torn")),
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
        if step_3 {
            trace.step("delete_tmp", (), state.clone());
            about.push(event);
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

/// A mortal's save was cut off. `tw` is killed before each operation of the mending in turn: the
/// copy is made; once it is there, it is made again in five operations, and NAME.mended is taken away,
/// made, flushed and renamed. Then it finishes. The character plays.
fn mended_after_kills() -> Vec<Value> {
    let (run, cut, mended) = Run::cut("cut", 0, false);
    for kill in [1, 2, 9, 8, 7, 6, 5, 4, 3, 2, 1] {
        assert!(run.recover(Some(kill)), "tw did less than expected");
    }
    run.recover(None);
    assert!(fs::read(run.path("players.d", "")).unwrap() == mended);
    assert!(run.kept() == [cut], "the cut save is kept once");
    let server = run.server(Fault::default());
    let mut client = server.connect();
    assert!(run.find(&mut client), "the character is gone");
    password(&mut client);
    play(&mut client);
    server.stop();
    run.finish()
}

fn mortal_mending() -> &'static Vec<Value> {
    static RECORDING: OnceLock<Vec<Value>> = OnceLock::new();
    RECORDING.get_or_init(mended_after_kills)
}

/// A god's save was cut off, and gods.d has a readable copy: `tw` keeps a copy of that and
/// leaves the choice to the owner. The god's login is refused when it enters the game, but
/// the name has already copied the cut save over gods.d. The next start mends the save, and
/// the god plays.
fn god_beside_a_copy() -> Vec<Value> {
    let (run, cut, mended) = Run::cut("cutgod", 1, true);
    let copy = fs::read(run.path("gods.d", "")).unwrap();
    run.recover(None);
    assert!(fs::read(run.path("players.d", "")).unwrap() == cut);
    assert!(run.kept() == [copy.clone()]);
    let server = run.server(Fault::default());
    let mut client = server.connect();
    client.send(&run.name);
    client.expect("Password: ");
    password(&mut client);
    client.send("1");
    client.expect("file cannot be read.");
    run.note("refused");
    assert!(fs::read(run.path("gods.d", "")).unwrap() == cut);
    run.note("kill");
    server.signal(libc::SIGKILL);
    drop(server);
    run.recover(None);
    assert!(fs::read(run.path("players.d", "")).unwrap() == mended);
    let mut kept = run.kept();
    kept.sort();
    let mut expected = vec![copy, cut];
    expected.sort();
    assert!(kept == expected);
    let server = run.server(Fault::default());
    let mut client = server.connect();
    assert!(run.find(&mut client), "the character is gone");
    password(&mut client);
    play(&mut client);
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
/// or in the old order two renames and an unlink. A god's login copies the file each time that it
/// reads it, twice, or four times since patch 0076, and the save once more.
fn last_step(build: Build, trust: u8) -> usize {
    let (save, read) = match build {
        Build::OldSaveOrder => (6, 2),
        _ => (4, 4),
    };
    if trust > 0 { save + read + 1 } else { save }
}

/// A mortal, killed at the last operation of a save.
fn killed_at_the_end() -> &'static (Vec<Value>, bool) {
    static RECORDING: OnceLock<(Vec<Value>, bool)> = OnceLock::new();
    RECORDING.get_or_init(|| killed_at(Build::Normal, last_step(Build::Normal, 0), 0))
}

/// Steps that the recordings do not show, and why.
const NOT_SHOWN: [(&str, &str); 12] = [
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
    ("mend_before_restoring", "only a deliberate mistake"),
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
        Box::new(|| vec![(mortal_mending().clone(), 0)]),
        Box::new(|| vec![(god_beside_a_copy(), 1)]),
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
    let mut installs = Installs::default();
    let kept: usize = recordings.iter().map(|(e, _)| kept_first(e)).sum();
    assert!(kept > 0);
    for (events, trust) in recordings {
        // Those that start with a save that was cut off name their files.
        let cut = events[0].get("labels").is_some();
        let (model, suite) = match (trust, cut) {
            (0, false) => ("trace_fixed", &mut mortal),
            (_, false) => ("trace_fixed_god", &mut god),
            (0, true) => ("trace_fixed_cut", &mut mortal),
            (_, true) => ("trace_fixed_cut_god", &mut god),
        };
        if trust == 0 && !cut {
            installs.check(&events);
        }
        let trace = trace(&events, trust > 0);
        let matched = spec(model)
            .check(&trace)
            .unwrap_or_else(|e| panic!("{e}\n{}", trace.text()));
        suite.record(&matched);
    }
    installs.finish();
    // What a recording does not tell, the spec can fill in as it likes.
    let files = Coverage::new().require_fields(["live", "tmp", "bak", "crash"]);
    mortal.assert_coverage(&files);
    god.assert_coverage(&files.require_fields(["god"]));
    // Only a god has a copy in gods.d, which a cut-off save may be beside, and copies a cut-off
    // save there before its login is refused.
    assert_eq!(
        missing(&mortal),
        ["copy_to_gods", "keep_gods_copy", "login_refused"]
    );
    // Each save of a god ends with the copy, and the recorded god is never deleted. Only the
    // mortal's mending is killed part way, so that the next start finds the copy kept.
    assert_eq!(
        missing(&god),
        ["delete_char", "finish_save", "skip_keep_cut"]
    );
}

/// What `tw` keeps in `character-backups` is on the disk before something else becomes NAME: also a
/// loss of power leaves one of the two. How often that came up.
fn kept_first(events: &[Value]) -> usize {
    let name = events[0]["name"].as_str().unwrap();
    let (mut waits, mut count) = (Vec::new(), 0);
    for event in events {
        let from = event["a"].as_str().unwrap_or_default();
        let to = event["b"].as_str().unwrap_or_default();
        let backups = "character-backups";
        let is_kept = |path: &str| path.contains(&format!("{backups}/"));
        match event["op"].as_str().unwrap() {
            "create" if is_kept(from) => waits.extend([from, backups]),
            "rename" if is_kept(to) => waits.push(backups),
            "fsync" if event["ok"] != json!(false) => {
                let before = waits.len();
                waits.retain(|path| !from.ends_with(path));
                count += usize::from(before > 0 && waits.is_empty());
            }
            "rename" if to.ends_with(&format!("/{name}")) => {
                assert!(waits.is_empty(), "{waits:?} may be lost with NAME: {event}");
            }
            "recovery" => waits.clear(),
            _ => {}
        }
    }
    count
}

/// The same recordings against spec/install.spock, which says what a save survives. The C++ server
/// keeps one of its two promises: a kill leaves a whole save. It flushes nothing, so that a loss of
/// power may not.
#[derive(Default)]
struct Installs {
    suite: CoverageSuite,
    new_characters: usize,
}

impl Installs {
    fn spec(model: &'static str) -> Spec<'static> {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/install.spock");
        Spec::new(file, Some(model))
    }

    fn check(&mut self, events: &[Value]) {
        if events.iter().any(|event| event["op"] == "panic") {
            return;
        }
        let trace = Installs::trace(events);
        let matched = Installs::spec("trace_cpp").check(&trace);
        self.suite
            .record(&matched.unwrap_or_else(|e| panic!("{e}\n{}", trace.text())));
        // The first save of all has to be the server's own.
        if events[0]["files"]["live"].is_null() {
            let rejected = Installs::spec("trace_install").assert_diverges(&trace);
            let line = rejected.line.unwrap() as usize - 1;
            let line: Value =
                serde_json::from_str(trace.text().lines().nth(line).unwrap()).unwrap();
            assert_eq!(line["action"], "swapped", "of a file that was not flushed");
            self.new_characters += 1;
        }
    }

    fn finish(self) {
        assert!(self.new_characters > 0);
        let missing = self.suite.missing_actions().join(" ");
        for step in ["open", "write", "fail", "swapped", "kill", "start", "clear"] {
            let step = format!("::{step}");
            assert!(!missing.split(' ').any(|m| m.ends_with(&step)), "{missing}");
        }
    }

    /// The operations of the server by the names of that spec, up to the deletion of the character.
    fn trace(events: &[Value]) -> Trace {
        let trace = Trace::new();
        let mut known: Vec<(Value, usize)> = Vec::new();
        let (mut count, mut flushed) = (0, false);
        trace.init(json!({"live": 0, "fresh": 0}));
        let first = &events[0]["files"]["live"];
        if !first.is_null() {
            // The save that the test has put there counts as one that went well.
            count = 1;
            known.push((first.clone(), count));
            for step in ["open", "write", "swapped"] {
                trace.step(step, (), json!({}));
            }
        }
        let mut started = true;
        for (before, event) in events.iter().zip(&events[1..]) {
            let from = event["a"].as_str().unwrap_or_default();
            let ok = event["ok"] != json!(false);
            let action = match event["op"].as_str().unwrap() {
                "open" => {
                    count += 1;
                    flushed = false;
                    "open"
                }
                "flush" if !ok => "fail",
                "flush" if !flushed => {
                    flushed = true;
                    continue;
                }
                "flush" => {
                    known.push((event["files"]["tmp"].clone(), count));
                    "write"
                }
                "rename" if ok => "swapped",
                "kill" => {
                    started = false;
                    "kill"
                }
                // What `tw` does, or the test in its place.
                "recovery" | "cleanup" | "restart" => {
                    if !started {
                        trace.step("start", (), json!({}));
                        started = true;
                    }
                    if event["files"]["tmp"] == before["files"]["tmp"] {
                        continue;
                    }
                    "clear"
                }
                "unlink" if !ok => continue,
                "unlink" if from.ends_with(".tmp") => "clear",
                "unlink" if from.contains("players.d/") => break,
                "unlink" | "system" | "login" | "fsync" => continue,
                op => panic!("no step for {op}"),
            };
            let file = |file: &Value| {
                let is_it = known.iter().find(|(known, _)| known == file);
                // What is not known yet is being written, or was when the server ended.
                is_it.map_or(if file.is_null() { 0 } else { count }, |(_, n)| *n)
            };
            let files = &event["files"];
            let state = json!({"live": file(&files["live"]), "fresh": file(&files["tmp"])});
            trace.step(action, (), state);
        }
        trace
    }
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

    // One wrong value told twice: the crash save is said to have left the last save where it was,
    // and whoever looks at the file later, up to the login, is said to have found that. The
    // recording agrees with itself, so only the spec can say which step was the first wrong one.
    let is_new = |e: &Value| e["op"] == "rename" && e["a"].as_str().unwrap().ends_with(".mended");
    let used = events.iter().position(is_new).unwrap();
    let right = &events[used]["files"]["live"];
    let wrong = &events[used - 1]["files"]["live"];
    assert_ne!(right, wrong);
    let mut lie = events.clone();
    let mut told = Vec::new();
    for event in &mut lie[used..] {
        if event["files"]["live"] == *right {
            event["files"]["live"] = wrong.clone();
            told.push(event["op"].as_str().unwrap().to_owned());
        }
    }
    assert!(
        told[0] == "rename" && told.iter().any(|op| op == "login"),
        "{told:?}"
    );
    let rejected = spec("trace_fixed").assert_diverges(&trace(&lie, false));
    assert_eq!(step(&lie, &rejected), "use_crash_save");

    let events = mortal_mending();
    spec("trace_fixed_cut").assert_conforms(&trace(events, false));
    let is_kept = |e: &Value| e["a"].as_str().unwrap().contains("character-backups/");

    // The save that was cut off is mended without a copy of it.
    let mut not_kept = events.clone();
    not_kept.retain(|e| !(e["op"] == "create" && is_kept(e)));
    let rejected = spec("trace_fixed_cut").assert_diverges(&trace(&not_kept, false));
    assert_eq!(step(&not_kept, &rejected), "open_mended");

    // What goes over the save is not mended: it is still cut off.
    let mut unmended = events.clone();
    let at = unmended.iter().position(is_new).unwrap();
    unmended[at]["files"]["live"] = events[0]["files"]["live"].clone();
    let rejected = spec("trace_fixed_cut").assert_diverges(&trace(&unmended, false));
    assert_eq!(step(&unmended, &rejected), "use_mended");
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
