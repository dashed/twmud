//! Stop either process on both sides of every transfer name change.
//! The cuts come from a completed writer and two actual launcher repairs.
//! A destination is new exactly when the corresponding rename took place.

use std::collections::BTreeSet;

use super::*;

pub(super) struct Trial<'a> {
    pub(super) kind: &'a str,
    pub(super) old: &'a [u8],
    pub(super) before: Option<&'a [u8]>,
    pub(super) player: &'a [u8],
    pub(super) after: Option<&'a [u8]>,
    pub(super) next: Option<&'a [u8]>,
}

fn reached(names: &Names, event: &Value) -> Option<&'static str> {
    if event["ok"] != true {
        return None;
    }
    let op = match event["op"].as_str().unwrap() {
        "unlinkat" => "unlink",
        other => other,
    };
    let a = Path::new(event["a"].as_str().unwrap());
    let b = Path::new(event["b"].as_str().unwrap());
    if a == names.temporary && matches!(op, "create" | "fsync") {
        return Some("Copy");
    }
    names.event(op, a, b)
}

/// Kill before a write to a directory, or at the very next call, before
/// the directory can be flushed. Also exercise the private image flush.
fn positions(names: &Names, events: &[Value]) -> BTreeSet<usize> {
    let mut at = BTreeSet::new();
    for (n, event) in events.iter().enumerate() {
        if reached(names, event).is_some() {
            at.insert(n + 1);
            if n + 1 < events.len() {
                at.insert(n + 2);
            }
        }
    }
    assert!(!at.is_empty());
    at
}

fn invoke(
    root: &Path,
    mode: &str,
    refuse: bool,
    intervention: Option<(&[Value], usize)>,
) -> Vec<Value> {
    let lib = root.join("lib");
    let from = if mode == "transfer" {
        root.join("sample")
    } else {
        lib.clone()
    };
    let log = root.join(mode);
    let mut child = Command::new(env!("CARGO_BIN_EXE_prepare"));
    child
        .args([from.as_path(), root])
        .arg(mode)
        .current_dir(&lib);
    child.env("FILEOPS_LINKS", "1");
    fileops::record(&mut child, &log);
    if refuse {
        child.env("FILEOPS_REFUSE_PAIR", lib.join(CORPSE));
    }
    if let Some((_, at)) = intervention {
        fileops::Fault::Dies(at).give(&mut child);
    }
    let reply = child.output().unwrap();
    let events = fileops::read(&log);
    if let Some((expected, at)) = intervention {
        assert_eq!(reply.status.signal(), Some(libc::SIGKILL), "{mode} {at}");
        assert_eq!(events.len(), at);
        assert_eq!(events[..at - 1], expected[..at - 1]);
        let killed = events.last().unwrap();
        assert_eq!(killed["op"], "kill");
        for key in ["n", "a", "b"] {
            assert_eq!(killed[key], expected[at - 1][key], "{mode} {at}");
        }
    } else {
        assert!(
            reply.status.success(),
            "{mode}: {}",
            String::from_utf8_lossy(&reply.stderr)
        );
    }
    events
}

impl Trial<'_> {
    /// Reuse the observed success, including its inputs and exact paths.
    pub(super) fn sweep(&self, root: &Path, writer: &[Value]) {
        let lib = root.join("lib");
        let main = Place::of_player(&lib, "ann").name;
        let body = lib.join(CORPSE);
        let names = Names::new(&lib, self.kind, &main, &body);
        let update = self.next.map(|next| ("Ann", Some(next)));
        let image = serde_json::to_vec(&(self.player, self.before, self.after, update)).unwrap();
        let reset = || {
            if root.try_exists().unwrap() {
                fs::remove_dir_all(root).unwrap();
            }
            fs::create_dir_all(main.parent().unwrap()).unwrap();
            fs::write(&main, self.old).unwrap();
            fs::write(root.join("sample"), &image).unwrap();
            if let Some(before) = self.before {
                fs::write(&body, before).unwrap();
            }
        };
        let find = |name| {
            writer
                .iter()
                .position(|op| reached(&names, op) == Some(name))
                .unwrap()
                + 1
        };
        let first = find("Prepare");
        let publish = find("Publish");
        let replace = self.next.map(|_| find("Replace"));
        let decide = replace.unwrap_or(publish);
        assert!(first < publish && publish <= decide && decide < find("Seal"));
        let flushes = writer
            .iter()
            .filter(|v| v["op"] == "fsync" && reached(&names, v) == Some("Copy"));
        assert_eq!(flushes.count(), if self.next.is_some() { 3 } else { 2 });
        // Inspect both public files before repair as well. A new copy
        // protects the old one until the donor is updated, and the gate
        // must stay closed while both names can give out the same thing.
        let interrupted = |events: &[Value], more: &[Value]| {
            let did = |name| {
                events
                    .iter()
                    .chain(more)
                    .any(|event| reached(&names, event) == Some(name))
            };
            let closed = did("Prepare") && !(did("Retire") || did("Abandon"));
            let receipts = [&names.active, &names.owed, &names.sealed];
            let seen = receipts.iter().filter(|p| p.try_exists().unwrap()).count();
            assert_eq!(seen, usize::from(closed));
            if closed {
                assert!(ready(&lib).is_err());
            }
            // With no receipt, do not call ready() until the restart.
            // That check itself would sync the receipt directory.
            let received = did("Publish");
            let given = did("Clean");
            assert!(!given || received);
            assert!(received == given || closed);
            let (changed, copied) = if self.kind == "death" {
                (given, received)
            } else {
                (received, given)
            };
            let target = if did("Replace") {
                assert!(changed);
                self.next.unwrap()
            } else if changed {
                self.player
            } else {
                self.old
            };
            assert_eq!(fs::read(&main).unwrap(), target);
            let copy = if copied { self.after } else { self.before };
            assert_eq!(body.try_exists().unwrap(), copy.is_some());
            if let Some(expected) = copy {
                assert_eq!(fs::read(&body).unwrap(), expected);
            }
        };
        let reopen = |at| {
            let bytes = if at <= publish {
                self.old
            } else if replace.is_some_and(|n| n < at) {
                self.next.unwrap()
            } else {
                self.player
            };
            let copy = if at <= publish {
                self.before
            } else {
                self.after
            };
            for _ in 0..2 {
                let _lock = tw::runtime::DirLock::acquire(root).unwrap();
                let _ = tw::runtime::recover_saves(root).unwrap();
                ready(&lib).unwrap();
                assert_eq!(fs::read(&main).unwrap(), bytes, "writer cut {at}");
                assert_eq!(body.try_exists().unwrap(), copy.is_some());
                if let Some(expected) = copy {
                    assert_eq!(fs::read(&body).unwrap(), expected);
                }
                for path in names.private() {
                    if path == names.temporary && at <= first {
                        continue;
                    }
                    assert!(
                        !path.try_exists().unwrap(),
                        "writer cut {at}: {}",
                        path.display()
                    );
                }
            }
            // No receipt yet. An orphan private image cannot win and
            // must not prevent the next ordinary transfer.
            if names.temporary.try_exists().unwrap() {
                assert!(at <= first);
                fs::remove_file(root.join("transfer")).unwrap();
                invoke(root, "transfer", self.next.is_some(), None);
                assert!(!names.temporary.try_exists().unwrap());
                assert_eq!(fs::read(&main).unwrap(), self.next.unwrap_or(self.player));
            }
        };
        let mut sides = Vec::new();
        let cuts = positions(&names, writer);
        let mut restarts = 0;
        for &at in &cuts {
            reset();
            let killed = invoke(root, "transfer", self.next.is_some(), Some((writer, at)));
            interrupted(&killed, &[]);
            // Recover on either side of the recipient rename. A later
            // save can also stop either side of its own public rename.
            if at != decide && at != decide + 1 {
                reopen(at);
                continue;
            }
            sides.push(at);
            let launcher = invoke(root, "serve", false, None);
            reopen(at);
            let illustrate = self.kind == "empty" && self.next.is_none();
            let mut last_unlink = 0;
            for again in positions(&names, &launcher) {
                restarts += 1;
                reset();
                invoke(root, "transfer", self.next.is_some(), Some((writer, at)));
                let second = invoke(root, "serve", false, Some((&launcher, again)));
                interrupted(&killed, &second);
                if illustrate && again > 1 {
                    let prior = &second[again - 2];
                    if matches!(reached(&names, prior), Some("Abandon" | "Retire")) {
                        last_unlink += 1;
                        fs::remove_file(root.join("serve")).unwrap();
                        let third = invoke(root, "serve", false, None);
                        confirmed(root, &killed, &second, &third, at > publish);
                    }
                }
                reopen(at);
            }
            if illustrate {
                assert_eq!(last_unlink, 1);
            }
        }
        assert_eq!(sides, [decide, decide + 1]);
        println!(
            "{}{} stopped the writer at {} calls and the launcher at {restarts}",
            self.kind,
            if self.next.is_some() {
                " with a later save"
            } else {
                ""
            },
            cuts.len()
        );
    }
}

/// A fresh launcher must sync the directory even if the previous
/// process already unlinked the last receipt. Capture that actual sync.
fn confirmed(root: &Path, writer: &[Value], launcher: &[Value], next: &[Value], moved: bool) {
    let lib = root.join("lib");
    let main = Place::of_player(&lib, "ann").name;
    let body = lib.join(CORPSE);
    let mut observed = Recording {
        kind: "empty",
        names: Names::new(&lib, "empty", &main, &body),
        lines: vec![
            json!({"state": {"mode": "open", "kind": "empty"}}),
            json!({"action": "Begin", "state": {"mode": "writing"}}),
        ],
        folder: None,
        publish: None,
        replace: None,
        synced: false,
    };
    observed.read(writer);
    observed.read(launcher);
    assert_eq!(observed.folder.as_deref(), observed.names.active.parent());
    let line = observed.lines.len() - 2;
    let last = if moved { "Retire" } else { "Abandon" };
    assert_eq!(observed.lines[line]["action"], last);
    assert_eq!(observed.lines[line + 1]["action"], "Interrupt");
    observed.read(next);
    assert_eq!(observed.folder, None);
    assert_eq!(observed.lines.len(), line + 3);
    assert_eq!(observed.lines[line + 2]["action"], "Confirm");
    observed.lines.push(json!({"action": "Finish", "state": {
        "mode": "open", "ticket": false, "reported": false,
        "published": moved, "removed": moved,
    }}));
    observed.check(false);
    // Without the receipt removal, Confirm is premature. Without the
    // restart's confirmation, Finish is premature.
    for (missing, rejected, action) in [(line, line + 1, "Confirm"), (line + 2, line + 2, "Finish")]
    {
        let mut bad = observed.lines.clone();
        bad.remove(missing);
        assert_eq!(bad[rejected]["action"], action);
        // Trace line numbers start at one, after removing the missing step.
        assert_eq!(
            not_in_the_model("custody/Custody", &[], &bad),
            Some(rejected + 1),
            "{last} before {action}"
        );
    }
}
