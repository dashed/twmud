//! `tw sandbox --from` end to end, with a script standing in for the C++ server.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::SystemTime;

/// Changes its game data the way play would, using only shell builtins so that it
/// also runs confined, then shuts down.
const FAKE_SERVER: &str = r#"#!/bin/sh
while [ $# -gt 0 ]; do
  case "$1" in -d) lib="$2"; shift;; esac
  shift
done
echo "changed in the sandbox" > "$lib/players.d/b/bob"
echo "new" > "$lib/players.d/n/newbie"
echo "LOG: Entering game loop."
exit 0
"#;

/// Run 1 reports a memory error the way ASan does, then aborts; run 2 shuts down.
const FAULTY_SERVER: &str = r#"#!/bin/sh
while [ $# -gt 0 ]; do
  case "$1" in -d) lib="$2"; shift;; esac
  shift
done
echo "LOG: Entering game loop."
if [ ! -e "$lib/crashed-once" ]; then
  echo once > "$lib/crashed-once"
  printf '==%s==ERROR: AddressSanitizer: heap-use-after-free on address 0x1\nSUMMARY: AddressSanitizer: heap-use-after-free\n' $$ \
    > "$lib/../logs/sanitizer/report.$$"
  kill -ABRT $$
fi
exit 0
"#;

struct Setup {
    tmp: PathBuf,
}

impl Setup {
    fn new(name: &str) -> Setup {
        let tmp = std::env::temp_dir().join(format!("tw-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        // `tw` finds the repository by its src/Makefile and lib/.
        let write = |path: &str, text: &str| {
            let path = tmp.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("repo/src/Makefile", "");
        write("repo/lib/players.d/a/alice", "from the repository");
        // A runtime directory that a stopped `tw serve` left: lock file, saves, a
        // half-written save and logs. The stand-in saves are not complete saves.
        write("source/tw.lock", "tw 999999\nserver 999998\n");
        write(
            "source/lib/players.d/b/bob",
            "bob as saved by the real server",
        );
        write("source/lib/players.d/b/bob.tmp", "half-written");
        write("source/lib/players.d/n/.keep", "");
        write("source/logs/server.log", "old log\n");
        for (name, script) in [
            ("fake-server", FAKE_SERVER),
            ("faulty-server", FAULTY_SERVER),
        ] {
            write(name, script);
            fs::set_permissions(tmp.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        }
        Setup { tmp }
    }

    fn sandbox(&self, port: &str) -> Output {
        self.sandbox_in(port, &self.tmp.join("sb"), &["--from", "../source"])
    }

    /// `tw sandbox --dir DIR` with `more` arguments, run from the repository.
    fn sandbox_in(&self, port: &str, dir: &Path, more: &[&str]) -> Output {
        self.sandbox_with("fake-server", port, dir, more)
    }

    fn sandbox_with(&self, server: &str, port: &str, dir: &Path, more: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tw"))
            .args(["sandbox", "--port", port, "--dir"])
            .arg(dir)
            .args(more)
            .current_dir(self.tmp.join("repo"))
            .env("TW_SERVER", self.tmp.join(server))
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.tmp);
    }
}

/// Every entry under `dir`: contents (files) and modification time.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (Option<Vec<u8>>, SystemTime)> {
    let mut all = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for entry in fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            let contents = meta.is_file().then(|| fs::read(&path).unwrap());
            if meta.is_dir() {
                todo.push(path.clone());
            }
            all.insert(path, (contents, meta.modified().unwrap()));
        }
    }
    all
}

#[test]
fn copies_from_another_runtime_dir_and_leaves_it_untouched() {
    let setup = Setup::new("sandbox-from");
    let source = setup.tmp.join("source");
    let before = snapshot(&source);

    let out = setup.sandbox("6392");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");

    let lib = setup.tmp.join("sb/lib/players.d");
    assert_eq!(
        fs::read_to_string(lib.join("b/bob")).unwrap(),
        "changed in the sandbox\n"
    );
    assert!(lib.join("n/newbie").exists());
    // Save recovery deletes nothing unless a readable save exists, and says so.
    assert!(!lib.join("b/bob.tmp").exists());
    assert_eq!(
        fs::read_to_string(setup.tmp.join("sb/character-backups/bob.1")).unwrap(),
        "half-written"
    );
    assert!(
        stderr.contains("WARNING: players.d/b/bob has no readable save"),
        "{stderr}"
    );
    assert!(setup.tmp.join("sb/logs/report.txt").exists(), "{stderr}");
    assert!(snapshot(&source) == before, "the source changed");
}

#[test]
fn refuses_a_source_whose_server_is_running() {
    let setup = Setup::new("sandbox-busy");
    let lock = setup.tmp.join("source/tw.lock");
    // Holds the lock as a running `tw serve` (or its orphaned server) would.
    let mut holder = Command::new("perl")
        .arg("-e")
        .arg(
            r#"use Fcntl qw(:flock); open(my $f, "<", $ARGV[0]) or die;
               flock($f, LOCK_EX) or die; $| = 1; print "locked\n"; sleep 30"#,
        )
        .arg(&lock)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(holder.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line, "locked\n");
    let before = snapshot(&setup.tmp.join("source"));

    let out = setup.sandbox("6394");
    let _ = holder.kill();
    let _ = holder.wait();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(stderr.contains("is in use"), "{stderr}");
    assert!(stderr.contains("Stop that server first"), "{stderr}");
    assert!(
        !setup.tmp.join("sb").exists(),
        "refused before creating anything"
    );
    assert!(snapshot(&setup.tmp.join("source")) == before);
}

#[test]
fn never_replaces_the_characters_of_tw_serve() {
    let setup = Setup::new("sandbox-guard");
    // The repository's run/, even one that looks like an old sandbox.
    let run = setup.tmp.join("repo/run");
    fs::create_dir_all(run.join("lib/players.d/b")).unwrap();
    fs::create_dir_all(run.join("logs/sanitizer")).unwrap();
    fs::write(run.join("lib/players.d/b/bob"), "a character").unwrap();
    // And any other directory that `tw serve` made.
    let other = setup.tmp.join("source");
    let before = (snapshot(&run), snapshot(&other));

    for (dir, why) in [
        (&run, "where `tw serve` keeps the characters"),
        (&run.join("lib"), "where `tw serve` keeps the characters"),
        (&other, "did not make"),
    ] {
        for keep in [&[][..], &["--keep"][..]] {
            let out = setup.sandbox_in("6396", dir, keep);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success(), "{stderr}");
            assert!(stderr.contains(why), "{stderr}");
        }
    }
    assert!(
        (snapshot(&run), snapshot(&other)) == before,
        "nothing changed"
    );
}

#[test]
fn fails_after_a_memory_error_or_a_crash() {
    let setup = Setup::new("sandbox-faulty");
    let out = setup.sandbox_with("faulty-server", "6390", &setup.tmp.join("sb"), &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("server crashed"), "{stderr}");
    assert!(
        stderr.contains("exit status 1: 1 memory error report(s) and 1 crash(es)"),
        "{stderr}"
    );
    let report = fs::read_to_string(setup.tmp.join("sb/logs/report.txt")).unwrap();
    assert!(report.contains("heap-use-after-free"), "{report}");
}
