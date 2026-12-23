//! Builds the server for the tests: `src/` with the patches in `compat/`, applied by git
//! rather than by `tw`, so that these tests do not rest on the code they check.
//!
//! Builds are kept in `target/conformance/`, one for each set of sources and flags.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use tw::compile::{Toolchain, Variant, build_dir};
use tw::rules::Rules;

use crate::repo;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Build {
    Normal,
    /// With AddressSanitizer and UndefinedBehaviorSanitizer.
    Sanitize,
    /// Only the patches before 0014, which changed the order in which a save replaces the
    /// last one, and one that it needs to start.
    OldSaveOrder,
    /// The server that players run, built by `tw` itself.
    Players,
    /// The one that `compare` compares with [`Build::Normal`]: the program that COMPARE_CANDIDATE
    /// names, in the directory with the sources that it was built from, or else the same build.
    Candidate,
}

/// The files in `dir` with one of these extensions or names, in order.
fn list(dir: &Path, wanted: &[&str]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            let is = |part: Option<&std::ffi::OsStr>| {
                part.is_some_and(|p| wanted.iter().any(|w| p == *w))
            };
            is(path.extension()) || is(path.file_name())
        })
        .collect();
    files.sort();
    files
}

fn run(command: &mut Command) -> String {
    let output = command
        .output()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    assert!(
        output.status.success(),
        "{command:?} failed\n{text}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    text
}

/// On macOS, `tw` links this library into the server that players run. It does nothing until
/// `tw` asks.
const TIME_TRAVEL: &str = "libtwtime.dylib";

/// make variables for this machine: `src/Makefile` is for GNU/Linux.
#[cfg(target_os = "macos")]
fn variables(build: Build) -> Vec<String> {
    let sdk = run(Command::new("xcrun").arg("--show-sdk-path"));
    let mut flags = format!(
        "-pipe -std=gnu++98 -Wno-writable-strings -Wno-deprecated-declarations \
         -nostdinc++ -isystem {sdk}/usr/include/c++/v1"
    );
    flags += match build {
        Build::Normal | Build::OldSaveOrder => " -O",
        Build::Players => unreachable!("tw chooses"),
        Build::Candidate => unreachable!("built elsewhere"),
        Build::Sanitize => {
            " -O1 -fsanitize=address,undefined -fsanitize-recover=address,undefined -fno-omit-frame-pointer"
        }
    };
    vec![
        "CC=clang++ -x c++".into(),
        "LD=clang++".into(),
        "SYMBOLS=-g".into(),
        format!("SYS_CFLAGS={flags}"),
        format!("LIBRARIES=-Wl,-needed_library,{TIME_TRAVEL}"),
    ]
}

/// The same with g++ and glibc. glibc marks the pointers that memcpy takes as never null and
/// macOS does not, so UBSan would report here, and not on macOS, mob programs copying 0 bytes
/// from a null pointer (`Variable::SetData` in varfunc.h).
#[cfg(not(target_os = "macos"))]
fn variables(build: Build) -> Vec<String> {
    let mut flags = "-pipe -std=gnu++98 -Wno-write-strings".to_owned();
    flags += match build {
        Build::Normal | Build::OldSaveOrder => " -O",
        Build::Players => unreachable!("tw chooses"),
        Build::Candidate => unreachable!("built elsewhere"),
        Build::Sanitize => {
            " -O1 -fsanitize=address,undefined -fsanitize-recover=address,undefined \
             -fno-sanitize=nonnull-attribute -fno-omit-frame-pointer"
        }
    };
    vec![
        "CC=g++".into(),
        "LD=g++".into(),
        "SYMBOLS=-g".into(),
        format!("SYS_CFLAGS={flags}"),
        "LIBRARIES=-lcrypt".into(),
    ]
}

/// `drive/NAME.c`, a program that calls the server's own functions: linked with the objects
/// of the server, and with the server's `main.c`, which it includes, for the rest.
pub fn driver(name: &str, build: Build) -> PathBuf {
    let server = server(build);
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("drive");
    let program = crate::scratch_for_process(name).join(name);
    let path = |name: &str, path: &Path| format!("{name}={}", path.display());
    let mut make = Command::new("make");
    make.arg("-f")
        .arg(sources.join("drive.mk"))
        .arg("driver")
        .arg(path("DRIVER", &sources.join(format!("{name}.c"))))
        .arg(path("PROGRAM", &program))
        .args(variables(build));
    if cfg!(target_os = "macos") {
        // Not TIME_TRAVEL, which is looked for beside the program.
        make.arg("LIBRARIES=");
    }
    run(make.current_dir(server.parent().unwrap()));
    program
}

/// The checkout that `tw` builds [`Build::Players`] from: this one, by links, but with a
/// `build/` of its own. Somebody may be playing on the server in the `build/` of this one.
fn players() -> PathBuf {
    let checkout = repo().join("target/conformance/players");
    fs::create_dir_all(&checkout).unwrap();
    for part in ["src", "compat", "runner"] {
        match std::os::unix::fs::symlink(repo().join(part), checkout.join(part)) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                panic!("a link to {part}: {e}")
            }
            _ => {}
        }
    }
    checkout
}

/// The patched sources and headers that [`server`] was built from.
pub fn sources(build: Build) -> PathBuf {
    let server = server(build);
    match build {
        Build::Players => build_dir(&players(), Variant::Normal, Rules::Cpp).join("stage"),
        _ => server.parent().unwrap().to_owned(),
    }
}

/// The server, built if there is no build of these sources yet.
pub fn server(build: Build) -> PathBuf {
    if build == Build::Candidate {
        let given = std::env::var_os("COMPARE_CANDIDATE").map(PathBuf::from);
        return given.unwrap_or_else(|| server(Build::Normal));
    }
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());

    if build == Build::Players {
        let variant = Variant::Normal;
        let built = Toolchain::detect(variant)
            .and_then(|tools| tw::compile::build(&players(), variant, Rules::Cpp, &tools, &|_| {}));
        return built.unwrap_or_else(|e| panic!("tw build: {e}")).binary;
    }

    let sources = list(&repo().join("src"), &["c", "h", "Makefile"]);
    let mut patches = list(&repo().join("compat"), &["patch"]);
    if build == Build::OldSaveOrder {
        // Without the later one, some starts crash while they read the zones.
        patches.retain(|p| {
            let name = p.file_name().unwrap().to_str().unwrap();
            name < "0014" || name == "0020-zone-table-growth.patch"
        });
    }
    let variables = variables(build);
    let time_travel = repo().join("runner/native/timetravel.c");
    let mut hash = DefaultHasher::new();
    (&variables, "with dSYM").hash(&mut hash);
    for file in sources.iter().chain(&patches).chain([&time_travel]) {
        file.file_name().hash(&mut hash);
        fs::read(file).unwrap().hash(&mut hash);
    }
    let builds = repo().join("target/conformance");
    let done = builds.join(format!("{build:?}-{:016x}", hash.finish()));
    let binary = done.join("src/thievesworld");
    if binary.is_file() {
        return binary;
    }

    let staging = builds.join(format!("staging-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(staging.join("src")).unwrap();
    for file in &sources {
        fs::copy(file, staging.join("src").join(file.file_name().unwrap())).unwrap();
    }
    if !patches.is_empty() {
        // Inside a checkout, git apply skips files it thinks are elsewhere; this hides it.
        run(Command::new("git")
            .args(["apply", "--whitespace=nowarn"])
            .args(&patches)
            .current_dir(&staging)
            .env("GIT_CEILING_DIRECTORIES", &builds));
    }
    if cfg!(target_os = "macos") {
        let mut cc = Command::new("cc");
        if build == Build::Sanitize {
            cc.arg("-DTW_SANITIZE"); // it then leaves malloc alone
        }
        run(cc
            .args(["-std=gnu11", "-O1", "-g", "-dynamiclib", "-lc++"])
            .args(["-install_name", &format!("@loader_path/{TIME_TRAVEL}")])
            .args(["-o", TIME_TRAVEL])
            .arg(&time_travel)
            .current_dir(staging.join("src")));
    }
    run(Command::new("make")
        .args(["-j6", "thievesworld"])
        .args(&variables)
        .current_dir(staging.join("src")));
    if build == Build::Sanitize && cfg!(target_os = "macos") {
        // Line numbers for the reports. The binary itself only names the object files, by
        // the path they are about to lose.
        run(Command::new("dsymutil").arg(staging.join("src/thievesworld")));
    }
    let _ = fs::remove_dir_all(&done);
    fs::rename(&staging, &done).unwrap();
    binary
}
