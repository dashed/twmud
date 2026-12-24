//! How the Rust side puts a save in the place of the last one, on real files: `game::save`,
//! `rules::install` and `tw`, seen by the recorder of file operations (interpose/fileops.c), and
//! held against spec/install.spock.
//!
//! No test here takes the power away. The recording has each fsync(2) that the program asks for, and
//! the spec says what may be left after a loss of power at any moment of it.

use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use conformance::playable::{character, name, named, plain_character};
use conformance::save::Save;
use conformance::server::World;
use conformance::{fileops, scratch};
use ephyra::Source;
use game::save::{NotInstalled, Why};
use rules::install::{Disk, Failed, Step};
use serde_json::{Value, json};
use spock_trace::{Coverage, CoverageSuite, Spec, Trace};
use tw::runtime::{DirLock, Recovery, Use, prepare};

use crate::roundtrip::{check_updated, load, visit};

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
}

const NONE: Fault = Fault {
    kill: None,
    fail: None,
    full: false,
};

impl Run {
    fn new(root: &Path, label: &str) -> Run {
        let dir = root.join(label);
        for folder in ["players.d/p", "gods.d/p", "panic.d"] {
            fs::create_dir_all(dir.join("lib").join(folder)).unwrap();
        }
        let mut save = named(character(&mut Source::new(7, 30)), NAME);
        let saves = (0..4).map(|n| {
            save.logon += 60;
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

    /// True if it was killed.
    fn watched(&self, mut command: Command, fault: Fault) -> bool {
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
        let killed = output.status.signal() == Some(libc::SIGKILL);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success() || killed, "{said}");
        if !killed {
            self.note("ended");
        }
        killed
    }

    /// The Rust server puts these saves in place, one after the other.
    fn install(&self, saves: &[usize], fault: Fault) -> bool {
        self.note("served");
        let mut command = Command::new(env!("CARGO_BIN_EXE_install-save"));
        command.arg(self.dir.join("lib"));
        command.args(saves.iter().map(|n| &self.saves[*n]));
        self.watched(command, fault)
    }

    /// What `tw` does before it starts a server.
    fn start(&self, fault: Fault) -> bool {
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
    // tried a second time counts as another save, with the same contents.
    let mut known: Vec<(Value, usize)> = Vec::new();
    let mut count = 0;
    let mut starting = false;
    // `tw` and the server run one after the other, and are one program to the spec.
    let mut running = true;
    for (n, event) in events.iter().enumerate() {
        let op = event["op"].as_str().unwrap();
        let ok = event["ok"] != json!(false);
        let from = event["a"].as_str().unwrap_or_default();
        let to = event["b"].as_str().unwrap_or_default();
        let tmp = from.ends_with(&format!("{NAME}.tmp"));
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
            "unlink" if !ok => continue,
            "unlink" if tmp => "clear",
            // `tw` keeps a whole one that is not needed.
            "rename" if starting && tmp && to.contains("character-backups/") => "clear",
            "create" | "fsync" if from.contains("character-backups") => continue,
            "create" if tmp => {
                count += 1;
                "open"
            }
            "fsync" if tmp && ok => {
                // Also when `tw` does it again, for a first save.
                known.retain(|(_, n)| *n != count);
                known.push((event["files"]["tmp"].clone(), count));
                "flush"
            }
            "fsync" if tmp => "fail",
            "rename" if tmp && ok => "swapped",
            "rename" if tmp => "swap_fails",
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
                (None, _) if field == "fresh" => json!(count),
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
            kill: None,
            fail: Some(at).filter(|at| *at > 0),
            full: at == 0,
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
    assert_eq!(failed, ["Flush", "FlushFolder", "Swap", "Write"]);

    suite.assert_coverage(&Coverage::new().require_fields(["live", "fresh", "told"]));
    let missing = suite.missing_actions().into_iter();
    let mut missing: Vec<_> = missing
        .map(|a| a.rsplit("::").next().unwrap().to_owned())
        .collect();
    missing.sort();
    assert_eq!(missing, ["leave", "lose_power", "play", "tell"]);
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
}

/// The C++ server goes on from what Rust has put in place, wherever Rust was killed, and Rust from
/// what the C++ server has saved. So whoever has tried the Rust server can go back.
#[test]
fn both_servers_go_on_from_each_other() {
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
    let made = |seed: usize, name: &str| named(character(&mut Source::new(seed as u64, 30)), name);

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

    for round in ["the first time", "after Rust has saved again"] {
        let server = world.start();
        visit(&server, names.len());
        server.stop();
        assert_eq!(start(), Recovery::default());
        for (n, name) in names.iter().enumerate() {
            let who = format!("{name}, {round}");
            let mut after = load(&world, name);
            assert_eq!(after.items(), before[n].items(), "{who}");
            // Each login turns the items round.
            after.objects.clone_from(&before[n].objects);
            check_updated(&before[n], &after, &who);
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
}

/// Writes down what it is asked to do, and one of these fails.
struct Paper<'a> {
    fails: Option<Step>,
    asked: &'a mut Vec<Step>,
}

impl Paper<'_> {
    fn does(&mut self, step: Step) -> Result<(), Step> {
        self.asked.push(step);
        if self.fails == Some(step) {
            Err(step)
        } else {
            Ok(())
        }
    }
}

impl Disk for Paper<'_> {
    type Error = Step;

    fn create(&mut self) -> Result<(), Step> {
        self.does(Step::Create)
    }

    fn write(&mut self, _: &[u8]) -> Result<(), Step> {
        self.does(Step::Write)
    }

    fn flush(&mut self) -> Result<(), Step> {
        self.does(Step::Flush)
    }

    fn swap(&mut self) -> Result<(), Step> {
        self.does(Step::Swap)
    }

    fn flush_folder(&mut self) -> Result<(), Step> {
        self.does(Step::FlushFolder)
    }
}

/// Whatever fails ends it, and is said, and the save is not lost with it.
#[test]
fn whoever_fails_has_the_save_back() {
    const STEPS: [Step; 5] = [
        Step::Create,
        Step::Write,
        Step::Flush,
        Step::Swap,
        Step::FlushFolder,
    ];
    let of = |name: &str| {
        let mut save = plain_character(NAME);
        save.name = name.into();
        let bytes = save.encode();
        let save = game::save::read(&bytes).unwrap().exact().unwrap();
        (bytes, save)
    };
    for fails in STEPS.map(Some).into_iter().chain([None]) {
        let (bytes, save) = of("Propinstall");
        let (mut asked, mut whose) = (Vec::new(), String::new());
        let done = save.install(|name| {
            whose = name.as_str().to_owned();
            let asked = &mut asked;
            Paper { fails, asked }
        });
        assert_eq!(whose, NAME);
        let last = fails.map_or(STEPS.len(), |step| step as usize + 1);
        assert_eq!(asked, STEPS[..last]);
        match (done, fails) {
            (Ok(installed), None) => assert_eq!(installed.of().as_str(), NAME),
            (Err(NotInstalled { save, why }), Some(step)) => {
                assert_eq!(why, Why::Disk(Failed { step, why: step }));
                assert_eq!(save.to_bytes().unwrap(), bytes);
            }
            (done, _) => panic!("{fails:?} gives {done:?}"),
        }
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
        let (_, save) = of(name);
        let done = save.install(|_| -> Paper<'_> { panic!("a file for {name:?}") });
        assert_eq!(done.unwrap_err().why, Why::Name, "{name:?}");
    }
}
