//! Observe a real handover and the launcher recovery of the same files.
//! The caller has already made the exact images from a world and a player.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use conformance::{fileops, scratch};
use machine::install::{Place, handover::CORPSE, ready};
use serde_json::{Value, json};

use crate::not_in_the_model;

mod cuts;
mod mail;

// A child of another test can briefly inherit every open lock between
// fork and exec. Let a fresh launcher own the lock for each recovery.
fn reopen(root: &Path) -> std::process::Output {
    let lib = root.join("lib");
    let child = Command::new(env!("CARGO_BIN_EXE_prepare"))
        .arg(&lib)
        .arg(root)
        .arg("serve")
        .current_dir(&lib)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let reply = child.wait_with_output().unwrap();
    assert_eq!(
        fs::read_to_string(root.join(tw::runtime::LOCK_FILE)).unwrap(),
        format!("tw {pid}\n"),
        "the launcher must have locked the tested directory"
    );
    reply
}

pub(super) fn restart(root: &Path) {
    let reply = reopen(root);
    assert!(
        reply.status.success(),
        "restart: {}",
        String::from_utf8_lossy(&reply.stderr)
    );
}

fn operation(row: &Value) -> (&str, &Path, &Path) {
    let op = match row["op"].as_str().unwrap() {
        "unlinkat" => "unlink",
        other => other,
    };
    (
        op,
        Path::new(row["a"].as_str().unwrap()),
        Path::new(row["b"].as_str().unwrap()),
    )
}

struct Names {
    temporary: PathBuf,
    active: PathBuf,
    owed: PathBuf,
    successor: PathBuf,
    succeeding: PathBuf,
    sealed: PathBuf,
    owner: PathBuf,
    residual: PathBuf,
    source: PathBuf,
    target: PathBuf,
    taking: PathBuf,
    leaving: PathBuf,
}

impl Names {
    fn new(lib: &Path, kind: &str, player: &Path, body: &Path) -> Self {
        let players = lib.join("players.d");
        let name = player.file_name().unwrap().to_str().unwrap();
        let (source, target) = if kind == "death" {
            (player, body)
        } else {
            (body, player)
        };
        Self {
            temporary: players.join(".copying"),
            active: players.join(format!(".giving-{kind}-{name}")),
            owed: players.join(format!(".giving-owed-{kind}-{name}")),
            successor: players.join(".successor"),
            succeeding: player.with_extension("succeeding"),
            sealed: players.join(format!(".giving-done-{kind}-{name}")),
            owner: players.join(".owner"),
            residual: players.join(".residual"),
            source: source.to_owned(),
            target: target.to_owned(),
            taking: target.with_extension("taking"),
            leaving: if matches!(kind, "empty" | "collect-empty") {
                players.join(".deleting")
            } else {
                source.with_extension("leaving")
            },
        }
    }

    fn private(&self) -> [&Path; 10] {
        [
            &self.temporary,
            &self.active,
            &self.owed,
            &self.successor,
            &self.succeeding,
            &self.sealed,
            &self.owner,
            &self.residual,
            &self.taking,
            &self.leaving,
        ]
    }

    /// The observed directory operation and the name whose folder must
    /// be flushed. A second operation does not stand for that flush.
    fn event(&self, op: &str, a: &Path, b: &Path) -> Option<&'static str> {
        match op {
            "rename" if a == self.temporary && b == self.active => Some("Prepare"),
            "link" if a == self.active && b == self.taking => Some("LinkTarget"),
            "link" if a == self.source && b == self.owner => Some("Pin"),
            "rename" if a == self.temporary && b == self.residual => Some("Stage"),
            "link" if a == self.residual && b == self.leaving => Some("LinkSource"),
            "rename" if a == self.taking && b == self.target => Some("Publish"),
            "rename" if a == self.leaving && b == self.source => Some("Clean"),
            "unlink" if a == self.source => Some("Clean"),
            "rename" if a == self.active && b == self.owed => Some("Owe"),
            "rename" if a == self.temporary && b == self.successor => Some("Propose"),
            "link" if a == self.successor && b == self.succeeding => Some("LinkNext"),
            "rename" if a == self.succeeding && b == self.target => Some("Replace"),
            "rename" if a == self.successor && b == self.owed => Some("Adopt"),
            "unlink" if a == self.succeeding => Some("DropNext"),
            "unlink" if a == self.successor => Some("DiscardNext"),
            "rename" if a == self.active && b == self.sealed => Some("Seal"),
            "rename" if a == self.owed && b == self.sealed => Some("Seal"),
            "unlink" if a == self.owner => Some("Unpin"),
            "unlink" if a == self.leaving => Some("DropSource"),
            "unlink" if a == self.residual => Some("Discard"),
            "unlink" if a == self.taking => Some("DropTarget"),
            "unlink" if a == self.active => Some("Abandon"),
            "unlink" if a == self.sealed => Some("Retire"),
            _ => None,
        }
    }
}

// A disputed receipt cannot authorize even the disposal of a newer save.
fn refuses(root: &Path, names: &Names) {
    let lib = root.join("lib");
    let old = lib.join(CORPSE).with_extension("leaving");
    let new = lib.join("players.d/.deleting");
    let snapshot = || {
        names
            .private()
            .into_iter()
            .chain([&names.source, &names.target, &old, &new].map(PathBuf::as_path))
            .map(|path| {
                path.try_exists().unwrap().then(|| {
                    let file = fs::metadata(path).unwrap();
                    (
                        file.dev(),
                        file.ino(),
                        file.nlink(),
                        fs::read(path).unwrap(),
                    )
                })
            })
            .collect::<Vec<_>>()
    };
    let before = snapshot();
    assert!(ready(&lib).is_err(), "direct start admitted the receipt");
    let reply = reopen(root);
    assert_eq!(
        reply.status.code(),
        Some(1),
        "launcher admitted the receipt"
    );
    let why = String::from_utf8_lossy(&reply.stderr);
    assert!(
        why.contains("finishing an interrupted transfer between two files"),
        "{why}"
    );
    assert!(snapshot() == before, "refusal changed the disputed files");
}

struct Recording<'a> {
    kind: &'a str,
    names: Names,
    lines: Vec<Value>,
    folder: Option<PathBuf>,
    publish: Option<usize>,
    replace: Option<usize>,
    clean: Option<usize>,
    refused: Option<usize>,
    synced: bool,
}

impl<'a> Recording<'a> {
    fn begin(lib: &Path, kind: &'a str, main: &Path, body: &Path) -> Self {
        Self {
            kind,
            names: Names::new(lib, kind, main, body),
            lines: vec![
                json!({"state": {"mode": "open", "kind": kind}}),
                json!({"action": "Begin", "state": {"mode": "writing"}}),
            ],
            folder: None,
            publish: None,
            replace: None,
            clean: None,
            refused: None,
            synced: false,
        }
    }

    fn interrupt(&mut self) {
        self.lines
            .push(json!({"action": "Interrupt", "state": {"mode": "recovery"}}));
    }

    fn read(&mut self, ops: &[Value]) {
        self.after(ops, 0);
    }

    fn after(&mut self, ops: &[Value], consumed: usize) {
        for (index, row) in ops.iter().enumerate().skip(consumed) {
            assert_eq!(row["n"], index + 1);
            let (op, a, b) = operation(row);
            if op == "kill" {
                assert_eq!(index + 1, ops.len());
                self.interrupt();
                return;
            }
            if !row["ok"].as_bool().unwrap() {
                if self.names.event(op, a, b) == Some("Clean") {
                    assert_eq!(
                        op,
                        match self.kind {
                            "empty" => "unlink",
                            "taking" => "rename",
                            _ => panic!("unexpected failure on death"),
                        }
                    );
                    self.refused = Some(index + 1);
                    self.lines.push(json!({"action": "Refusal", "state": {
                        "removed": false, "owed": true,
                    }}));
                } else {
                    // A missing scratch name can be discarded. Neither
                    // a failed flush nor an attempted write counts.
                    assert!(
                        op == "fsync"
                            || (op == "unlink"
                                && a != self.names.target
                                && a != self.names.active
                                && a != self.names.sealed
                                && a != self.names.owed)
                            || op == "mkdir",
                        "unexpected file error {row}"
                    );
                }
                continue;
            }
            if op == "fsync" {
                if a == self.names.temporary {
                    self.synced = true;
                } else if self.folder.as_deref() == Some(a) {
                    self.lines
                        .push(json!({"action": "Confirm", "state": {"flush": "none"}}));
                    self.folder = None;
                }
                continue;
            }
            if op == "create" && a == self.names.temporary {
                self.synced = false;
                continue;
            }
            if let Some(action) = self.names.event(op, a, b) {
                if a == self.names.temporary {
                    assert!(std::mem::take(&mut self.synced), "{row}");
                }
                if self.kind == "empty" && matches!(action, "Publish" | "Discard") {
                    assert!(self.folder.is_none(), "unconfirmed link before {action}");
                }
                if action == "Publish" {
                    assert!(self.publish.replace(index + 1).is_none());
                }
                if action == "Clean" {
                    assert!(self.clean.replace(index + 1).is_none());
                }
                if action == "Replace" {
                    assert!(self.replace.replace(index + 1).is_none());
                }
                let changed = if op == "unlink" { a } else { b };
                self.folder = Some(changed.parent().unwrap().to_owned());
                self.lines
                    .push(json!({"action": action, "state": {"kind": self.kind}}));
            } else {
                for path in [a, b] {
                    assert!(
                        !self.names.private().contains(&path)
                            && path != self.names.source
                            && path != self.names.target,
                        "unrecognized effect {row}"
                    );
                }
            }
        }
    }

    fn check(&self, control: bool) {
        let model = |trace: &[Value]| not_in_the_model("custody/Custody", &[], trace);
        if let Some(line) = model(&self.lines) {
            panic!("transfer at line {line}: {:?}", self.lines[line - 1]);
        }
        if let Some(i) = self.lines.iter().position(|v| v["action"] == "Abandon") {
            let mut bad = self.lines.clone();
            bad[i]["action"] = json!("Retire");
            assert_eq!(model(&bad), Some(i + 1));
        }
        if control {
            // Omit just the confirmation of the source change. It must
            // fail precisely at the rename to the cleanup-only marker.
            let mut bad = self.lines.clone();
            let seal = bad.iter().position(|v| v["action"] == "Seal").unwrap();
            assert_eq!(bad[seal - 2]["action"], "Clean");
            assert_eq!(bad.remove(seal - 1)["action"], "Confirm");
            assert_eq!(model(&bad), Some(seal));
            if let Some(i) = self.lines.iter().position(|v| v["action"] == "Grant") {
                // Both uses require that particular live authority. A
                // persisted receipt on its own would not be enough.
                let mut missing = self.lines.clone();
                missing.remove(i);
                assert!(matches!(
                    missing[i]["action"].as_str(),
                    Some("Propose" | "Release")
                ));
                assert_eq!(model(&missing), Some(i + 1));
            }
        }
    }
}

/// Interrupt on either side of the recipient rename. In a continuation
/// the same two cuts surround publication of the player's later save.
fn observe(
    kind: &str,
    old: &[u8],
    before: Option<&[u8]>,
    player: &[u8],
    after: Option<&[u8]>,
    update: Option<(&str, Option<&[u8]>)>,
) {
    let image = serde_json::to_vec(&(player, before, after, update)).unwrap();
    let wrong = update.is_some_and(|(name, _)| name != "Ann");
    let cleanup = matches!(update, Some((_, None)));
    let mut at = 0;
    // Fail the same operation that actually changed the source in the
    // uninterrupted run. Exercise both an ordinary partial pickup and
    // the final unlink after the holder asks for cleanup alone.
    let mut clean_at = None;
    let probe = kind == "taking" || (cleanup && !wrong);
    let count = if wrong || cleanup { 1 } else { 3 };
    for (cut, retry) in (0..count)
        .map(|cut| (cut, false))
        .chain(probe.then_some((0, true)))
    {
        let root = scratch("handover").canonicalize().unwrap();
        let lib = root.join("lib");
        let main = Place::of_player(&lib, "ann").name;
        let body = lib.join(CORPSE);
        let sample = root.join("sample");
        let log = root.join("operations");
        fs::create_dir_all(main.parent().unwrap()).unwrap();
        fs::write(&main, old).unwrap();
        fs::write(&sample, &image).unwrap();
        if let Some(initial) = before {
            fs::write(&body, initial).unwrap();
        }
        let mut steps = Recording::begin(&lib, kind, &main, &body);
        let program = |source: &Path, mode: &str, events: &Path| {
            let mut child = Command::new(env!("CARGO_BIN_EXE_prepare"));
            child.args([source, &root]).arg(mode).current_dir(&lib);
            fileops::record(&mut child, events);
            child.env("FILEOPS_LINKS", "1");
            child
        };
        let mut child = program(&sample, if retry { "retry" } else { "transfer" }, &log);
        if retry {
            fileops::Fault::Fails(clean_at.unwrap()).give(&mut child);
        }
        if update.is_some() {
            child.env("FILEOPS_REFUSE_PAIR", &body);
        }
        if cut > 0 {
            fileops::Fault::Dies(at + cut - 1).give(&mut child);
        }
        // The player folder is writable even if removing the body is
        // forbidden. The recorder forces the same refusal for privileged runs.
        let protected = wrong && cleanup;
        let mode = fs::metadata(&lib).unwrap().permissions();
        if protected {
            fs::set_permissions(&lib, fs::Permissions::from_mode(0o555)).unwrap();
        }
        let result = child.output();
        if protected {
            fs::set_permissions(&lib, mode).unwrap();
        }
        let reply = result.unwrap();
        let status = reply.status;
        assert!(
            status.success() || status.signal() == Some(libc::SIGKILL),
            "{status}: {}",
            String::from_utf8_lossy(&reply.stderr)
        );
        let events = fileops::read(&log);
        let mut replies = std::str::from_utf8(&reply.stdout)
            .unwrap()
            .lines()
            .map(|line| {
                let (reply, count) = line.split_once(' ').unwrap();
                (reply, count.parse::<usize>().unwrap())
            });
        let mut consumed = 0;
        if update.is_some() {
            let ("held", n) = replies.next().unwrap() else {
                panic!("no cleanup grant")
            };
            consumed = n;
            steps.read(&events[..consumed]);
            assert_eq!(steps.lines.last().unwrap()["action"], "Refusal");
            steps
                .lines
                .push(json!({"action": "Grant", "state": {"refused": "held"}}));
            if cleanup && !wrong {
                let ("release", n) = replies.next().unwrap() else {
                    panic!("no cleanup call")
                };
                assert!(n >= consumed);
                steps.after(&events[..n], consumed);
                assert_eq!(steps.lines.last().unwrap()["action"], "Grant");
                consumed = n;
                steps
                    .lines
                    .push(json!({"action": "Release", "state": {"refused": "none"}}));
            }
        }
        let start = steps.lines.len();
        steps.after(&events, consumed);
        if update.is_some() {
            let next = steps.lines.get(start).and_then(|v| v["action"].as_str());
            if wrong {
                assert_eq!(next, None);
            } else if cleanup {
                assert_eq!(
                    next,
                    Some(if retry { "Refusal" } else { "Clean" }),
                    "only cleanup may follow release"
                );
            } else {
                assert_eq!(next, Some("Propose"));
            }
        }
        // Every returned result follows the last file operation. In
        // particular a killed writer cannot have reported settlement.
        let (reported, retried) = if status.success() {
            let (outcome, n) = replies.next().unwrap();
            assert_eq!(n, events.len());
            assert_eq!(
                outcome,
                if wrong {
                    "denied"
                } else if retry {
                    "retried"
                } else {
                    "transferred"
                }
            );
            (outcome != "denied", outcome == "retried")
        } else {
            (false, false)
        };
        assert_eq!(replies.next(), None);
        let changed = update.is_some() && cut != 1 && !wrong && !cleanup;
        let published = update.is_some() || cut != 1;
        assert_eq!(steps.publish.is_some(), published);
        assert_eq!(steps.replace.is_some(), changed);
        let called = steps.lines.iter().filter(|v| v["action"] == "Refusal");
        let initial = if update.is_some() { 2 } else { 0 };
        assert_eq!(called.count(), initial + usize::from(retry));
        if retry {
            assert_eq!(steps.refused.unwrap(), clean_at.unwrap());
            assert!(steps.clean.unwrap() > clean_at.unwrap());
        } else if probe && cut == 0 {
            clean_at = Some(steps.clean.unwrap());
        }
        if cut == 0 {
            assert!(status.success(), "{status}");
            at = steps.replace.or(steps.publish).unwrap();
        } else {
            assert_eq!(status.signal(), Some(libc::SIGKILL));
            assert_eq!(events.last().unwrap()["op"], "kill");
            assert_eq!(events.len(), at + cut - 1);
            if cut == 1 {
                let from = if update.is_some() {
                    &steps.names.succeeding
                } else {
                    &steps.names.taking
                };
                assert_eq!(events.last().unwrap()["a"], from.to_str().unwrap());
                assert_eq!(
                    events.last().unwrap()["b"],
                    steps.names.target.to_str().unwrap()
                );
            }
        }
        if wrong {
            // The child returned only after checking the name rejection.
            assert_eq!(fs::read(&main).unwrap(), player);
            assert!(!steps.names.successor.try_exists().unwrap());
            if let Some((_, Some(next))) = update {
                let names = &steps.names;
                // Two plausible locations, even with just one correct pair.
                let legacy = body.with_extension("leaving");
                fs::write(&legacy, []).unwrap();
                refuses(&root, names);
                fs::remove_file(&legacy).unwrap();
                fs::rename(&names.leaving, &legacy).unwrap();
                fs::write(&names.leaving, []).unwrap();
                refuses(&root, names);
                fs::remove_file(&names.leaving).unwrap();
                fs::rename(&legacy, &names.leaving).unwrap();

                // A fresh copy of the exact old bytes is a different body.
                fs::write(&names.successor, next).unwrap();
                fs::hard_link(&names.successor, &names.succeeding).unwrap();
                fs::remove_file(&body).unwrap();
                fs::write(&body, before.unwrap()).unwrap();
                refuses(&root, names);
                fs::remove_file(&body).unwrap();
                let held = root.join("held");
                fs::rename(&names.owner, &held).unwrap();
                refuses(&root, names);
                fs::rename(&held, &names.owner).unwrap();
                fs::hard_link(&names.owner, &body).unwrap();
                fs::remove_file(&names.succeeding).unwrap();
                fs::remove_file(&names.successor).unwrap();
            }
            steps.interrupt();
        }
        if cut != 0 || wrong {
            assert!(ready(&lib).is_err());
            if kind == "empty" && cut == 2 && update.is_none() {
                // Both attempts at the launcher also fail, after the recipient
                // has been published. Neither file may be used for play.
                let refused = root.join("refused");
                let failed = program(&lib, "serve", &refused)
                    .env("FILEOPS_REFUSE_PAIR", &body)
                    .output()
                    .unwrap();
                assert_eq!(
                    failed.status.code(),
                    Some(1),
                    "the launcher must refuse an unsettled pickup"
                );
                let why = String::from_utf8_lossy(&failed.stderr);
                assert!(
                    why.contains("finishing an interrupted transfer between two files"),
                    "{why}"
                );
                let first = steps.lines.len();
                steps.read(&fileops::read(&refused));
                let actions = steps.lines[first..]
                    .iter()
                    .map(|v| v["action"].as_str().unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(actions, ["Confirm", "Owe", "Confirm", "Refusal", "Refusal"]);
                assert!(ready(&lib).is_err());
                assert_eq!(fs::read(&main).unwrap(), player);
                assert_eq!(fs::read(&body).unwrap(), before.unwrap());
                assert_eq!(fs::read(&steps.names.owed).unwrap(), player);
                assert!(steps.names.owner.try_exists().unwrap());
                steps.interrupt();
            }
            if kind == "empty" && cut == 1 && update.is_none() {
                fs::write(&steps.names.residual, [1]).unwrap();
                refuses(&root, &steps.names);
                fs::write(&steps.names.residual, []).unwrap();
            }
            if kind == "taking" && cut == 2 {
                let stray = lib.join("players.d/.deleting");
                fs::write(&stray, []).unwrap();
                refuses(&root, &steps.names);
                fs::remove_file(stray).unwrap();
            }
            let resumed = root.join("restart");
            let status = program(&lib, "serve", &resumed).status().unwrap();
            assert!(status.success(), "{status}");
            steps.read(&fileops::read(&resumed));
        }
        let check = || {
            ready(&lib).unwrap();
            let who = if !published {
                old
            } else if changed {
                update.unwrap().1.unwrap()
            } else {
                player
            };
            assert_eq!(fs::read(&main).unwrap(), who);
            let copy = if published { after } else { before };
            assert_eq!(body.try_exists().unwrap(), copy.is_some());
            if let Some(exact) = copy {
                assert_eq!(fs::read(&body).unwrap(), exact);
            }
            for private in steps.names.private() {
                assert!(!private.try_exists().unwrap(), "{}", private.display());
            }
        };
        check();
        steps.lines.push(json!({"action": "Finish", "state": {
            "mode": "open", "reported": reported, "published": published,
            "removed": published, "changed": changed, "ticket": false, "sealed": false,
        }}));
        if retried {
            // The writer retained one EIO since taking or releasing the
            // claim. Its report must agree with the recorded operations.
            steps.lines.last_mut().unwrap()["state"]["refused"] = json!("once");
        }
        steps.check(cut == 0 && !wrong);
        if retried {
            let mut missing = steps.lines.clone();
            let at = missing
                .iter()
                .rposition(|v| v["action"] == "Refusal")
                .unwrap();
            missing.remove(at);
            assert_eq!(missing[at]["action"], "Clean");
            assert_eq!(
                not_in_the_model("custody/Custody", &[], &missing),
                Some(missing.len())
            );
        }
        restart(&root);
        check();
        if wrong && cleanup {
            for stray in [steps.names.leaving.clone(), body.with_extension("leaving")] {
                fs::write(&stray, []).unwrap();
                refuses(&root, &steps.names);
                fs::remove_file(stray).unwrap();
                check();
            }
        }
        if cut == 0 && !wrong && !cleanup && !retry {
            let trial = cuts::Trial {
                kind,
                old,
                before,
                player,
                after,
                next: update.and_then(|(_, bytes)| bytes),
            };
            trial.sweep(&root, &events);
        }
        fs::remove_dir_all(root).unwrap();
    }
}

// A panic can ask for saves while a previous image is the only one
// recoverable. The panic writer never owns that image.
fn panic_leaves_the_copy_alone() {
    use conformance::{corpse::Ours, world::NOW};
    use game::last_corpse::{self, Corpses, NotKept};
    use game::world::live::Place as At;
    use server::files::Files;

    let root = scratch("panic-copy").canonicalize().unwrap();
    let lock = tw::runtime::DirLock::acquire(&root).unwrap();
    let dir = root.join("lib");
    fs::create_dir(&dir).unwrap();
    let mut files = Files::of(&dir);
    let mut ours = Ours::default();
    let first = ours.new_corpse(1, "Dan", "the first ring");
    let other = ours.new_corpse(1, "Sam", "the second ring");
    let At::Room(room) = ours.room(1) else {
        unreachable!()
    };
    last_corpse::keep(
        &mut ours.world,
        &mut files.of_players(NOW),
        None,
        first,
        Some(room),
    )
    .unwrap();
    let path = dir.join(CORPSE);
    let prior = fs::read(&path).unwrap();
    files.saves_beside();
    let mut panic = files.of_players(NOW);
    assert!(panic.corpse().is_err());
    let ring = ours.one("the first ring");
    ours.world.put(ring, At::Room(room)).unwrap();
    let _ = last_corpse::settle(&mut ours.world, &mut panic);
    assert_eq!(fs::read(&path).unwrap(), prior);
    assert!(matches!(
        last_corpse::keep(&mut ours.world, &mut panic, None, other, Some(room)),
        Err(NotKept::Disk(_))
    ));
    assert_eq!(fs::read(&path).unwrap(), prior);
    drop(lock);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn every_handoff_reopens_with_one_owner() {
    panic_leaves_the_copy_alone();
    let t = super::transfers();
    let ring = t.ring.as_slice();
    observe("death", &t.has, None, &t.bare, Some(ring), None);
    observe(
        "taking",
        &t.bare,
        Some(&t.full),
        &t.has,
        Some(&t.rest),
        None,
    );
    for update in [
        None,
        Some(("Ann", Some(&t.paid[..]))),
        Some(("Ben", Some(&t.paid[..]))),
        Some(("Ann", None)),
        Some(("Ben", None)),
    ] {
        observe("empty", &t.bare, Some(ring), &t.has, None, update);
    }
}
