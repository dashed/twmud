//! `tw build`: compile the server from a patched copy of `src/`, which is never written.
//!
//! 1. Read the build sources: `src/*.c`, `src/*.h` and `src/Makefile`.
//! 2. Fingerprint them together with `compat/*.patch`, the toolchain settings, and who
//!    decides the rules that are ported to Rust, with all that the Rust ones are made from
//!    (see [`crate::rules`]). If the fingerprint matches the one recorded for the installed
//!    binary, reuse it. Each choice of rules has a directory of its own, so a server that
//!    `tw serve` runs is never replaced by one with other rules.
//! 3. Otherwise apply the patches in file-name order, strictly (see [`crate::patch`]),
//!    in memory. A patch that does not apply stops everything before any file is
//!    written.
//! 4. Copy the patched sources into a fresh staging directory and run make there,
//!    passing the platform's compiler and flags as make variables. If the Rust rules are
//!    asked for, first compile them. On macOS, first compile the time travel library
//!    (`runner/native/timetravel.c`), which the server is linked with; it does nothing
//!    unless `tw` sets one of its variables.
//! 5. Install: delete the old fingerprint, put the library and then the new binary
//!    in place, then write the new fingerprint. A failed or interrupted build leaves
//!    no fingerprint that matches, so it is never mistaken for a good one.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Instant, SystemTime};

use crate::error::{Context, Error, Result};
use crate::patch::{self, Files};
use crate::rules::{self, Library, Rules};

const BINARY: &str = "thievesworld";
/// Bumped when the build procedure itself changes, to force a rebuild.
const RECIPE: &str = "tw-build 4";
/// The time travel library's source, in the repository.
const TIMETRAVEL: &str = "runner/native/timetravel.c";
/// The library, beside the binary, which finds it by its install name.
pub const TIMETRAVEL_LIB: &str = "libtwtime.dylib";

/// How `cc` compiles the time travel library for `variant`.
fn timetravel_args(variant: Variant) -> Vec<&'static str> {
    let mut args = vec![
        "-std=gnu11",
        "-O1",
        "-g",
        "-dynamiclib",
        "-lc++",
        "-install_name",
        "@loader_path/libtwtime.dylib",
    ];
    if variant == Variant::Sanitize {
        // It then leaves the allocator to ASan.
        args.push("-DTW_SANITIZE");
    }
    args
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// The server players use.
    Normal,
    /// AddressSanitizer and UndefinedBehaviorSanitizer, for `tw sandbox`.
    Sanitize,
}

impl Variant {
    fn dir_name(self) -> &'static str {
        match self {
            Variant::Normal => "normal",
            Variant::Sanitize => "sanitize",
        }
    }
}

/// How to compile on this machine: make variable overrides, never a Makefile patch.
pub struct Toolchain {
    pub(crate) vars: Vec<(String, String)>,
    /// What the user is told, e.g. "Homebrew LLVM (leak detection on)".
    pub(crate) description: String,
    /// LeakSanitizer is available (sanitizer builds only).
    pub(crate) leaks: bool,
    /// Directory of the sanitizer runtime libraries the binary loads, if any.
    pub(crate) runtime_dir: Option<PathBuf>,
    /// Make a .dSYM bundle so reports can be symbolized after the staging dir is gone.
    pub(crate) dsym: bool,
    /// Link the time travel library (macOS only).
    pub(crate) timetravel: bool,
}

#[cfg(target_os = "macos")]
const HOMEBREW_CLANG: &str = "/opt/homebrew/opt/llvm/bin/clang++";

pub(crate) fn output(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .context(format_args!("running {program}"))?;
    if !out.status.success() {
        return Err(Error::msg(format!(
            "{program} {} failed ({})",
            args.join(" "),
            out.status
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn vars(cc: &str, ld: &str, cflags: &str, libraries: &str) -> Vec<(String, String)> {
    [
        ("CC", cc),
        ("LD", ld),
        ("SYMBOLS", "-g"),
        ("SYS_CFLAGS", cflags),
        ("LIBRARIES", libraries),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

impl Toolchain {
    #[cfg(target_os = "macos")]
    pub fn detect(variant: Variant) -> Result<Toolchain> {
        // crypt() is in libSystem, -pg is unsupported, and libc++ headers are taken
        // from the SDK because the Command Line Tools can carry a stale partial copy.
        let sdk = output("xcrun", &["--show-sdk-path"])?;
        let base = format!(
            "-pipe -std=gnu++98 -Wno-writable-strings -Wno-deprecated-declarations \
             -nostdinc++ -isystem {sdk}/usr/include/c++/v1"
        );
        match variant {
            Variant::Normal => Ok(Toolchain {
                vars: vars("clang++ -x c++", "clang++", &format!("-O {base}"), ""),
                description: "Apple clang".into(),
                leaks: false,
                runtime_dir: None,
                dsym: false,
                timetravel: true,
            }),
            Variant::Sanitize => {
                let homebrew = Path::new(HOMEBREW_CLANG).is_file();
                let compiler = if homebrew { HOMEBREW_CLANG } else { "clang++" };
                // -fno-sanitize=function: the game calls its generic list, hash and
                // event callbacks through mismatched function pointer types, which is
                // harmless on arm64 and would bury the real findings.
                let sanitize = "-fsanitize=address,undefined -fsanitize-recover=address,undefined \
                                -fno-sanitize=function -fno-omit-frame-pointer";
                let sysroot = if homebrew {
                    format!(" -isysroot {sdk}")
                } else {
                    String::new()
                };
                let cflags = format!("-O1 {base}{sysroot} {sanitize}");
                let runtime_dir = PathBuf::from(output(compiler, &["-print-runtime-dir"])?);
                Ok(Toolchain {
                    vars: vars(&format!("{compiler} -x c++"), compiler, &cflags, ""),
                    description: if homebrew {
                        "Homebrew LLVM with ASan, UBSan and LeakSanitizer".into()
                    } else {
                        "Apple clang with ASan and UBSan; no leak detection \
                         (install Homebrew llvm for LeakSanitizer)"
                            .into()
                    },
                    leaks: homebrew,
                    // As the binary names it (through symlinks), not resolved: the
                    // confinement must allow the symlinks too.
                    runtime_dir: Some(runtime_dir),
                    dsym: true,
                    timetravel: true,
                })
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn detect(variant: Variant) -> Result<Toolchain> {
        let base = "-pipe -std=gnu++98 -Wno-write-strings";
        Ok(match variant {
            Variant::Normal => Toolchain {
                vars: vars("g++", "g++", &format!("-O {base}"), "-lcrypt"),
                description: "g++".into(),
                leaks: false,
                runtime_dir: None,
                dsym: false,
                timetravel: false,
            },
            Variant::Sanitize => Toolchain {
                vars: vars(
                    "g++",
                    "g++",
                    &format!(
                        "-O1 {base} -fsanitize=address,undefined \
                         -fsanitize-recover=address,undefined -fno-omit-frame-pointer"
                    ),
                    "-lcrypt",
                ),
                description: "g++ with ASan, UBSan and LeakSanitizer".into(),
                leaks: true,
                runtime_dir: None,
                dsym: false,
                timetravel: false,
            },
        })
    }

    /// The compiler named by CC, without arguments.
    fn compiler(&self) -> Option<&str> {
        let cc = self.vars.iter().find(|(k, _)| k == "CC")?;
        cc.1.split_whitespace().next()
    }
}

/// The build sources: `src/*.c`, `src/*.h` and `src/Makefile`, keyed `src/<name>`.
fn read_sources(repo: &Path) -> Result<Files> {
    let src = repo.join("src");
    let mut files = Files::new();
    for entry in fs::read_dir(&src).context(format_args!("reading {}", src.display()))? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let wanted = name == "Makefile" || name.ends_with(".c") || name.ends_with(".h");
        if wanted && entry.file_type()?.is_file() {
            let bytes = fs::read(entry.path()).context(format_args!("reading src/{name}"))?;
            files.insert(format!("src/{name}"), bytes);
        }
    }
    if !files.contains_key("src/Makefile") {
        return Err(Error::msg(format!("{} has no Makefile", src.display())));
    }
    Ok(files)
}

/// `compat/*.patch`, sorted by file name.
fn read_patches(repo: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let dir = repo.join("compat");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).context(format_args!("reading {}", dir.display())),
    };
    let mut patches = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".patch") && entry.file_type()?.is_file() {
            let bytes = fs::read(entry.path()).context(format_args!("reading compat/{name}"))?;
            patches.push((format!("compat/{name}"), bytes));
        }
    }
    patches.sort();
    Ok(patches)
}

/// FNV-1a: stable across Rust versions and machines, unlike `DefaultHasher`.
/// Detects accidental change, which is all a rebuild check needs.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A readable record of everything that determines the binary, so that
/// `diff` on two of them shows why a rebuild happened.
fn fingerprint(
    recipe: &Recipe,
    sources: &Files,
    patches: &[(String, Vec<u8>)],
    library: Option<&Library>,
    timetravel: Option<&TimeTravel>,
) -> String {
    let mut out = format!(
        "{RECIPE}\nvariant {:?}\nrules {}\ncompiler {}\n",
        recipe.variant,
        recipe.rules.name(),
        recipe.compiler_version
    );
    for (k, v) in recipe.vars {
        let _ = writeln!(out, "make {k}={v}");
    }
    let _ = writeln!(out, "make {}={}", rules::DEFINE_IN, recipe.rules.define());
    if let Some(library) = library {
        out += &library.identity();
    }
    if let Some(t) = timetravel {
        let _ = writeln!(
            out,
            "library {TIMETRAVEL_LIB}: cc {} ({})\n{TIMETRAVEL} {} {:016x}",
            timetravel_args(recipe.variant).join(" "),
            t.cc_version,
            t.source.len(),
            fnv1a(&t.source)
        );
    }
    for (name, bytes) in sources.iter().chain(patches.iter().map(|(k, v)| (k, v))) {
        let _ = writeln!(out, "{name} {} {:016x}", bytes.len(), fnv1a(bytes));
    }
    out
}

pub struct Built {
    pub binary: PathBuf,
    pub rebuilt: bool,
    pub patches: usize,
}

/// Where a build lives: `<repo>/build/<variant>/`, or `<variant>-<rules>` with other rules
/// than the usual ones.
pub fn build_dir(repo: &Path, variant: Variant, rules: Rules) -> PathBuf {
    let name = match rules {
        Rules::Cpp => variant.dir_name().to_owned(),
        _ => format!("{}-{}", variant.dir_name(), rules.name()),
    };
    repo.join("build").join(name)
}

/// Build (or reuse) the server for `variant` and `rules`. `status` receives progress lines.
pub fn build(
    repo: &Path,
    variant: Variant,
    rules: Rules,
    toolchain: &Toolchain,
    status: &dyn Fn(&str),
) -> Result<Built> {
    let version = match toolchain.compiler() {
        Some(cc) => output(cc, &["--version"])
            .map(|v| v.lines().next().unwrap_or_default().to_owned())
            .unwrap_or_else(|_| format!("{cc} (version unknown)")),
        None => String::new(),
    };
    let recipe = Recipe {
        variant,
        rules,
        vars: &toolchain.vars,
        compiler_version: &version,
        dsym: toolchain.dsym,
        timetravel: toolchain.timetravel,
    };
    build_in(repo, &build_dir(repo, variant, rules), &recipe, status)
}

/// What decides how the server is built, from a [`Toolchain`] (or a test).
struct Recipe<'a> {
    variant: Variant,
    rules: Rules,
    vars: &'a [(String, String)],
    compiler_version: &'a str,
    dsym: bool,
    timetravel: bool,
}

/// The time travel library's inputs.
struct TimeTravel {
    source: Vec<u8>,
    cc_version: String,
}

fn build_in(repo: &Path, out: &Path, recipe: &Recipe, status: &dyn Fn(&str)) -> Result<Built> {
    let (variant, vars, dsym) = (recipe.variant, recipe.vars, recipe.dsym);
    fs::create_dir_all(out).context(format_args!("creating {}", out.display()))?;
    // Two builds of one variant at once would share the staging directory.
    let lock = File::create(out.join(".lock"))?;
    if lock.try_lock().is_err() {
        status("waiting for another build of the server to finish");
        lock.lock().context("waiting for the build lock")?;
    }

    let sources = read_sources(repo)?;
    let patches = read_patches(repo)?;
    let timetravel = match recipe.timetravel {
        true => Some(TimeTravel {
            source: fs::read(repo.join(TIMETRAVEL))
                .context(format_args!("reading {TIMETRAVEL}"))?,
            cc_version: output("cc", &["--version"])?
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned(),
        }),
        false => None,
    };
    let rust_rules = recipe.rules.library(repo)?;
    let wanted = fingerprint(
        recipe,
        &sources,
        &patches,
        rust_rules.as_ref(),
        timetravel.as_ref(),
    );
    let binary = out.join(BINARY);
    let library = out.join(TIMETRAVEL_LIB);
    let stamp = out.join("inputs");
    if binary.is_file()
        && (timetravel.is_none() || library.is_file())
        && fs::read_to_string(&stamp).is_ok_and(|s| s == wanted)
    {
        return Ok(Built {
            binary,
            rebuilt: false,
            patches: patches.len(),
        });
    }

    // Patch in memory first: a bad patch stops here, before anything is written.
    let mut files = sources;
    for (name, bytes) in &patches {
        files = patch::apply(bytes, &files)
            .map_err(|e| Error::msg(format!("{name} does not apply: {e}. Nothing was built.")))?;
    }

    // From here on the installed binary may be replaced, so its fingerprint goes first.
    match fs::remove_file(&stamp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(e).context(format_args!("removing {}", stamp.display()));
        }
        _ => {}
    }

    let stage = out.join("stage");
    if stage.exists() {
        fs::remove_dir_all(&stage).context(format_args!("clearing {}", stage.display()))?;
    }
    fs::create_dir(&stage)?;
    for (name, bytes) in &files {
        let file = name.strip_prefix("src/").unwrap_or(name);
        fs::write(stage.join(file), bytes).context(format_args!("writing {file}"))?;
    }
    keep_system_h(&stage)?;

    let jobs = thread::available_parallelism().map_or(4, |n| n.get());
    let log_path = out.join("build.log");
    let log = File::create(&log_path).context(format_args!("creating {}", log_path.display()))?;
    status(&format!(
        "building the server ({} variant, {} rules, {} patch{}); output in {}",
        variant.dir_name(),
        recipe.rules.name(),
        patches.len(),
        if patches.len() == 1 { "" } else { "es" },
        log_path.display()
    ));
    let started = Instant::now();
    let mut vars = vars.to_vec();
    vars.push((rules::DEFINE_IN.into(), recipe.rules.define().into()));
    // Relative to the staging directory, where make runs, so that no path needs quoting.
    let mut link = |what: &str| match vars.iter_mut().find(|(k, _)| k == "LIBRARIES") {
        Some((_, v)) => *v = format!("{v} {what}"),
        None => vars.push(("LIBRARIES".into(), what.into())),
    };
    if let Some(library) = &rust_rules {
        library.build(&stage, &log).map_err(|e| {
            Error::msg(format!(
                "{e}:\n{}\nFull output: {}",
                build_errors(&log_path),
                log_path.display()
            ))
        })?;
        link(rules::LIBRARY);
    }
    if let Some(t) = &timetravel {
        let native = stage.join("native");
        fs::create_dir(&native)?;
        fs::write(native.join("timetravel.c"), &t.source)?;
        let ok = Command::new("cc")
            .args(timetravel_args(variant))
            .args(["-o", TIMETRAVEL_LIB, "timetravel.c"])
            .current_dir(&native)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log.try_clone()?)
            .status()
            .context("running cc")?
            .success();
        if !ok {
            return Err(Error::msg(format!(
                "building the time travel library failed:\n{}\nFull output: {}",
                build_errors(&log_path),
                log_path.display()
            )));
        }
        // It exports nothing, so the linker must be told to keep it.
        link(&format!("-Wl,-needed_library,native/{TIMETRAVEL_LIB}"));
    }
    let mut make = Command::new("make");
    make.arg("-C")
        .arg(&stage)
        .arg(format!("-j{jobs}"))
        .arg(BINARY);
    for (k, v) in &vars {
        make.arg(format!("{k}={v}"));
    }
    let result = make
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()
        .context("running make")?;
    let built = stage.join(BINARY);
    if !result.success() || !built.is_file() {
        return Err(Error::msg(format!(
            "building the server failed ({result}):\n{}\nFull output: {}",
            build_errors(&log_path),
            log_path.display()
        )));
    }

    let new_binary = out.join(format!("{BINARY}.new"));
    fs::copy(&built, &new_binary)?;
    if dsym {
        let bundle = out.join(format!("{BINARY}.dSYM"));
        if bundle.exists() {
            fs::remove_dir_all(&bundle)?;
        }
        // From the staged binary, not the copy: the bundle's DWARF file takes the
        // input's name, and symbolizers look for DWARF/thievesworld.
        let ok = Command::new("dsymutil")
            .arg(&built)
            .arg("-o")
            .arg(&bundle)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            status("dsymutil failed; sanitizer reports will show addresses without file and line");
        }
    }
    if timetravel.is_some() {
        // Before the binary, which cannot start without it.
        let new_library = out.join(format!("{TIMETRAVEL_LIB}.new"));
        fs::copy(stage.join("native").join(TIMETRAVEL_LIB), &new_library)?;
        fs::rename(&new_library, &library)?;
    }
    fs::rename(&new_binary, &binary)?;
    let new_stamp = out.join("inputs.new");
    fs::write(&new_stamp, &wanted)?;
    fs::rename(&new_stamp, &stamp)?;
    status(&format!("server built in {:.1?}", started.elapsed()));
    Ok(Built {
        binary,
        rebuilt: true,
        patches: patches.len(),
    })
}

/// The Makefile's `system.h : s-escape.h` rule replaces system.h with a symlink
/// whenever s-escape.h is newer. Make system.h at least as new.
fn keep_system_h(stage: &Path) -> Result<()> {
    let (system, escape) = (stage.join("system.h"), stage.join("s-escape.h"));
    let mtime = |p: &Path| fs::metadata(p).and_then(|m| m.modified());
    if let (Ok(s), Ok(e)) = (mtime(&system), mtime(&escape))
        && s < e
    {
        File::options()
            .write(true)
            .open(&system)?
            .set_modified(e.max(SystemTime::now()))?;
    }
    Ok(())
}

/// The compiler's error lines, or the end of the log if there are none.
fn build_errors(log: &Path) -> String {
    let text = fs::read(log).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let lines: Vec<&str> = text.lines().collect();
    let errors: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| {
            l.contains("error:")
                || l.starts_with("error[")
                || l.contains("Undefined symbols")
                || l.contains("undefined reference")
        })
        .take(15)
        .collect();
    let shown = if errors.is_empty() {
        &lines[lines.len().saturating_sub(15)..]
    } else {
        &errors[..]
    };
    shown
        .iter()
        .map(|l| format!("  | {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `tw build`
pub(crate) fn run(variant: Variant, rules: Rules) -> Result<std::process::ExitCode> {
    let repo = crate::repo::root()?;
    let toolchain = Toolchain::detect(variant)?;
    let say = |s: &str| {
        let _ = writeln!(io::stderr(), "tw: {s}");
    };
    say(&format!("toolchain: {}", toolchain.description));
    let built = build(&repo, variant, rules, &toolchain, &say)?;
    if !built.rebuilt {
        say("server is up to date");
    }
    println!("{}", built.binary.display());
    Ok(std::process::ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::cell::RefCell;

    /// A tiny project shaped like src/: its Makefile counts builds in `../builds`
    /// (outside the staging directory) and has the real system.h rule.
    fn project(tmp: &TempDir) -> PathBuf {
        let repo = tmp.path().join("repo");
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::create_dir_all(repo.join("compat")).unwrap();
        let makefile = "thievesworld : main.c system.h\n\
                        \tcat main.c system.h > thievesworld\n\
                        \techo \"$(CC) $(LIBRARIES)\" >> ../builds\n\
                        system.h : s-escape.h\n\
                        \trm -f system.h\n\
                        \tln -s s-escape.h system.h\n";
        fs::write(repo.join("src/Makefile"), makefile).unwrap();
        fs::write(repo.join("src/main.c"), "int main() { return 1; }\n").unwrap();
        fs::write(repo.join("src/system.h"), "/* system */\n").unwrap();
        fs::write(repo.join("src/s-escape.h"), "/* escape */\n").unwrap();
        fs::write(repo.join("src/notes.txt"), "not a build source\n").unwrap();
        fs::write(
            repo.join("compat/0001-return-0.patch"),
            "--- a/src/main.c\n+++ b/src/main.c\n@@ -1 +1 @@\n-int main() { return 1; }\n+int main() { return 0; }\n",
        )
        .unwrap();
        repo
    }

    fn cc(name: &str) -> Vec<(String, String)> {
        vec![("CC".to_owned(), name.to_owned())]
    }

    fn recipe(vars: &[(String, String)]) -> Recipe<'_> {
        Recipe {
            variant: Variant::Normal,
            rules: Rules::Cpp,
            vars,
            compiler_version: "test-cc 1.0",
            dsym: false,
            timetravel: false,
        }
    }

    fn build_with(repo: &Path, vars: &[(String, String)]) -> Result<Built> {
        build_in(repo, &repo.join("build/normal"), &recipe(vars), &|_| {})
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn links_the_time_travel_library_and_rebuilds_when_it_changes() {
        let tmp = TempDir::new("timetravel");
        let repo = project(&tmp);
        fs::create_dir_all(repo.join("runner/native")).unwrap();
        fs::write(repo.join(TIMETRAVEL), "int tw_test;\n").unwrap();
        let vars = cc("cc");
        let recipe = Recipe {
            timetravel: true,
            ..recipe(&vars)
        };
        let out = repo.join("build/normal");
        let build = || build_in(&repo, &out, &recipe, &|_| {});

        assert!(build().unwrap().rebuilt);
        assert!(out.join(TIMETRAVEL_LIB).is_file());
        let made = fs::read_to_string(out.join("builds")).unwrap();
        assert!(
            made.contains("-Wl,-needed_library,native/libtwtime.dylib"),
            "{made}"
        );
        assert!(!build().unwrap().rebuilt, "nothing changed");
        fs::remove_file(out.join(TIMETRAVEL_LIB)).unwrap();
        assert!(
            build().unwrap().rebuilt,
            "the binary cannot start without it"
        );
        fs::write(repo.join(TIMETRAVEL), "int tw_test_changed;\n").unwrap();
        assert!(build().unwrap().rebuilt, "its source changed");

        fs::write(repo.join(TIMETRAVEL), "not C\n").unwrap();
        let err = build()
            .err()
            .expect("a library that does not compile")
            .to_string();
        assert!(err.contains("time travel library"), "{err}");
        assert!(
            !out.join("inputs").exists(),
            "no fingerprint after a failed build"
        );
        assert_eq!(builds(&repo), 3, "make did not run for the failed library");
    }

    fn builds(repo: &Path) -> usize {
        fs::read_to_string(repo.join("build/normal/builds")).map_or(0, |s| s.lines().count())
    }

    #[test]
    fn rebuilds_only_when_sources_patches_or_flags_change() {
        let tmp = TempDir::new("rebuild");
        let repo = project(&tmp);
        let first = build_with(&repo, &cc("cc-a")).unwrap();
        assert!(first.rebuilt);
        assert_eq!(first.patches, 1);
        let binary = fs::read_to_string(&first.binary).unwrap();
        assert!(binary.contains("return 0"), "patch applied: {binary}");
        assert!(
            fs::read_to_string(repo.join("src/main.c"))
                .unwrap()
                .contains("return 1")
        );

        assert!(
            !build_with(&repo, &cc("cc-a")).unwrap().rebuilt,
            "nothing changed"
        );
        assert_eq!(builds(&repo), 1);

        fs::write(
            repo.join("src/notes.txt"),
            "edited, but not a build source\n",
        )
        .unwrap();
        assert!(!build_with(&repo, &cc("cc-a")).unwrap().rebuilt);

        fs::write(repo.join("src/system.h"), "/* system, edited */\n").unwrap();
        assert!(
            build_with(&repo, &cc("cc-a")).unwrap().rebuilt,
            "source changed"
        );

        fs::write(
            repo.join("compat/0001-return-0.patch"),
            "--- a/src/main.c\n+++ b/src/main.c\n@@ -1 +1 @@\n-int main() { return 1; }\n+int main() { return 2; }\n",
        )
        .unwrap();
        let built = build_with(&repo, &cc("cc-a")).unwrap();
        assert!(built.rebuilt, "patch changed");
        assert!(
            fs::read_to_string(&built.binary)
                .unwrap()
                .contains("return 2")
        );

        assert!(
            build_with(&repo, &cc("cc-b")).unwrap().rebuilt,
            "flags changed"
        );
        assert!(!build_with(&repo, &cc("cc-b")).unwrap().rebuilt);
        assert_eq!(builds(&repo), 4);
    }

    /// `rules/` with something that rustc takes, one file of it in a folder.
    fn rust_rules(repo: &Path) {
        for (file, text) in [
            ("src/lib.rs", "mod small;\npub use small::one;\n"),
            ("src/small/mod.rs", "pub fn one() -> i32 { 1 }\n"),
            (
                "bridge/src/lib.rs",
                "#[unsafe(no_mangle)] pub extern \"C\" fn one() -> i32 { rules::one() }\n",
            ),
        ] {
            let file = repo.join("rules").join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
    }

    /// The server that `tw serve` runs is not touched by a build with other rules, and what is
    /// there is never taken for a build with other rules, wherever it lies.
    #[test]
    fn each_choice_of_rules_is_a_build_of_its_own() {
        let tmp = TempDir::new("rules");
        let repo = project(&tmp);
        rust_rules(&repo);
        let vars = cc("cc");
        let out = |rules| build_dir(&repo, Variant::Normal, rules);
        let build = |rules, out: &Path| {
            let recipe = Recipe {
                rules,
                ..recipe(&vars)
            };
            build_in(&repo, out, &recipe, &|_| {})
        };
        let all = [Rules::Cpp, Rules::Rust, Rules::Both];
        assert_eq!(out(Rules::default()), repo.join("build/normal"));
        for rules in all {
            assert!(build(rules, &out(rules)).unwrap().rebuilt, "{rules:?}");
        }
        for rules in all {
            assert!(!build(rules, &out(rules)).unwrap().rebuilt, "{rules:?}");
            let inputs = fs::read_to_string(out(rules).join("inputs")).unwrap();
            assert!(inputs.contains(&format!("\nrules {}\n", rules.name())));
            assert!(inputs.contains(rules.define()));
            assert_eq!(inputs.contains("rustc 1."), rules != Rules::Cpp, "{inputs}");
            let linked = fs::read_to_string(out(rules).join("builds")).unwrap();
            assert_eq!(linked.contains(rules::LIBRARY), rules != Rules::Cpp);
        }
        // The same directory, asked for each kind in turn.
        for rules in [Rules::Rust, Rules::Both, Rules::Cpp] {
            let built = build(rules, &out(Rules::Cpp)).unwrap();
            assert!(
                built.rebuilt,
                "a build of other rules was taken for {rules:?}"
            );
        }

        // A change in a rule is one of the servers that have it.
        let rule = repo.join("rules/src/small/mod.rs");
        fs::write(&rule, "pub fn one() -> i32 { 2 }\n").unwrap();
        assert!(!build(Rules::Cpp, &out(Rules::Cpp)).unwrap().rebuilt);
        assert!(build(Rules::Rust, &out(Rules::Rust)).unwrap().rebuilt);
        assert!(build(Rules::Both, &out(Rules::Both)).unwrap().rebuilt);

        // A rule that does not compile leaves no server that could be taken for a good one, and
        // no C++ rule in its place.
        fs::write(&rule, "pub fn one() -> i32 { wrong }\n").unwrap();
        let failed = build(Rules::Rust, &out(Rules::Rust));
        let failed = failed.err().expect("a rule that does not compile");
        assert!(failed.to_string().contains("`wrong`"), "{failed}");
        assert!(!out(Rules::Rust).join("inputs").exists());
    }

    #[test]
    fn system_h_is_not_replaced_by_make() {
        let tmp = TempDir::new("systemh");
        let repo = project(&tmp);
        let stage = tmp.path().join("stage");
        fs::create_dir(&stage).unwrap();
        fs::copy(repo.join("src/Makefile"), stage.join("Makefile")).unwrap();
        fs::write(stage.join("main.c"), "int main() {}\n").unwrap();
        // The bad order: s-escape.h written after system.h, so make would replace it.
        fs::write(stage.join("system.h"), "/* system */\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        fs::write(stage.join("s-escape.h"), "/* escape */\n").unwrap();

        keep_system_h(&stage).unwrap();
        let status = Command::new("make")
            .arg("-C")
            .arg(&stage)
            .arg("thievesworld")
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        assert!(
            !fs::symlink_metadata(stage.join("system.h"))
                .unwrap()
                .is_symlink()
        );
        assert!(
            fs::read_to_string(stage.join("thievesworld"))
                .unwrap()
                .contains("/* system */")
        );
    }

    #[test]
    fn bad_patch_builds_nothing_and_names_patch_and_file() {
        let tmp = TempDir::new("badpatch");
        let repo = project(&tmp);
        let good = build_with(&repo, &cc("cc")).unwrap();
        let good_binary = fs::read(&good.binary).unwrap();

        // Context that is off by one space: patch(1) with fuzz might take it.
        fs::write(
            repo.join("compat/0002-broken.patch"),
            "--- a/src/main.c\n+++ b/src/main.c\n@@ -1 +1 @@\n-int main()  { return 0; }\n+int main() { return 3; }\n",
        )
        .unwrap();
        let err = build_with(&repo, &cc("cc"))
            .err()
            .expect("must fail")
            .to_string();
        assert!(err.contains("compat/0002-broken.patch"), "{err}");
        assert!(err.contains("src/main.c"), "{err}");
        assert!(err.contains("Nothing was built"), "{err}");
        assert_eq!(builds(&repo), 1, "make must not run");
        // The previous good binary and its fingerprint are untouched...
        assert_eq!(fs::read(&good.binary).unwrap(), good_binary);
        // ...and are reused once the bad patch is gone.
        fs::remove_file(repo.join("compat/0002-broken.patch")).unwrap();
        assert!(!build_with(&repo, &cc("cc")).unwrap().rebuilt);
    }

    #[test]
    fn failed_or_interrupted_build_is_never_reused() {
        let tmp = TempDir::new("failedbuild");
        let repo = project(&tmp);
        build_with(&repo, &cc("cc")).unwrap();

        // A source change whose build fails...
        fs::write(repo.join("src/main.c"), "int main() { return 1; }\n// v2\n").unwrap();
        let mut makefile = fs::read_to_string(repo.join("src/Makefile")).unwrap();
        makefile = makefile.replace("\tcat main.c", "\tfalse\n\tcat main.c");
        fs::write(repo.join("src/Makefile"), &makefile).unwrap();
        let messages = RefCell::new(Vec::new());
        let out = repo.join("build/normal");
        let vars = cc("cc");
        let err = build_in(&repo, &out, &recipe(&vars), &|s| {
            messages.borrow_mut().push(s.to_owned())
        });
        assert!(err.is_err());
        assert!(
            !out.join("inputs").exists(),
            "no fingerprint after a failed build"
        );

        // ...is retried, not reused, on the next run, even with the old inputs back:
        // the binary on disk may already be the new one.
        fs::write(repo.join("src/Makefile"), makefile.replace("\tfalse\n", "")).unwrap();
        fs::write(repo.join("src/main.c"), "int main() { return 1; }\n").unwrap();
        assert!(build_with(&repo, &cc("cc")).unwrap().rebuilt);
    }
}
