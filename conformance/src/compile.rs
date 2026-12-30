//! Builds the server for the tests: `src/` with the patches in `compat/`, applied by git
//! rather than by `tw`, so that these tests do not rest on the code they check.
//!
//! Builds are kept in `target/conformance/`, one for each set of sources and flags.

use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::SystemTime;

use tw::compile::{Toolchain, Variant, build_dir};
use tw::rules::{self, Rules};

use crate::asked::Asked;
use crate::repo;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Build {
    Normal,
    /// The same patched C++ game with direct observations in the private build.
    Observed,
    /// With AddressSanitizer and UndefinedBehaviorSanitizer.
    Sanitize,
    /// Only the patches before 0014, which changed the order in which a save replaces the
    /// last one, and one that it needs to start.
    OldSaveOrder,
    /// [`Build::Normal`], in which the rules in `rules/` decide instead of the C++ ones.
    Rust,
    /// [`Build::Sanitize`], in which both decide, and which stops when they do not agree.
    Both,
    /// The server that players run, built by `tw` itself.
    Players,
    /// The one that `compare` compares with [`Build::Normal`]: the program that COMPARE_CANDIDATE
    /// names, in the directory with the sources that it was built from, or else [`Build::Rust`].
    Candidate,
    /// The server in Rust: `bin/rust-server.rs`, which cargo builds with the tests.
    Port,
}

impl Build {
    fn rules(self) -> Rules {
        match self {
            Build::Rust => Rules::Rust,
            Build::Both => Rules::Both,
            _ => Rules::Cpp,
        }
    }

    /// The build that differs from this one only in who decides the rules.
    fn with_cpp_rules(self) -> Build {
        match self {
            Build::Rust | Build::Observed => Build::Normal,
            Build::Both => Build::Sanitize,
            _ => self,
        }
    }

    pub fn sanitizes(self) -> bool {
        self.with_cpp_rules() == Build::Sanitize
    }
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
    flags += match build.with_cpp_rules() {
        Build::Normal | Build::OldSaveOrder => " -O",
        Build::Players => unreachable!("tw chooses"),
        Build::Candidate | Build::Port => unreachable!("built elsewhere"),
        _ => {
            " -O1 -fsanitize=address,undefined -fsanitize-recover=address,undefined -fno-omit-frame-pointer"
        }
    };
    vec![
        "CC=clang++ -x c++".into(),
        "LD=clang++".into(),
        "SYMBOLS=-g".into(),
        format!("SYS_CFLAGS={flags}"),
        if build == Build::Observed {
            "LIBRARIES=".into()
        } else {
            format!(
                "LIBRARIES=-Wl,-needed_library,{TIME_TRAVEL}{}",
                rust_library(build)
            )
        },
        define(build),
    ]
}

/// The same with g++ and glibc. glibc marks the pointers that memcpy takes as never null and
/// macOS does not, so UBSan would report here, and not on macOS, mob programs copying 0 bytes
/// from a null pointer (`Variable::SetData` in varfunc.h).
#[cfg(not(target_os = "macos"))]
fn variables(build: Build) -> Vec<String> {
    let mut flags = "-pipe -std=gnu++98 -Wno-write-strings".to_owned();
    flags += match build.with_cpp_rules() {
        Build::Normal | Build::OldSaveOrder => " -O",
        Build::Players => unreachable!("tw chooses"),
        Build::Candidate | Build::Port => unreachable!("built elsewhere"),
        _ => {
            " -O1 -fsanitize=address,undefined -fsanitize-recover=address,undefined \
             -fno-sanitize=nonnull-attribute -fno-omit-frame-pointer"
        }
    };
    vec![
        "CC=g++".into(),
        "LD=g++".into(),
        "SYMBOLS=-g".into(),
        format!("SYS_CFLAGS={flags}"),
        format!("LIBRARIES=-lcrypt{}", rust_library(build)),
        define(build),
    ]
}

/// Who decides the rules, for `src/rules.h`.
fn define(build: Build) -> String {
    format!("{}={}", rules::DEFINE_IN, build.rules().define())
}

/// What to add to the libraries for that.
fn rust_library(build: Build) -> String {
    match build.rules() {
        Rules::Cpp => String::new(),
        _ => format!(" {}", rules::LIBRARY),
    }
}

/// `drive/NAME.c`, a program that calls the server's own functions: linked with the objects
/// of the server, and with the server's `main.c`, which it includes, for the rest. That takes seconds, so
/// whoever asks again in this process gets the same one, and a build under `target/conformance/` is
/// reused across processes while its sources and flags match. A driver that spock starts is another
/// process each time: its test hands it the program.
pub fn driver(name: &str, build: Build) -> PathBuf {
    type Linked = BTreeMap<(String, Build), Arc<OnceLock<PathBuf>>>;
    static LINKED: Mutex<Linked> = Mutex::new(BTreeMap::new());
    let mut linked = LINKED.lock().unwrap();
    let program = linked.entry((name.to_owned(), build)).or_default().clone();
    // Others are linked meanwhile.
    drop(linked);
    let link = || cached_driver(name, build);
    program.get_or_init(link).clone()
}

/// [`driver`] with the rules of `checkout` in the place of those here: a copy of `rules/` in
/// which something is wrong, say.
pub fn driver_with_rules_of(checkout: &Path, name: &str, build: Build) -> PathBuf {
    let library = build.rules().library(checkout).unwrap();
    let dir = crate::scratch_for_process("rules");
    let log = dir.join("rustc.log");
    let made = library
        .expect("a build with Rust rules")
        .build(&dir, &fs::File::create(&log).unwrap());
    made.unwrap_or_else(|e| panic!("{e}\n{}", fs::read_to_string(&log).unwrap()));
    let library = dir.join(rules::LIBRARY);
    let server = server(build);
    link_driver(
        &server,
        name,
        build,
        &format!(" {}", library.display()),
        crate::scratch_for_process(name).join(name),
    )
}

fn cached_driver(name: &str, build: Build) -> PathBuf {
    let server = server(build);
    let dir = server.parent().unwrap();
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("drive");
    let rust_library = rust_library(build);
    let variables = variables(build);
    let mut hash = DefaultHasher::new();
    (name, build, &variables, &rust_library).hash(&mut hash);
    for file in list(&sources, &["c", "h", "mk"]) {
        file.file_name().hash(&mut hash);
        fs::read(&file).unwrap().hash(&mut hash);
    }
    let done = dir.join(format!("driver-{name}-{:016x}", hash.finish()));
    if done.is_file() {
        return done;
    }
    let staging = dir.join(format!("driver-staging-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).unwrap();
    let built = link_driver(&server, name, build, &rust_library, staging.join(name));
    match fs::hard_link(&built, &done) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => panic!("{}: {e}", done.display()),
    }
    let _ = fs::remove_dir_all(&staging);
    assert!(done.is_file(), "{} disappeared", done.display());
    done
}

fn link_driver(
    server: &Path,
    name: &str,
    build: Build,
    rust_library: &str,
    program: PathBuf,
) -> PathBuf {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("drive");
    let path = |name: &str, path: &Path| format!("{name}={}", path.display());
    let mut make = Command::new("make");
    make.arg("-f")
        .arg(sources.join("drive.mk"))
        .arg("driver")
        .arg(path("DRIVER", &sources.join(format!("{name}.c"))))
        .arg(path("PROGRAM", &program))
        .args(variables(build))
        .arg(match cfg!(target_os = "macos") {
            // Not TIME_TRAVEL, which is looked for beside the program.
            true => format!("LIBRARIES={rust_library}"),
            false => format!("LIBRARIES=-lcrypt{rust_library}"),
        });
    run(make.current_dir(server.parent().unwrap()));
    program
}

/// The checkout that `tw` builds [`Build::Players`] from: this one, by links, but with a
/// `build/` of its own. Somebody may be playing on the server in the `build/` of this one.
fn players() -> PathBuf {
    let checkout = repo().join("target/conformance/players");
    fs::create_dir_all(&checkout).unwrap();
    for part in ["src", "compat", "runner", "rules"] {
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

/// Each line of the C++ files that [`server`] was built from, and the name of its file. Two old copies
/// lie there that nobody compiles: they are not among them.
pub fn lines(build: Build) -> Vec<(String, String)> {
    let mut lines = Vec::new();
    for file in fs::read_dir(sources(build)).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "c") || !path.with_extension("o").exists() {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy();
        let text = fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&text);
        lines.extend(text.lines().map(|line| (name.to_string(), line.to_owned())));
    }
    lines
}

fn one_at_a_time() -> MutexGuard<'static, ()> {
    static BUILDING: Mutex<()> = Mutex::new(());
    BUILDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// The build with the C++ rules, but for what `src/rules.h` decides: make compiles the files
/// again that depend on it, and links them with the Rust rules. That takes seconds. `tw` makes
/// the same server from nothing, and the tests in runner/ look at that one.
fn with_rust_rules(build: Build) -> PathBuf {
    let base = server(build.with_cpp_rules());
    let base = base.parent().unwrap().parent().unwrap();
    let library = build.rules().library(repo()).unwrap().unwrap();
    let variables = variables(build);
    let mut hash = DefaultHasher::new();
    (base.file_name(), &variables, library.identity()).hash(&mut hash);

    let _guard = one_at_a_time();
    let builds = repo().join("target/conformance");
    let done = builds.join(format!("{build:?}-{:016x}", hash.finish()));
    let binary = done.join("src/thievesworld");
    if binary.is_file() {
        return binary;
    }
    let staging = builds.join(format!("staging-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    run(Command::new("cp").arg("-pR").args([base, &staging]));
    let src = staging.join("src");
    fs::remove_file(src.join("thievesworld")).unwrap();
    let log = fs::File::create(staging.join("rustc.log")).unwrap();
    library.build(&src, &log).unwrap();
    let choice = fs::File::options().write(true).open(src.join("rules.h"));
    choice.unwrap().set_modified(SystemTime::now()).unwrap();
    run(Command::new("make")
        .args(["-j6", "thievesworld"])
        .args(&variables)
        .current_dir(&src));
    finish(build, &staging, &done);
    binary
}

fn finish(build: Build, staging: &Path, done: &Path) {
    if build.sanitizes() && cfg!(target_os = "macos") {
        // Line numbers for the reports. The binary itself only names the object files, by
        // the path they are about to lose.
        run(Command::new("dsymutil").arg(staging.join("src/thievesworld")));
    }
    keep(staging, done);
}

/// Gives a build the name under which it is found, and never half of one. The name says what it was
/// made from, so another process that was faster has made the same. Then that one stays, since
/// somebody may use it already, and this one goes.
///
/// A folder of that name without a server goes instead: the cache of GitHub Actions keeps the folders
/// under `target/` and drops their files. A machine that got the cache of another one which had built
/// the same sources could keep no build, and each of its tests built the server again and failed.
pub fn keep(staging: &Path, done: &Path) {
    let is_build = || done.join("src/thievesworld").is_file();
    if fs::rename(staging, done).is_ok() {
        return;
    }
    if !is_build() {
        let emptied = staging.with_extension("emptied");
        let _ = fs::rename(done, &emptied);
        let _ = fs::remove_dir_all(&emptied);
    }
    if let Err(e) = fs::rename(staging, done) {
        assert!(is_build(), "{}: {e}, and it is no build", done.display());
        fs::remove_dir_all(staging).unwrap();
    }
}

/// Where cargo puts the programs of this crate: in a folder above that of the test program. How far
/// above differs between versions of cargo.
fn rust_server() -> PathBuf {
    let tests = std::env::current_exe().unwrap();
    let mut folders = tests.ancestors().skip(1);
    let found = folders.find_map(|folder| {
        let program = folder.join("rust-server");
        program.is_file().then_some(program)
    });
    found.unwrap_or_else(|| panic!("no rust-server near {}", tests.display()))
}

/// The server, built if there is no build of these sources yet.
pub fn server(build: Build) -> PathBuf {
    if build == Build::Port {
        return rust_server();
    }
    if build == Build::Candidate {
        let given = Asked::CompareCandidate.path();
        return given.unwrap_or_else(|| server(Build::Rust));
    }
    if build.rules() != Rules::Cpp {
        return with_rust_rules(build);
    }
    let _guard = one_at_a_time();

    if build == Build::Players {
        let variant = Variant::Normal;
        let built = Toolchain::detect(variant)
            .and_then(|tools| tw::compile::build(&players(), variant, Rules::Cpp, &tools, &|_| {}));
        return built.unwrap_or_else(|e| panic!("tw build: {e}")).binary;
    }

    let mut sources = list(&repo().join("src"), &["c", "h", "Makefile"]);
    let mut patches = list(&repo().join("compat"), &["patch"]);
    if build == Build::Observed {
        let observations = repo().join("conformance/drive/observed");
        sources.extend(list(&observations, &["h", "cc", "mk"]));
        sources.push(repo().join("conformance/interpose/lockstep.c"));
        // Applied last, only to the copy compiled for these histories.
        patches.push(observations.join("observe.patch"));
    }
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
    if cfg!(target_os = "macos") && build != Build::Observed {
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
    let mut make = Command::new("make");
    make.arg("-j6");
    if build == Build::Observed {
        make.args(["-f", "observe.mk", "observed"]);
    } else {
        make.arg("thievesworld");
    }
    run(make.args(&variables).current_dir(staging.join("src")));
    finish(build, &staging, &done);
    binary
}
