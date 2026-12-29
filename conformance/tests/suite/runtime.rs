//! `tw` can be killed at any moment while it prepares its runtime directory. These tests
//! kill it before every single file operation, and start it again.
//!
//! The rule for the copy is the module documentation of runner/src/runtime.rs: "an
//! interrupted copy is never taken for a finished one: `DIR/lib` either does not exist or is
//! whole". The rule for saves is at the top of spec/save.spock.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use crate::{reaches, side_by_side};
use conformance::playable::{character, named};
use conformance::save::Save;
use conformance::{fileops, scratch};
use ephyra::prelude::*;
use ephyra::{BoxGen, Source, check_shrinker};

/// What a directory tree holds, by relative path: `None` for a directory.
type Tree = BTreeMap<String, Option<Vec<u8>>>;

fn write(root: &Path, tree: &Tree) {
    fs::create_dir_all(root).unwrap();
    for (path, contents) in tree {
        let path = root.join(path);
        match contents {
            None => fs::create_dir_all(path).unwrap(),
            Some(bytes) => {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
        }
    }
}

fn read(root: &Path) -> Tree {
    fn walk(root: &Path, dir: &Path, tree: &mut Tree) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned();
            if path.is_dir() {
                tree.insert(name, None);
                walk(root, &path, tree);
            } else {
                tree.insert(name, Some(fs::read(&path).unwrap()));
            }
        }
    }
    let mut tree = Tree::new();
    walk(root, root, &mut tree);
    tree
}

/// The parts of `source` that a server needs, from the comments on `skip` in runtime.rs.
fn wanted(source: &Tree) -> Tree {
    source
        .iter()
        .filter(|(path, _)| {
            let top = path.split('/').next().unwrap();
            top != "z"
                && *path != "tinyworld.zip"
                && path
                    .split('/')
                    .all(|p| p != "CVS" && p != "gmon.out" && !p.starts_with("vgcore."))
        })
        .map(|(path, contents)| (path.clone(), contents.clone()))
        .collect()
}

/// Folders that `tw` adds, because the server does not make them.
fn with_folders(mut tree: Tree) -> Tree {
    tree.insert("panic.d".into(), None);
    for dir in ["players.d", "gods.d"] {
        tree.insert(dir.into(), None);
        for letter in 'a'..='z' {
            tree.insert(format!("{dir}/{letter}"), None);
        }
    }
    tree
}

fn prepare(source: &Path, dir: &Path, mode: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_prepare"));
    command.args([source, dir]).arg(mode);
    command
}

fn start(source: &Path, dir: &Path, mode: &str) {
    let output = prepare(source, dir, mode).output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
}

const FILES: [&str; 12] = [
    "tinyworld.wld",
    "tinyworld.zip",
    "text/motd",
    "text/help/a",
    "players.d/z/zed",
    "players.d/a/amy",
    "z/junk",
    "CVS/Root",
    "text/CVS/Entries",
    "gmon.out",
    "vgcore.12",
    "empty",
];

fn trees() -> BoxGen<Tree> {
    (|g: &mut Source| {
        let mut tree = Tree::new();
        for path in FILES {
            if g.bool() {
                let len = g.int(0usize..=3);
                tree.insert(
                    path.to_owned(),
                    Some((0..len).map(|_| g.int(0u8..=255)).collect()),
                );
            }
        }
        // The parents, so that a tree compares equal to what is on the disk.
        for path in tree.keys().cloned().collect::<Vec<_>>() {
            let mut parent = Path::new(&path).parent();
            while let Some(p) = parent.filter(|p| !p.as_os_str().is_empty()) {
                tree.insert(p.to_str().unwrap().to_owned(), None);
                parent = p.parent();
            }
        }
        tree
    })
    .with_shrink(shrink_tree)
    .boxed()
}

#[ephyra::shrinker]
fn shrink_tree(tree: &Tree) -> Vec<Tree> {
    let is_leaf = |path: &str| {
        !tree
            .keys()
            .any(|other| other.starts_with(&format!("{path}/")))
    };
    tree.keys()
        .filter(|path| is_leaf(path))
        .map(|path| {
            let mut fewer = tree.clone();
            fewer.remove(path);
            fewer
        })
        .collect()
}

fn has_parents(tree: &Tree) -> bool {
    tree.keys().all(|path| match path.rsplit_once('/') {
        Some((parent, _)) => tree.get(parent) == Some(&None),
        None => true,
    })
}

#[test]
fn generator_and_shrinker_hold() {
    let size = |tree: &Tree| tree.len() as u64;
    check_shrinker(
        &Config::default().tests(1_000).name("tree_shrinker"),
        trees(),
        has_parents,
        size,
    )
    .assert_passed();
}

/// Kill `mode` before each of its operations in turn, starting from `before`, and hand the
/// directory it leaves to `check`. Of the 26 folders for letters in players.d and in gods.d,
/// which are made and deleted one after the other, it only stops at three.
fn kill_everywhere(
    source: &Path,
    before: Option<&Tree>,
    mode: &str,
    check: impl Fn(&Path, usize) + Sync,
) {
    let root = scratch("kill");
    let run = |n: usize| {
        let dir = root.join(n.to_string());
        if let Some(tree) = before {
            write(&dir, tree);
        }
        let log = root.join(format!("{n}.log"));
        let mut command = prepare(source, &dir, mode);
        fileops::record(&mut command, &log);
        if n > 0 {
            command.env("FILEOPS_KILL", n.to_string());
        }
        (command.status().unwrap(), dir, fileops::read(&log))
    };
    let (status, _, log) = run(0);
    assert!(status.success());
    let operations = log.len();
    // It makes the folders for 26 letters twice, so fewer means that some were not seen.
    assert!(operations > 52, "only {operations} operations");
    let stops: Vec<usize> = (1..=operations)
        .filter(|n| {
            let path = Path::new(log[n - 1]["a"].as_str().unwrap());
            let name = path.file_name().unwrap().to_str().unwrap();
            name.len() > 1 || "anz".contains(name)
        })
        .collect();
    assert!(stops.len() <= operations - 46 && stops.len() > 6);
    let next = AtomicUsize::new(0);
    let worker = || {
        while let Some(&n) = stops.get(next.fetch_add(1, Ordering::Relaxed)) {
            let (status, dir, _) = run(n);
            let killed = status.signal() == Some(libc::SIGKILL);
            assert!(killed, "not killed at operation {n} of {operations}");
            check(&dir, n);
        }
    };
    side_by_side((0..WORKERS).map(|_| Box::new(worker) as _).collect());
    fs::remove_dir_all(root).unwrap();
}

const WORKERS: usize = 4;

/// The first `tw serve` copies the game data. Killed anywhere, the next one completes it.
#[test]
fn a_killed_first_copy_is_redone() {
    reaches(&[], 4, trees(), |tree: Tree| {
        let source = scratch("source");
        write(&source, &tree);
        let whole = with_folders(wanted(&tree));
        kill_everywhere(&source, None, "serve", |dir, n| {
            start(&source, dir, "serve");
            assert_eq!(read(&dir.join("lib")), whole, "after a kill at {n}");
            assert!(!dir.join("lib.partial").exists());
        });
        fs::remove_dir_all(source).unwrap();
    });
}

/// `tw sandbox` replaces the copy each time. Killed anywhere, the next start ends with whole
/// game data, whether it replaces the copy again or keeps what it finds.
#[test]
fn a_killed_reset_never_leaves_part_of_the_data() {
    reaches(&[], 4, trees(), |tree: Tree| {
        let source = scratch("source");
        write(&source, &tree);
        let whole = with_folders(wanted(&tree));
        // What the last run left: a character that the source does not have.
        let mut before = Tree::from([("tw-sandbox".to_owned(), Some(Vec::new()))]);
        let mut played = whole.clone();
        played.insert("players.d/n/newbie".into(), Some(b"new".to_vec()));
        before.extend(played.iter().map(|(p, c)| (format!("lib/{p}"), c.clone())));
        for next in ["reset", "sandbox"] {
            kill_everywhere(&source, Some(&before), "reset", |dir, n| {
                start(&source, dir, next);
                let lib = read(&dir.join("lib"));
                let kept = next == "sandbox" && lib == played;
                assert!(lib == whole || kept, "{next} after a kill at {n}: {lib:?}");
            });
        }
        fs::remove_dir_all(source).unwrap();
    });
}

/// What one of a character's files can be. All readable ones differ.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kept {
    Absent,
    Torn,
    Readable,
    /// Only the save itself: cut off inside its items, which step 4 of recovery mends.
    Cut,
}
use Kept::{Absent, Cut, Readable, Torn};

/// A character's files when `tw` starts.
#[derive(Clone, Copy, Debug)]
struct Files {
    live: Kept,
    tmp: Kept,
    bak: Kept,
    crash: Kept,
    /// Whether the crash save is newer than the others.
    crash_is_newer: bool,
    /// Whether gods.d has a readable copy. Only beside a save that is cut off.
    god: bool,
}

impl Files {
    fn all() -> Vec<Files> {
        let mut all = Vec::new();
        for n in 0..4 * 3usize.pow(3) {
            let copy = |place: u32| [Absent, Torn, Readable][n / 4 / 3usize.pow(place - 1) % 3];
            let live = [Absent, Torn, Readable, Cut][n % 4];
            for (crash_is_newer, god) in [(false, false), (true, false), (false, true)] {
                if god && live != Cut {
                    continue;
                }
                all.push(Files {
                    live,
                    tmp: copy(1),
                    bak: copy(2),
                    crash: copy(3),
                    crash_is_newer,
                    god,
                });
            }
        }
        all
    }

    /// The file whose contents the character must have afterwards, from the rule at the top
    /// of spec/save.spock: the save itself, or else the new one, or else the old one; and
    /// then the crash save, if the character exists and has nothing newer.
    fn winner(self) -> Option<&'static str> {
        let found = [(self.live, "live"), (self.tmp, "tmp"), (self.bak, "bak")]
            .into_iter()
            .find(|(copy, _)| *copy == Readable)
            .map(|(_, name)| name);
        let exists = found.is_some() || self.live != Absent;
        if self.crash == Readable && exists && (found.is_none() || self.crash_is_newer) {
            return Some("crash");
        }
        found.or((self.live != Absent).then_some("live"))
    }

    /// Whether the save that is left is the one that step 4 mends: cut off, with no
    /// readable copy anywhere.
    fn mended(self) -> bool {
        self.winner() == Some("live") && self.live == Cut && !self.god
    }
}

const NAME: &str = "proprecover";
const PLACES: [(&str, &str); 4] = [
    ("live", "players.d/p/proprecover"),
    ("tmp", "players.d/p/proprecover.tmp"),
    ("bak", "players.d/p/proprecover.bak"),
    ("crash", "panic.d/proprecover"),
];

#[test]
fn a_killed_recovery_without_a_temporary_save_finishes() {
    recover_after_each_kill(Absent, 518);
}

#[test]
fn a_killed_recovery_with_a_torn_temporary_save_finishes() {
    recover_after_each_kill(Torn, 631);
}

#[test]
fn a_killed_recovery_with_a_readable_temporary_save_finishes() {
    recover_after_each_kill(Readable, 804);
}

/// Partition by the temporary save. For each of the 81 combinations of the other files,
/// kill the real program at every operation in turn, then let it start again. Even a
/// missing flush must be noticed, so count the interruptions as well as the survivors.
fn recover_after_each_kill(temporary: Kept, expected: usize) {
    let save = |which: usize| {
        let mut save = named(character(&mut Source::new(7, 30)), NAME);
        save.logon -= which as i32;
        save.encode()
    };
    let readable: Vec<Vec<u8>> = (0..PLACES.len()).map(save).collect();
    // The save cut 20 bytes into its last item, and what step 4 makes of it: the items
    // before, and no aliases. 20 bytes do not say which item it was.
    let whole = Save::decode(&readable[0]).unwrap();
    assert!(!whole.objects.is_empty() && !whole.aliases.is_empty());
    let mended = Save {
        objects: whole.objects[..whole.objects.len() - 1].to_vec(),
        aliases: Vec::new(),
        ..whole.clone()
    }
    .encode();
    let cut = readable[0][..mended.len() - 1 + 20].to_vec();
    let god = save(9);
    let bytes = |which: usize, copy: Kept| match copy {
        Absent => None,
        Torn => Some(readable[which][..100 + which].to_vec()),
        Readable => Some(readable[which].clone()),
        Cut => Some(cut.clone()),
    };
    let root = scratch("recover");
    let states: Vec<_> = Files::all()
        .into_iter()
        .filter(|files| files.tmp == temporary)
        .collect();
    assert_eq!(states.len(), 81);
    let (next, kills) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let check = |files: Files, dir: &Path, n: usize| {
        let copies = [files.live, files.tmp, files.bak, files.crash];
        let lib = dir.join("lib");
        for (which, (_, place)) in PLACES.iter().enumerate() {
            let path = lib.join(place);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            if let Some(bytes) = bytes(which, copies[which]) {
                fs::write(&path, bytes).unwrap();
                let newest = files.crash_is_newer == (which == 3);
                let age = Duration::from_secs(if newest { 60 } else { 600 });
                let file = File::options().write(true).open(&path).unwrap();
                file.set_modified(SystemTime::now() - age).unwrap();
            }
        }
        if files.god {
            fs::create_dir_all(lib.join("gods.d/p")).unwrap();
            fs::write(lib.join("gods.d/p").join(NAME), &god).unwrap();
        }
        fs::write(lib.join("other"), "something else").unwrap();
        // The recorder looks for the character from the current directory.
        let mut command = prepare(&lib, dir, "serve");
        command.current_dir(&lib);
        fileops::record(&mut command, &dir.join("log"));
        command.env("FILEOPS_WATCH", format!("p/{NAME}"));
        command.env("FILEOPS_KILL", n.to_string());
        let status = command.status().unwrap();
        let killed = status.signal() == Some(libc::SIGKILL);
        assert!(killed || status.success(), "{files:?}, step {n}: {status}");
        start(&lib, dir, "serve");

        let what = format!("{files:?}, killed at {n}");
        let after = read(&lib);
        let winner = files.winner().map(|name| {
            let which = PLACES.iter().position(|(n, _)| *n == name).unwrap();
            bytes(which, copies[which]).unwrap()
        });
        let winner = if files.mended() {
            Some(mended.clone())
        } else {
            winner
        };
        for (name, place) in PLACES {
            let expected = if name == "live" { winner.clone() } else { None };
            let found = after.get(place).cloned().flatten();
            assert!(found == expected, "{name} is wrong: {what}");
        }
        assert!(
            !after.contains_key(&format!("players.d/p/{NAME}.mended")),
            "{what}"
        );
        let god_copy = after.get(&format!("gods.d/p/{NAME}")).cloned().flatten();
        assert!(
            god_copy == files.god.then(|| god.clone()),
            "gods.d is wrong: {what}"
        );
        assert_eq!(after["other"].as_deref(), Some(&b"something else"[..]));
        let backups = dir.join("character-backups");
        let kept = if backups.exists() {
            read(&backups)
        } else {
            Tree::new()
        };
        for (which, copy) in copies.into_iter().enumerate() {
            let is_it = |found: &Option<Vec<u8>>| found.as_ref() == Some(&readable[which]);
            let safe = after.values().chain(kept.values()).any(is_it);
            assert!(
                copy != Readable || safe,
                "{} is lost: {what}",
                PLACES[which].0
            );
        }
        // The file that was cut off is kept too, and so is a copy of the god's.
        let somewhere = |bytes: &Vec<u8>| {
            after
                .values()
                .chain(kept.values())
                .any(|f| f.as_ref() == Some(bytes))
        };
        assert!(
            files.live != Cut || somewhere(&cut),
            "the cut save is lost: {what}"
        );
        // When the save is left cut off beside it. A login of the god copied that over it once.
        let god_kept = kept.values().any(|f| f.as_ref() == Some(&god));
        let left_cut = files.god && files.winner() == Some("live");
        assert!(!left_cut || god_kept, "no copy of the god's: {what}");
        killed
    };
    let worker = || {
        let dir = root.join(format!("{:?}", std::thread::current().id()));
        while let Some(files) = states.get(next.fetch_add(1, Ordering::Relaxed)) {
            for n in 1.. {
                let killed = check(*files, &dir, n);
                for folder in [
                    "lib/players.d/p",
                    "lib/gods.d/p",
                    "lib/panic.d",
                    "character-backups",
                ] {
                    let _ = fs::remove_dir_all(dir.join(folder));
                }
                if !killed {
                    break;
                }
                kills.fetch_add(1, Ordering::Relaxed);
            }
        }
    };
    side_by_side((0..WORKERS).map(|_| Box::new(worker) as _).collect());
    fs::remove_dir_all(root).unwrap();
    let kills = kills.into_inner();
    println!("{} states, {kills} kills", states.len());
    assert_eq!(kills, expected, "{temporary:?} temporary save");
}
