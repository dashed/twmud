//! How the Rust side puts a save in the place of the last one, on real files: `game::save`,
//! `rules::install` and `tw`, seen by the recorder of file operations (interpose/fileops.c), and
//! held against spec/install.spock.
//!
//! No test here takes the power away. The recording has each fsync(2) that the program asks for, and
//! the spec says what may be left after a loss of power at any moment of it.

use std::collections::HashMap;
use std::fs::{self, File, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use conformance::hour::Hour;
use conformance::playable::{character, item, name, named, plain_character};
use conformance::save::Save;
use conformance::server::World;
use conformance::world::{NOW, shipped_items};
use conformance::{fileops, scratch};
use ephyra::Source;
use game::last_corpse::Apart;
use game::player::NotInstalled;
use game::player::away::{self, Saves, ToDelete, ToRead};
use game::save::{FileName, InFile, Why};
use game::world::live::{self, Stale};
use game::world::number::ItemNumber;
use machine::install::Place;
use rules::install::{Disk, Failed, Step};
use serde_json::{Value, json};
use spock_trace::{Coverage, CoverageSuite, Spec, Trace};
use tw::runtime::{DirLock, Recovery, Use, prepare};

use crate::roundtrip::{check_updated, load, visit};

mod lists;
mod server;

const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/install.spock");
const NAME: &str = "propinstall";
/// Of one save on a file system that does what it is told: a leftover is looked for, and the file is
/// made, flushed and renamed, and the folder flushed.
const OPERATIONS: usize = 5;

fn spec(model: &'static str) -> Spec<'static> {
    Spec::new(SPEC, Some(model))
}

/// A directory of `tw` with one character, over any number of programs.
struct Run {
    dir: PathBuf,
    /// Files with a save each, all different.
    saves: Vec<PathBuf>,
    log: PathBuf,
}

/// What goes wrong for a program.
#[derive(Clone, Copy, Default)]
struct Fault {
    /// It is killed before this file operation.
    kill: Option<usize>,
    /// This one fails.
    fail: Option<usize>,
    /// The disk is full.
    full: bool,
    /// It reports the second save before attempting installation.
    early: bool,
}

const NONE: Fault = Fault {
    kill: None,
    fail: None,
    full: false,
    early: false,
};

#[derive(Debug, PartialEq)]
enum End {
    Well,
    Killed,
    /// What it said.
    Failed(String),
}

impl End {
    fn killed(self) -> bool {
        match self {
            End::Well => false,
            End::Killed => true,
            End::Failed(said) => panic!("{said}"),
        }
    }
}

impl Run {
    fn new(root: &Path, label: &str) -> Run {
        let dir = root.join(label);
        for folder in ["players.d/p", "gods.d/p", "panic.d"] {
            fs::create_dir_all(dir.join("lib").join(folder)).unwrap();
        }
        let mut save = named(character(&mut Source::new(7, 30)), NAME);
        let saves = (0..4).map(|n| {
            save.description = format!("save {n}\n").into_bytes();
            let file = dir.join(format!("save{n}"));
            fs::write(&file, save.encode()).unwrap();
            file
        });
        let run = Run {
            saves: saves.collect(),
            log: dir.join("log"),
            dir,
        };
        run.note("begin");
        run
    }

    fn note(&self, op: &str) {
        let file = |suffix: &str| {
            let name = format!("lib/players.d/p/{NAME}{suffix}");
            fileops::describe(&self.dir.join(name))
        };
        let files = json!({"live": file(""), "tmp": file(".tmp")});
        let mut log = fs::read(&self.log).unwrap_or_default();
        log.extend(format!("{}\n", json!({"op": op, "files": files})).into_bytes());
        fs::write(&self.log, log).unwrap();
    }

    /// How it ended. It says so itself if something went wrong, or it was killed.
    fn watched(&self, mut command: Command, fault: Fault) -> End {
        // The recorder looks for the character from the current directory.
        command.current_dir(self.dir.join("lib"));
        fileops::record(&mut command, &self.log);
        command.env("FILEOPS_WATCH", format!("p/{NAME}"));
        if let Some(n) = fault.kill {
            command.env("FILEOPS_KILL", n.to_string());
        }
        if let Some(n) = fault.fail {
            command.env("FILEOPS_FAIL", n.to_string());
        }
        if fault.full {
            let whole = fs::metadata(&self.saves[0]).unwrap().len();
            command.env("LIMIT", (whole - 1).to_string());
        }
        let output = command.output().unwrap();
        if output.status.signal() == Some(libc::SIGKILL) {
            return End::Killed;
        }
        self.note("ended");
        if output.status.success() {
            return End::Well;
        }
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(1), "{said}");
        End::Failed(said)
    }

    /// The Rust server puts these saves in place, one after the other. True if it was killed.
    fn install(&self, saves: &[usize], fault: Fault) -> bool {
        self.note("served");
        let mut command = Command::new(env!("CARGO_BIN_EXE_install-save"));
        command.arg(self.dir.join("lib"));
        command.env("TELL_EARLY", if fault.early { "1" } else { "0" });
        command.args(saves.iter().map(|n| &self.saves[*n]));
        self.watched(command, fault).killed()
    }

    /// What `tw` does before it starts a server. True if it was killed.
    fn start(&self, fault: Fault) -> bool {
        self.tw(fault).killed()
    }

    fn tw(&self, fault: Fault) -> End {
        self.note("start");
        let mut command = Command::new(env!("CARGO_BIN_EXE_prepare"));
        command
            .args([&self.dir.join("lib"), &self.dir])
            .arg("serve");
        self.watched(command, fault)
    }

    fn events(&self) -> Vec<Value> {
        fileops::read(&self.log)
    }

    /// What NAME holds now: one of the saves, or nothing.
    fn save(&self) -> Option<usize> {
        let name = self.dir.join("lib/players.d/p").join(NAME);
        let found = fs::read(name).ok()?;
        let is_it = |save: &PathBuf| fs::read(save).unwrap() == found;
        Some(self.saves.iter().position(is_it).expect("a whole save"))
    }

    /// Whether a loss of power leaves all the bytes of NAME, if the folder is as it is now.
    fn is_sure(&self) -> bool {
        self.is_flushed(&format!("players.d/p/{NAME}"))
    }

    fn is_flushed(&self, path: &str) -> bool {
        // By number: whether its bytes have reached the disk, and whether a flush has failed.
        let mut files = Vec::new();
        let mut names = HashMap::new();
        for event in self.events() {
            let name = |which: &str| {
                let path = event[which].as_str().unwrap_or_default();
                let folders = ["players.d/", "panic.d/", "character-backups/"];
                let at = folders.iter().find_map(|folder| path.find(folder));
                path[at.unwrap_or(0)..].to_owned()
            };
            let mut new = || {
                files.push((false, false));
                files.len() - 1
            };
            match (event["op"].as_str().unwrap(), event["ok"] != json!(false)) {
                ("create", true) => {
                    names.insert(name("a"), new());
                }
                ("rename", true) => {
                    let file = names.remove(&name("a")).unwrap_or_else(new);
                    names.insert(name("b"), file);
                }
                // The system may drop what it could not write. Then a second flush of the same file
                // has nothing to do, and goes well.
                ("fsync", ok) => {
                    let file = *names.entry(name("a")).or_insert_with(new);
                    let (flushed, failed) = &mut files[file];
                    *flushed |= ok && !*failed;
                    *failed |= !ok;
                }
                _ => {}
            }
        }
        names.get(path).is_some_and(|file| files[*file].0)
    }

    /// Of how many saves somebody was told that they are in place.
    fn told(&self) -> usize {
        self.events().iter().filter(|e| e["op"] == "told").count()
    }
}

/// Each operation by the name that the spec has for it. Which of them may follow which is up to
/// the spec.
fn trace(events: &[Value]) -> Trace {
    let is_folder = |event: &Value| {
        let of = event["a"].as_str().unwrap_or_default();
        of.ends_with("/players.d/p")
    };
    let trace = Trace::new();
    // What the recorder gives for the contents of a file, and which saves had them. One that is
    // tried a second time, or that `tw` copies, counts as another save, with the same contents.
    let mut known: Vec<(Value, usize)> = Vec::new();
    let mut count = 0;
    // The one in NAME.tmp.
    let mut opened = 0;
    let mut starting = false;
    // `tw` and the server run one after the other, and are one program to the spec.
    let mut running = true;
    for (n, event) in events.iter().enumerate() {
        let op = event["op"].as_str().unwrap();
        let ok = event["ok"] != json!(false);
        let from = event["a"].as_str().unwrap_or_default();
        let to = event["b"].as_str().unwrap_or_default();
        let tmp = from.ends_with(&format!("{NAME}.tmp"));
        // `tw` puts a NAME.tmp in place by way of a new file with the same bytes.
        let copy = from.ends_with(&format!("{NAME}.mended"));
        let new = tmp || copy;
        let folder = is_folder(event);
        let action = match op {
            "begin" => "",
            "start" => {
                starting = true;
                if running {
                    trace.step("kill", (), json!({}));
                }
                running = true;
                "start"
            }
            "served" => {
                starting = false;
                assert!(running, "nothing starts the server after a kill but tw");
                continue;
            }
            "ended" => continue,
            "kill" => {
                running = false;
                "kill"
            }
            // There was none.
            "unlink" if !ok || copy => continue,
            "unlink" if tmp => "clear",
            // `tw` keeps a whole one that is not needed.
            "rename" if starting && tmp && to.contains("character-backups/") => "clear",
            "create" | "fsync" if from.contains("character-backups") => continue,
            "create" if copy => {
                let tmp = &event["files"]["tmp"];
                if known.iter().all(|(file, _)| file != tmp) {
                    known.push((tmp.clone(), opened));
                }
                count += 1;
                "restore"
            }
            "create" if tmp => {
                count += 1;
                opened = count;
                "open"
            }
            "fsync" if new && ok => {
                known.push((event["files"]["tmp"].clone(), count));
                "flush"
            }
            "fsync" if new => "fail",
            "rename" if new && ok => "swapped",
            "rename" if new => "swap_fails",
            "fsync" if folder && ok => "flush_folder",
            "fsync" if folder => "flush_folder_fails",
            "failed" if from == "Write" => "fail",
            // The operation itself was the step.
            "failed" => continue,
            // Said with the fsync of the folder, or else at the wrong moment.
            "told" if n > 0 && is_folder(&events[n - 1]) => continue,
            "told" => "tell",
            _ => panic!("no step for {event}"),
        };
        let mut state = json!({});
        let files = &event["files"];
        for (field, file) in [("live", "live"), ("fresh", "tmp")] {
            let Some(file) = files.get(file) else {
                continue;
            };
            let mut numbers = known.iter().filter(|(f, _)| f == file).map(|(_, n)| *n);
            state[field] = match (numbers.next(), numbers.next()) {
                _ if file.is_null() => json!(0),
                (Some(n), None) => json!(n),
                // Which of two tries it is cannot be seen.
                (Some(_), Some(_)) => continue,
                // It is being written, or was when the program ended.
                (None, _) if field == "fresh" => json!(opened),
                // Something that is not whole, or was never flushed.
                (None, _) => json!(-1),
            };
        }
        let told = events.get(n + 1).is_some_and(|next| next["op"] == "told");
        if action == "flush_folder" && told {
            state["told"] = json!(count);
        }
        if action.is_empty() {
            trace.init(state);
        } else {
            trace.step(action, (), state);
        }
    }
    trace
}

fn check(suite: &mut CoverageSuite, run: &Run) {
    let trace = trace(&run.events());
    let matched = spec("trace_install").check(&trace);
    suite.record(&matched.unwrap_or_else(|e| panic!("{e}\n{}", trace.text())));
}

#[test]
fn nobody_else_reads_the_first_save_of_a_character() {
    let root = scratch("install-mode");
    fs::create_dir_all(root.join("players.d/z")).unwrap();
    let mut place = Place::of_player(&root, "zed");
    let _ = place.install(b"the hash of a password").unwrap();
    let mode = fs::metadata(&place.name).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
    fs::remove_dir_all(root).unwrap();
}

/// Wherever the server is killed, and wherever `tw` is killed after it, the character has a whole
/// save: the last one of which somebody was told, or a newer one. Every recording is a behavior of
/// the spec, so a loss of power at any moment would have left as much.
#[test]
fn a_save_is_whole_wherever_the_server_dies() {
    let root = scratch("install");
    let mut suite = CoverageSuite::new();
    let mut runs = 0;
    let kill = |n| Fault {
        kill: Some(n),
        ..NONE
    };
    'server: for at in 1.. {
        for then in 1.. {
            let run = Run::new(&root, &format!("{at}-{then}"));
            let safe = |told: usize| {
                let least = told.checked_sub(1);
                assert!(run.save() >= least, "killed at {at}, and tw at {then}");
                run.save()
            };
            let server_killed = run.install(&[0, 1], kill(at));
            let told = run.told();
            safe(told);
            let tw_killed = run.start(kill(then));
            safe(told);
            if tw_killed {
                run.start(NONE);
            }
            let found = safe(told);
            // Once more, and it finds nothing to do.
            run.start(NONE);
            assert_eq!(run.save(), found);
            run.install(&[2, 3], NONE);
            assert_eq!(run.save(), Some(3));
            check(&mut suite, &run);
            runs += 1;
            if !tw_killed {
                if !server_killed {
                    break 'server;
                }
                break;
            }
        }
    }
    println!("{runs} runs with a kill");
    assert!(runs > 15, "only {runs} runs");

    // The disk is full, or one operation of the first two saves fails. The next try is right.
    let mut failed = Vec::new();
    for at in 0..=12 {
        let run = Run::new(&root, &format!("fails-{at}"));
        let fault = Fault {
            fail: Some(at).filter(|at| *at > 0),
            full: at == 0,
            ..NONE
        };
        run.install(&[0, 1], fault);
        assert_eq!(run.save(), Some(1));
        assert_eq!(run.told(), 2);
        let events = run.events();
        let steps = events.iter().filter(|e| e["op"] == "failed");
        failed.extend(steps.map(|e| e["a"].as_str().unwrap().to_owned()));
        check(&mut suite, &run);
    }
    failed.sort();
    failed.dedup();
    assert_eq!(failed, ["Create", "Flush", "FlushFolder", "Swap", "Write"]);

    suite.assert_coverage(&Coverage::new().require_fields(["live", "fresh", "told"]));
    let missing = suite.missing_actions().into_iter();
    let mut missing: Vec<_> = missing
        .map(|a| a.rsplit("::").next().unwrap().to_owned())
        .collect();
    missing.sort();
    let not_ours = ["leave", "leave_to_system", "lose_power", "play", "tell"];
    assert_eq!(missing, not_ours);
    fs::remove_dir_all(root).unwrap();
}

/// A flush that has failed is not made good by a second one of the same file. Whoever wrote the file
/// is gone, and the next program sees all its bytes, which may be nowhere but in memory.
#[test]
fn a_flush_that_failed_is_not_trusted() {
    let root = scratch("install-again");
    let fails = |n| Fault {
        fail: Some(n),
        ..NONE
    };

    // The first save of a character is whole but for its flush, and the server is killed.
    let run = Run::new(&root, "first");
    let fault = Fault {
        kill: Some(4),
        ..fails(3)
    };
    assert!(run.install(&[0], fault));
    let events = run.events();
    // (A leftover that is looked for and not there is no failure, but one that cannot be deleted is.)
    let failed = |events: &[Value], at: usize| {
        let is_failure = |e: &Value| match e["op"].as_str() {
            Some("fsync" | "rename") => true,
            Some("unlink") => e["n"] == json!(at),
            _ => false,
        };
        events
            .iter()
            .any(|e| e["ok"] == json!(false) && is_failure(e))
    };
    assert!(failed(&events, 3));
    assert_eq!(run.save(), None);
    run.start(NONE);
    assert_eq!(run.save(), Some(0));
    assert!(run.is_sure(), "a loss of power takes the first save");
    check(&mut CoverageSuite::new(), &run);

    // Or `tw` itself fails, at any of its operations, and is started again.
    let name = |suffix: &str| format!("players.d/p/{NAME}{suffix}");
    let mut failures = 0;
    for from in [name(".tmp"), name(".bak"), format!("panic.d/{NAME}")] {
        for at in 1.. {
            let run = Run::new(&root, &format!("{}-{at}", from.replace('/', "-")));
            let lib = run.dir.join("lib");
            // A crash save takes the place of an older one.
            if from.starts_with("panic.d") {
                fs::copy(&run.saves[1], lib.join(name(""))).unwrap();
                let old = File::options()
                    .write(true)
                    .open(lib.join(name("")))
                    .unwrap();
                let hours = Duration::from_secs(7200);
                old.set_modified(SystemTime::now() - hours).unwrap();
            }
            let source = lib.join(&from);
            fs::copy(&run.saves[0], &source).unwrap();
            fs::set_permissions(&source, Permissions::from_mode(0o640)).unwrap();
            let file = File::options().write(true).open(&source).unwrap();
            let saved_at = SystemTime::now() - Duration::from_secs(3600);
            file.set_modified(saved_at).unwrap();
            let end = run.tw(fails(at));
            assert_ne!(end, End::Killed);
            run.start(NONE);
            let what = format!("{from}, after a failure at {at}: {end:?}");
            assert_eq!(run.save(), Some(0), "{what}");
            assert!(run.is_sure(), "a loss of power takes NAME: {what}");
            assert!(!source.exists(), "{what}");
            // It is that save, and not one of today.
            let is = fs::metadata(lib.join(name(""))).unwrap();
            assert_eq!(is.modified().unwrap(), saved_at, "{what}");
            assert_eq!(is.permissions().mode() & 0o777, 0o640, "{what}");
            // Whatever fails is said. What cannot be flushed is no reason to go on.
            let events = run.events();
            let failed = failed(&events, at);
            assert_eq!(failed, end != End::Well, "{what}");
            failures += usize::from(failed);
            if events.iter().all(|e| e["n"].as_u64() < Some(at as u64)) {
                break;
            }
        }
    }
    println!("tw failed {failures} times");
    assert!(failures >= 9, "only {failures}");

    // A NAME that was cut off is mended, and what it was is kept.
    let (mut failures, mut at) = (0, 1);
    loop {
        let run = Run::new(&root, &format!("cut-{at}"));
        let save = fs::read(&run.saves[0]).unwrap();
        let cut = &save[..save.len() - 1];
        fs::write(run.dir.join("lib").join(name("")), cut).unwrap();
        let end = run.tw(fails(at));
        run.start(NONE);
        let what = format!("cut off, after a failure at {at}: {end:?}");
        assert!(run.is_sure(), "a loss of power takes NAME: {what}");
        let kept = format!("character-backups/{NAME}.1");
        assert_eq!(fs::read(run.dir.join(&kept)).unwrap(), cut, "{what}");
        assert!(
            run.is_flushed(&kept),
            "a loss of power takes {kept}: {what}"
        );
        failures += usize::from(failed(&run.events(), at));
        if run
            .events()
            .iter()
            .all(|e| e["n"].as_u64() < Some(at as u64))
        {
            break;
        }
        at += 1;
    }
    println!("and {failures} times as it mended");
    assert!(failures >= 5, "only {failures}");
    fs::remove_dir_all(root).unwrap();
}

/// The check can fail, and does so at the operation that is wrong.
#[test]
fn a_wrong_order_is_noticed_where_it_happens() {
    let root = scratch("install-wrong");
    let run = Run::new(&root, "right");
    run.install(&[0, 1], NONE);
    let events = run.events();
    fs::remove_dir_all(root).unwrap();
    spec("trace_install").assert_conforms(&trace(&events));

    // The line of the second save that has this operation.
    let last = |op: &str, of: &str| {
        let is_it = |e: &Value| e["op"] == op && e["a"].as_str().is_some_and(|a| a.ends_with(of));
        events.iter().rposition(is_it).unwrap()
    };
    let refused = |events: &[Value]| {
        let trace = trace(events);
        let rejected = spec("trace_install").assert_diverges(&trace);
        let text = trace.text().to_string();
        let line = text.lines().nth(rejected.line.unwrap() as usize - 1);
        let line: Value = serde_json::from_str(line.unwrap()).unwrap();
        line["action"].as_str().unwrap().to_owned()
    };

    // The bytes are not flushed before the rename.
    let mut unflushed = events.clone();
    unflushed.remove(last("fsync", ".tmp"));
    assert_eq!(refused(&unflushed), "swapped");

    // They are flushed, but only after it.
    let mut late = events.clone();
    late.swap(last("fsync", ".tmp"), last("rename", ".tmp"));
    assert_eq!(refused(&late), "swapped");

    // Somebody is told before the folder is flushed.
    let mut unsure = events.clone();
    unsure.remove(last("fsync", "/players.d/p"));
    assert_eq!(refused(&unsure), "tell");

    // Somebody is told before the save is in place.
    let mut early = events.clone();
    let told = early.remove(last("told", NAME));
    early.insert(last("rename", ".tmp"), told);
    assert_eq!(refused(&early), "tell");

    // This writer really reports the second save too soon. Both installations finish,
    // so the readback alone cannot expose the error.
    let root = scratch("install-early");
    let run = Run::new(&root, "early");
    let fault = Fault {
        early: true,
        ..NONE
    };
    assert!(!run.install(&[0, 1], fault));
    assert_eq!(run.save(), Some(1));
    assert_eq!(run.told(), 2);
    let events = run.events();
    fs::remove_dir_all(root).unwrap();
    assert_eq!(refused(&events), "tell");
}

/// The C++ server goes on from what Rust has put in place, wherever Rust was killed, and Rust from
/// what the C++ server has saved. So whoever has tried the Rust server can go back.
#[test]
fn both_servers_go_on_from_each_other() {
    for (who, before, after) in Hour::of(played_after_rust) {
        assert_eq!(after.items(), before.items(), "{who}");
        // Each login turns the items round.
        let after = Save {
            objects: before.objects.clone(),
            ..after
        };
        check_updated(&before, &after, &who);
    }
}

/// Everybody as Rust left them, and after they have played.
fn played_after_rust(hour: &Hour) -> Vec<(String, Save, Save)> {
    let world = World::new("install-both");
    // Killed before each operation of one save, and not at all; and, on a full disk, before a second
    // try takes away the half of the first.
    let mut cases: Vec<(usize, bool)> = (1..=OPERATIONS + 1).map(|kill| (kill, false)).collect();
    cases.push((3, true));
    let names: Vec<String> = (0..cases.len()).map(name).collect();
    let file = world.root.join("save");
    // Puts it in place. Whether it is the character's save then.
    let install = |save: &Save, name: &str, (kill, full): (usize, bool)| {
        let bytes = save.encode();
        fs::write(&file, &bytes).unwrap();
        let log = world.root.join(format!("log-{name}-{}", save.logon));
        let mut command = Command::new(env!("CARGO_BIN_EXE_install-save"));
        command.arg(world.lib()).arg(&file).current_dir(world.lib());
        fileops::record(&mut command, &log);
        command.env("FILEOPS_WATCH", format!("{}/{name}", &name[..1]));
        command.env("FILEOPS_KILL", kill.to_string());
        if full {
            command.env("LIMIT", (bytes.len() - 1).to_string());
        }
        let status = command.status().unwrap();
        assert_eq!(status.success(), kill > OPERATIONS, "{name}, {kill}");
        let told = fileops::read(&log).iter().any(|e| e["op"] == "told");
        assert_eq!(told, kill > OPERATIONS);
        // The rename is the last operation but the fsync of the folder.
        kill >= OPERATIONS
    };
    // What a start of `tw` does and says. The next one has nothing to do.
    let start = || {
        let _lock = DirLock::acquire(&world.root).unwrap();
        let mut starts = [(); 2].map(|()| {
            let ready = prepare(&world.lib(), &world.root, Use::Serve).unwrap();
            ready.recovery
        });
        assert_eq!(starts[1], Recovery::default());
        std::mem::take(&mut starts[0])
    };
    let found = |name: &str| Save::decode(&fs::read(world.save_path(name)).unwrap()).unwrap();
    // One is another one, with other items, aliases and numbers, but the same name and password.
    let made = |seed: usize, name: &str| Save {
        logon: hour.began(),
        ..named(character(&mut Source::new(seed as u64, 30)), name)
    };

    // Two were killed when all of the new save was there, which is kept, and one when half was.
    let recovers = || {
        let recovery = start();
        assert_eq!((recovery.set_aside.len(), recovery.removed), (2, 1));
        let rest = Recovery {
            set_aside: Vec::new(),
            removed: 0,
            ..recovery
        };
        assert_eq!(rest, Recovery::default());
    };

    let mut before: Vec<Save> = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let (old, new) = (made(n, name), made(100 + n, name));
        fs::write(world.save_path(name), old.encode()).unwrap();
        let is_new = install(&new, name, cases[n]);
        before.push(if is_new { new } else { old });
        assert_eq!(found(name), before[n], "{:?}", cases[n]);
    }
    recovers();

    let mut played = Vec::new();
    for round in ["the first time", "after Rust has saved again"] {
        let server = hour.start(&world);
        visit(&server, names.len());
        server.stop();
        assert_eq!(start(), Recovery::default());
        for (n, name) in names.iter().enumerate() {
            let who = format!("{name}, {round}");
            played.push((who, before[n].clone(), load(&world, name)));
        }
        if round != "the first time" {
            break;
        }
        for (n, name) in names.iter().enumerate() {
            let old = found(name);
            let new = Save {
                title: b"is back".to_vec(),
                ..old.clone()
            };
            let case = cases[names.len() - 1 - n];
            before[n] = if install(&new, name, case) { new } else { old };
            assert_eq!(found(name), before[n], "{case:?}");
        }
        recovers();
    }
    world.delete();
    played
}

/// The file of one player. It writes down what it is asked to do, and one of these fails.
#[derive(Default)]
struct Paper {
    fails: Option<Step>,
    /// Whether it did what fails all the same.
    did_it: bool,
    asked: Vec<Step>,
    whose: String,
    new: Vec<u8>,
    file: Option<Vec<u8>>,
}

impl Paper {
    /// The one new file, by what the writer asked, by the temporary file left over
    /// and by whether the lists have the new name.
    fn listing(&self, listed: bool) -> Trace {
        let trace = Trace::new();
        trace.init(json!({"live": 0, "fresh": 0}));
        for (at, step) in self.asked.iter().copied().enumerate() {
            let failed = Some(step) == self.fails;
            let action = match step {
                Step::Create => "open",
                Step::Write if !failed => continue,
                Step::Write => "fail",
                Step::Flush => ["flush", "fail"][usize::from(failed)],
                Step::Swap => ["swapped", "swap_fails"][usize::from(failed)],
                Step::FlushFolder => ["flush_folder", "flush_folder_fails"][usize::from(failed)],
            };
            let mut observed = json!({});
            if at + 1 == self.asked.len() {
                observed = json!({
                    "live": usize::from(listed),
                    "fresh": usize::from(!self.new.is_empty()),
                });
            }
            trace.step(action, (), observed);
        }
        trace
    }

    fn does(&mut self, step: Step) -> Result<(), &'static str> {
        self.asked.push(step);
        if step == Step::Swap && (self.fails != Some(step) || self.did_it) {
            self.file = Some(std::mem::take(&mut self.new));
        }
        if self.fails == Some(step) {
            Err("it fails")
        } else {
            Ok(())
        }
    }
}

impl Disk for &mut Paper {
    type Error = &'static str;

    fn create(&mut self) -> Result<(), &'static str> {
        self.does(Step::Create)
    }

    fn write(&mut self, save: &[u8]) -> Result<(), &'static str> {
        self.new = save.to_vec();
        self.does(Step::Write)
    }

    fn flush(&mut self) -> Result<(), &'static str> {
        self.does(Step::Flush)
    }

    fn swap(&mut self) -> Result<(), &'static str> {
        self.does(Step::Swap)
    }

    fn flush_folder(&mut self) -> Result<(), &'static str> {
        self.does(Step::FlushFolder)
    }
}

impl Saves for Paper {
    type Error = &'static str;
    type Disk<'a> = &'a mut Paper;

    fn save_of(&mut self, _: ToRead<'_>) -> Result<Option<Vec<u8>>, &'static str> {
        Ok(self.file.clone())
    }

    fn new_save(&mut self, who: &FileName, _: Apart) -> &mut Paper {
        self.whose = who.as_str().to_owned();
        self
    }

    fn pending_save() -> Self::Error {
        "unconfirmed death"
    }

    fn delete_save(&mut self, gone: ToDelete) -> Result<(), &'static str> {
        panic!("nobody deletes {:?}", gone.of());
    }

    fn remove_corpse(&mut self, gone: &Stale) -> Result<(), &'static str> {
        panic!("nobody has made a copy of a corpse: {gone:?}");
    }
}

/// Whatever fails ends it, and is said, and the save is not lost with it. The world knows what is in the
/// file then: a thing that did not get there does not count.
#[test]
fn whoever_fails_has_the_save_back() {
    const STEPS: [Step; 5] = [
        Step::Create,
        Step::Write,
        Step::Flush,
        Step::Swap,
        Step::FlushFolder,
    ];
    let things = shipped_items(&[]);
    let nobody = || live::World::new(things.clone());
    let of = |world: &live::World, name: &str| {
        let mut save = plain_character(NAME);
        save.name = name.into();
        save.objects = vec![item(1, -1)];
        let bytes = save.encode();
        let save = game::save::read(&bytes).unwrap().exact().unwrap();
        (bytes, away::create(world, save).expect("nobody plays"))
    };
    let kind = ItemNumber(item(1, -1).vnum.into());
    let failing = STEPS.map(|step| (Some(step), step == Step::FlushFolder));
    for (fails, did_it) in failing
        .into_iter()
        .chain([(Some(Step::Swap), true), (None, true)])
    {
        let mut world = nobody();
        let (bytes, save) = of(&world, "Propinstall");
        let mut paper = Paper {
            fails,
            did_it,
            ..Paper::default()
        };
        let done = save.install(&mut world, &mut paper);
        assert_eq!(paper.whose, NAME);
        let last = fails.map_or(STEPS.len(), |step| step as usize + 1);
        assert_eq!(paper.asked, STEPS[..last]);
        match (done, fails) {
            (Ok(installed), None) => assert_eq!(installed.of().as_str(), NAME),
            (Err(NotInstalled { save, why, file }), Some(step)) => {
                let why_not = "it fails";
                assert_eq!(why, Why::Disk(Failed { step, why: why_not }));
                assert_eq!(save.to_bytes().unwrap(), bytes);
                let expected = if did_it { InFile::This } else { InFile::Last };
                assert_eq!(file, expected, "{step:?}");
            }
            (done, _) => panic!("{fails:?} gives {done:?}"),
        }
        assert_eq!(paper.file.is_some(), did_it);
        let listed = world.known().has(NAME.as_bytes());
        if fails != Some(Step::Create) {
            let model = spec("trace_install");
            model.assert_conforms(&paper.listing(listed));
            model.assert_diverges(&paper.listing(!listed));
        }
        assert_eq!(listed, did_it, "{fails:?}");
        let counts = world.item_count(kind).unwrap().in_files;
        assert_eq!(counts, u32::from(did_it), "{fails:?}");
        assert_eq!(world.check(), Vec::<String>::new());
    }

    // No file has such a name, and nobody looks for one.
    for name in [
        "",
        "../b/bob",
        "bob.tmp",
        "bob ",
        "b0b",
        "abcdefghijklmnopq",
    ] {
        let mut world = nobody();
        let (_, save) = of(&world, name);
        let mut paper = Paper::default();
        let done = save.install(&mut world, &mut paper);
        assert_eq!(done.unwrap_err().why, Why::Name, "{name:?}");
        assert_eq!(paper.asked, []);
    }
}

/// What a save that was cut short has left goes first, so that no start makes a save of it again. Whatever cannot
/// be deleted, the world counts what is in the save as long as that is there.
#[test]
fn whoever_is_deleted_counts_as_long_as_their_save_is_there() {
    let lib = scratch("deleted");
    let folders =
        ["players.d", "gods.d", "eqlist.d", "mail"].map(|folder| lib.join(folder).join("p"));
    for folder in &folders {
        fs::create_dir_all(folder).unwrap();
    }
    let place = Place::of_player(&lib, NAME);
    let disk = ::server::files::Files::of(&lib);
    let mut world = live::World::new(shipped_items(&[]));
    let mut save = plain_character(NAME);
    save.objects = vec![item(1, -1)];
    let kind = ItemNumber(item(1, -1).vnum.into());
    let name = FileName::of(NAME.as_bytes()).unwrap();
    let [_, gods, lists, _] = folders.map(|folder| folder.join(NAME));
    for (in_the_way, stays) in [(&place.new, true), (&gods, true), (&lists, false)] {
        if in_the_way == &lists {
            // A failed report must leave the save in place.
            fs::create_dir(&lists).unwrap();
        } else {
            // An older, longer report must be replaced in full.
            fs::write(&lists, [b'x'; 200]).unwrap();
            fs::set_permissions(&lists, fs::Permissions::from_mode(0o644)).unwrap();
        }
        let save = game::save::read(&save.encode()).unwrap().exact().unwrap();
        let save = away::create(&world, save).expect("nobody plays");
        let installed = save.install(&mut world, &mut disk.of_players(NOW));
        assert_eq!(installed.unwrap().of(), &name);
        assert!(world.known().has(NAME.as_bytes()));
        if in_the_way != &lists {
            assert!(fs::read(&lists).unwrap().ends_with(b" - thing\n"));
            let mode = fs::metadata(&lists).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            fs::create_dir(in_the_way).unwrap();
        }
        assert!(away::delete(&mut world, &name, &mut disk.of_players(NOW)).is_err());
        assert_eq!(place.name.exists(), stays, "{in_the_way:?}");
        let counts = world.item_count(kind).unwrap().in_files;
        assert_eq!(counts, u32::from(stays), "{in_the_way:?}");
        let is_known = world.known().has(NAME.as_bytes());
        assert_eq!(is_known, stays, "{in_the_way:?}");
        fs::remove_dir(in_the_way).unwrap();
        away::delete(&mut world, &name, &mut disk.of_players(NOW)).unwrap();
        assert!(!lists.exists());
        assert_eq!(world.item_count(kind).unwrap().in_files, 0);
    }
    fs::remove_dir_all(lib).unwrap();
}

/// Issue #990: offline replacements must revalidate the actual on-disk bytes under the directory
/// lock in both the original world and a reopened world (which has no cached file digest).
///
/// Exercises all four original/reopened × V2/V1 trials using the real production file writer
/// (`server::files::Files::of(&lib).of_players(NOW)` under `tw::runtime::DirLock`) and independent
/// byte readback after two `tw::runtime::prepare(..., Use::Serve)` recoveries, plus:
/// - genuine creation (`away::create`) and refusal of duplicate creation over an existing file,
/// - missing replacement source leaving no file behind,
/// - unreadable replacement source leaving durable V2 bytes unchanged,
/// - unaffected second player continuing to create and edit independently,
/// - retry from the newly read V2 version persisting V3 after two recoveries,
/// - production trace conformance against `spec/offline_authority.spock`.
#[test]
fn reopened_world_rejects_stale_offline_save() {
    use game::session::{Change, Name};

    const OFFLINE_SPEC: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../spec/offline_authority.spock"
    );

    let root = scratch("offline-authority");
    let lib = root.join("lib");
    for folder in ["players.d", "gods.d", "eqlist.d", "mail"] {
        fs::create_dir_all(lib.join(folder).join("p")).unwrap();
        fs::create_dir_all(lib.join(folder).join("b")).unwrap();
    }
    fs::create_dir_all(lib.join("panic.d")).unwrap();

    let lock = DirLock::acquire(&root).unwrap();
    let saves = ::server::files::Files::of(&lib);
    let place = Place::of_player(&lib, NAME);
    let player_name = FileName::of(NAME.as_bytes()).unwrap();
    let who = Name::saved(NAME.as_bytes().to_vec());
    let defs = shipped_items(&[]);

    // Helper: run startup recovery twice (as a restart would) and read back durable bytes.
    let recover_twice = |dir: &Path, path: &Path| -> Vec<u8> {
        prepare(&dir.join("lib"), dir, Use::Serve).unwrap();
        prepare(&dir.join("lib"), dir, Use::Serve).unwrap();
        fs::read(path).unwrap()
    };

    // Build production trace for `spec/offline_authority.spock` (`trace_offline`).
    let trace = Trace::new();
    trace.init(json!({
        "disk": "Absent",
        "highest": 0,
        "cached": "Unknown",
        "regressed": false,
    }));

    // Genuine creation via `away::create` (V1).
    let mut original = live::World::new(defs.clone());
    let mut raw_v1 = plain_character(NAME);
    raw_v1.description = b"version 1\n".to_vec();
    let v1_writable = game::save::read(&raw_v1.encode()).unwrap().exact().unwrap();
    let _ = away::create(&original, v1_writable)
        .expect("nobody plays")
        .install(&mut original, &mut saves.of_players(NOW))
        .expect("genuine creation succeeds when file is absent");
    let v1_bytes = fs::read(&place.name).unwrap();
    trace.step(
        "create_v1",
        (),
        json!({"disk": "V1", "highest": 1, "cached": "KnownV1", "regressed": false}),
    );

    // Duplicate create-if-absent while file exists on disk must be refused without changing V1.
    let dup_writable = game::save::read(&raw_v1.encode()).unwrap().exact().unwrap();
    let err = away::create(&original, dup_writable)
        .expect("nobody plays")
        .install(&mut original, &mut saves.of_players(NOW))
        .unwrap_err();
    assert!(matches!(err.why, Why::Pending), "{err:?}");
    assert_eq!(fs::read(&place.name).unwrap(), v1_bytes);

    // Upgrade V1 -> V2 via away::open_player + away::read + away::change.
    let found_v1 = away::open_player(&mut original, &mut saves.of_players(NOW), &player_name)
        .unwrap()
        .expect("V1 exists");
    let read_v1 = away::read(&mut original, &who, &found_v1)
        .unwrap()
        .exact()
        .unwrap();
    let draft_v2 = away::change(&original, read_v1, Change::Description(b"version 2\n")).unwrap();
    let _ = draft_v2
        .install(&mut original, &mut saves.of_players(NOW))
        .expect("V1 -> V2 replacement succeeds");
    let v2_bytes = fs::read(&place.name).unwrap();
    assert_ne!(v1_bytes, v2_bytes);
    trace.step(
        "replace_from_v1_to_v2",
        (),
        json!({"disk": "V2", "highest": 2, "cached": "KnownV2", "regressed": false}),
    );

    // 4-case matrix from #990: (original, reopened) x (V2 current input, V1 stale input).
    // Crucially, in the reopened world we do NOT call `away::read` before `away::write`, so
    // `world.file_save_digest(&player_name)` is genuinely `None` (uncached after restart).
    // All four trials must retain V2 bytes after two recoveries.
    for reopened in [false, true] {
        for (label, input_bytes, expect_ok) in [
            ("current V2", &v2_bytes, true),
            ("stale V1", &v1_bytes, false),
        ] {
            let mut world = if reopened {
                prepare(&lib, &root, Use::Serve).unwrap();
                live::World::new(defs.clone())
            } else {
                // World with cached digest of V2, matching `original` right after V2 install.
                let mut w = live::World::new(defs.clone());
                let cur = away::open_player(&mut w, &mut saves.of_players(NOW), &player_name)
                    .unwrap()
                    .unwrap();
                let cur_w = away::read(&mut w, &who, &cur).unwrap().exact().unwrap();
                let _ = away::write(&w, cur_w)
                    .unwrap()
                    .install(&mut w, &mut saves.of_players(NOW))
                    .unwrap();
                w
            };

            let chosen = game::save::read(input_bytes).unwrap().exact().unwrap();
            let draft = away::write(&world, chosen).expect("nobody plays");
            let outcome = draft.install(&mut world, &mut saves.of_players(NOW));
            if expect_ok {
                assert!(
                    outcome.is_ok(),
                    "reopened={reopened} {label} should be accepted: {outcome:?}"
                );
            } else {
                let err = outcome.expect_err("stale V1 draft must be refused");
                assert!(
                    matches!(
                        err,
                        NotInstalled {
                            why: Why::Pending,
                            ..
                        }
                    ),
                    "reopened={reopened} {label}: unexpected error {err:?}"
                );
                if reopened {
                    trace.step(
                        "reopen",
                        (),
                        json!({"disk": "V2", "highest": 2, "cached": "Unknown", "regressed": false}),
                    );
                    trace.step(
                        "replace_stale_v1",
                        (),
                        json!({"disk": "V2", "highest": 2, "cached": "Unknown", "regressed": false}),
                    );
                }
            }
            let durable = recover_twice(&root, &place.name);
            assert_eq!(
                durable, v2_bytes,
                "reopened={reopened} {label} must retain durable V2 after two recoveries"
            );
        }
    }

    // Unreadable replacement source must be refused and leave durable V2 unchanged.
    let mut reopened = live::World::new(defs.clone());
    let v2_for_err = game::save::read(&v2_bytes).unwrap().exact().unwrap();
    let draft_unreadable =
        away::change(&reopened, v2_for_err, Change::Description(b"unreadable\n")).unwrap();
    fs::set_permissions(&place.name, Permissions::from_mode(0o000)).unwrap();
    trace.step(
        "disk_unreadable",
        (),
        json!({"disk": "Unreadable", "highest": 2, "cached": "Unknown", "regressed": false}),
    );
    let unreadable_res = draft_unreadable.install(&mut reopened, &mut saves.of_players(NOW));
    fs::set_permissions(&place.name, Permissions::from_mode(0o600)).unwrap();
    assert!(matches!(unreadable_res.unwrap_err().why, Why::Pending));
    assert_eq!(recover_twice(&root, &place.name), v2_bytes);
    trace.step(
        "replace_from_v2_to_v3",
        (),
        json!({"disk": "Unreadable", "highest": 2, "cached": "Unknown", "regressed": false}),
    );
    trace.step(
        "disk_readable_v2",
        (),
        json!({"disk": "V2", "highest": 2, "cached": "Unknown", "regressed": false}),
    );

    // Retry from the newly read V2 version succeeds and persists V3 after two recoveries.
    let fresh_v2 = away::open_player(&mut reopened, &mut saves.of_players(NOW), &player_name)
        .unwrap()
        .unwrap();
    let read_v2 = away::read(&mut reopened, &who, &fresh_v2)
        .unwrap()
        .exact()
        .unwrap();
    let draft_v3 = away::change(&reopened, read_v2, Change::Description(b"version 3\n")).unwrap();
    let _ = draft_v3
        .install(&mut reopened, &mut saves.of_players(NOW))
        .expect("retry from freshly read V2 succeeds");
    let v3_bytes = recover_twice(&root, &place.name);
    assert_ne!(v3_bytes, v2_bytes);
    assert_eq!(
        game::save::read(&v3_bytes)
            .unwrap()
            .save()
            .character
            .names
            .description
            .as_bytes(),
        b"version 3\n"
    );
    trace.step(
        "replace_from_v2_to_v3",
        (),
        json!({"disk": "V3", "highest": 3, "cached": "KnownV3", "regressed": false}),
    );

    // Missing replacement source must be refused and leave the player absent.
    let ghost_who = Name::saved(b"bystander".to_vec());
    let ghost_name = FileName::of(b"bystander").unwrap();
    let ghost_place = Place::of_player(&lib, "bystander");
    let mut ghost_raw = plain_character("bystander");
    ghost_raw.description = b"bob v1\n".to_vec();
    let ghost_first = game::save::read(&ghost_raw.encode())
        .unwrap()
        .exact()
        .unwrap();
    let _ = away::create(&reopened, ghost_first)
        .unwrap()
        .install(&mut reopened, &mut saves.of_players(NOW))
        .unwrap();
    let ghost_bytes = fs::read(&ghost_place.name).unwrap();
    let ghost_read = game::save::read(&ghost_bytes).unwrap().exact().unwrap();
    // Delete the file externally before attempting replacement -> missing source must be refused.
    fs::remove_file(&ghost_place.name).unwrap();
    let missing_draft =
        away::change(&reopened, ghost_read, Change::Description(b"ghost\n")).unwrap();
    assert!(matches!(
        missing_draft
            .install(&mut reopened, &mut saves.of_players(NOW))
            .unwrap_err()
            .why,
        Why::Pending
    ));
    assert!(!ghost_place.name.exists());

    // Unaffected second player can still create and edit normally.
    let bob_first = game::save::read(&ghost_raw.encode())
        .unwrap()
        .exact()
        .unwrap();
    let _ = away::create(&reopened, bob_first)
        .unwrap()
        .install(&mut reopened, &mut saves.of_players(NOW))
        .unwrap();
    let bob_found = away::open_player(&mut reopened, &mut saves.of_players(NOW), &ghost_name)
        .unwrap()
        .unwrap();
    let bob_read = away::read(&mut reopened, &ghost_who, &bob_found)
        .unwrap()
        .exact()
        .unwrap();
    let _ = away::change(&reopened, bob_read, Change::Description(b"bob v2\n"))
        .unwrap()
        .install(&mut reopened, &mut saves.of_players(NOW))
        .unwrap();
    let bob_bytes = recover_twice(&root, &ghost_place.name);
    assert_eq!(
        game::save::read(&bob_bytes)
            .unwrap()
            .save()
            .character
            .names
            .description
            .as_bytes(),
        b"bob v2\n"
    );
    // Original player's durable V3 bytes remain untouched.
    assert_eq!(fs::read(&place.name).unwrap(), v3_bytes);

    // Validate the production trace against `spec/offline_authority.spock` (`trace_offline`),
    // and confirm that a stale-overwrite trace diverges.
    let model = Spec::new(OFFLINE_SPEC, Some("trace_offline"));
    model.assert_conforms(&trace);
    let bad = Trace::new();
    bad.init(json!({
        "disk": "Absent",
        "highest": 0,
        "cached": "Unknown",
        "regressed": false,
    }));
    bad.step(
        "create_v1",
        (),
        json!({"disk": "V1", "highest": 1, "cached": "KnownV1", "regressed": false}),
    );
    bad.step(
        "replace_from_v1_to_v2",
        (),
        json!({"disk": "V2", "highest": 2, "cached": "KnownV2", "regressed": false}),
    );
    bad.step(
        "reopen",
        (),
        json!({"disk": "V2", "highest": 2, "cached": "Unknown", "regressed": false}),
    );
    bad.step(
        "replace_stale_v1",
        (),
        json!({"disk": "V1", "highest": 2, "cached": "KnownV1", "regressed": true}),
    );
    model.assert_diverges(&bad);

    drop(lock);
    fs::remove_dir_all(root).unwrap();
}
