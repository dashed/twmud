//! Who decides the rules of the game that are ported to Rust: the choice that a build of the
//! server makes, and the library that the server is then linked with.
//!
//! Everything that builds a server asks here, so there is one list of the choices and one way
//! to compile `rules/`. The server's side is `src/rules.h`, which compat/0078 adds.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::compile::{fnv1a, output};
use crate::error::{Context, Error, Result};
use crate::patch::Files;

/// The make variable of `src/Makefile` that takes [`Rules::define`]. Nothing else uses it.
pub const DEFINE_IN: &str = "DEBUG_FLAGS";
/// The library, in the directory where the server is compiled.
pub const LIBRARY: &str = "rules/librules.a";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, clap::ValueEnum)]
pub enum Rules {
    /// The C++ server's own rules, against which the others are measured.
    #[default]
    Cpp,
    /// Those in rules/. A port that is not used by default yet.
    Rust,
    /// Both, for tests: the server stops as soon as they do not agree.
    Both,
}

impl Rules {
    /// As `--rules` has it.
    pub fn name(self) -> String {
        format!("{self:?}").to_lowercase()
    }

    /// What tells the compiler of the server.
    pub fn define(self) -> &'static str {
        match self {
            Rules::Cpp => "-DRULES=RULES_CPP",
            Rules::Rust => "-DRULES=RULES_RUST",
            Rules::Both => "-DRULES=RULES_BOTH",
        }
    }

    /// The library that the server needs then, from the sources in `repo`.
    pub fn library(self, repo: &Path) -> Result<Option<Library>> {
        match self {
            Rules::Cpp => Ok(None),
            Rules::Rust | Rules::Both => Library::read(repo).map(Some),
        }
    }
}

/// `rules/` and `rules/bridge/`, and the compiler for them.
pub struct Library {
    rustc: String,
    sources: Files,
}

/// The rules, and then what the server calls. Two steps, without cargo: so these arguments, the
/// sources and the compiler are all that decides what comes out. A panic aborts, because it must
/// not unwind into the C++.
const STEPS: [&[&str]; 2] = [
    &["--crate-name=rules", "--crate-type=rlib", "src/lib.rs"],
    &[
        "--crate-name=rules_bridge",
        "--crate-type=staticlib",
        "--extern=rules=librules.rlib",
        "-olibrules.a",
        "bridge/src/lib.rs",
    ],
];
const FLAGS: [&str; 3] = ["--edition=2024", "-Copt-level=2", "-Cpanic=abort"];

impl Library {
    fn read(repo: &Path) -> Result<Library> {
        let mut sources = Files::new();
        let mut dirs = vec!["src".to_owned(), "bridge/src".to_owned()];
        while let Some(dir) = dirs.pop() {
            let path = repo.join("rules").join(&dir);
            for entry in fs::read_dir(&path).context(format_args!("reading {}", path.display()))? {
                let path = entry?.path();
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let name = format!("{dir}/{name}");
                if path.is_dir() {
                    dirs.push(name);
                } else if path.extension() == Some(OsStr::new("rs")) {
                    let bytes =
                        fs::read(&path).context(format_args!("reading {}", path.display()))?;
                    sources.insert(name, bytes);
                }
            }
        }
        let rustc = output("rustc", &["-vV"])
            .context("the rules in rules/ need the Rust compiler, rustc, on the PATH")?;
        Ok(Library {
            rustc: rustc.lines().collect::<Vec<_>>().join(", "),
            sources,
        })
    }

    /// Everything that decides what the library is, in lines for the fingerprint of a build.
    pub fn identity(&self) -> String {
        let mut out = format!("{}\n", self.rustc);
        for step in STEPS {
            let _ = writeln!(out, "rustc {} {}", FLAGS.join(" "), step.join(" "));
        }
        for (name, bytes) in &self.sources {
            let _ = writeln!(out, "rules/{name} {} {:016x}", bytes.len(), fnv1a(bytes));
        }
        out
    }

    /// Compile it to [`LIBRARY`] in `stage`, where the server is compiled. What the compiler
    /// says goes to `log`.
    pub fn build(&self, stage: &Path, log: &File) -> Result<()> {
        let dir = stage.join("rules");
        for (name, bytes) in &self.sources {
            let file = dir.join(name);
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&file, bytes).context(format_args!("writing {}", file.display()))?;
        }
        for step in STEPS {
            let status = Command::new("rustc")
                .args(FLAGS)
                .args(step)
                .current_dir(&dir)
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log.try_clone()?)
                .status()
                .context("running rustc")?;
            if !status.success() {
                return Err(Error::msg(format!(
                    "compiling the rules in rules/ failed ({status})"
                )));
            }
        }
        Ok(())
    }
}
