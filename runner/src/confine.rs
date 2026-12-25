//! Confining the server with macOS's sandbox-exec(1): a deny-by-default profile that
//! lets it read and write its runtime directory, read the system files it needs, run
//! the few programs the game shells out to, and listen on its two ports. It cannot
//! read anything else (such as ~/.ssh), write elsewhere, or open outbound connections.
//!
//! The profile is generated at every start and passed inline (`-p`), never stored in
//! the runtime directory, where a compromised server could loosen it for its next run.
//! Child processes (the shell-outs) inherit the same confinement.

use std::path::{Path, PathBuf};
use std::process::Command;

pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// Programs that the game may run. It used `cp` for the copies in gods.d and `mv` for
/// saved rooms, by way of /bin/sh, and since patch 0240 it needs none of them. The
/// `ls` that the `dir` command tries to run is not allowed, which it tolerates.
const PROGRAMS: [&str; 3] = ["/bin/sh", "/bin/cp", "/bin/mv"];

/// Read-only system files: dyld, libraries, time zones, and what name lookups read.
const SYSTEM_READ: &[(&str, bool)] = &[
    // (path, whole subtree)
    ("/System", true),
    ("/usr/lib", true),
    ("/usr/share/zoneinfo", true),
    ("/private/var/db/timezone", true),
    ("/private/etc/localtime", false),
    ("/private/etc/services", false),
    ("/private/etc/hosts", false),
    ("/dev/null", false),
    ("/dev/urandom", false),
    ("/dev/random", false),
    // dyld opens the root directory; /etc, /var and /tmp are symlinks it resolves.
    ("/", false),
    ("/etc", false),
    ("/var", false),
    ("/tmp", false),
    // /bin/sh execs whichever shell this names.
    ("/private/var/select/sh", false),
];

pub struct Confinement {
    /// Readable and writable: the runtime directory.
    pub runtime_dir: PathBuf,
    /// The server binary.
    pub binary: PathBuf,
    /// More read-only directories: those of the libraries the binary loads, and any
    /// the caller adds (such as the sanitizer runtime an `@rpath` name resolves to).
    pub extra_read: Vec<PathBuf>,
    /// Listen only on localhost (true) or on any address.
    pub loopback: bool,
    pub ports: Vec<u16>,
    /// Programs the server may run, besides itself.
    pub programs: Vec<PathBuf>,
}

/// An SBPL string literal.
fn quote(path: &Path) -> String {
    let mut out = String::from("\"");
    for c in path.to_string_lossy().chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// A path as the sandbox sees it (symlinks resolved), keeping it if it cannot be
/// resolved.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

impl Confinement {
    /// The standard confinement for a server binary in `runtime_dir`.
    pub fn new(runtime_dir: &Path, binary: &Path, loopback: bool, port: u16) -> Confinement {
        let mut programs: Vec<PathBuf> = PROGRAMS.iter().map(PathBuf::from).collect();
        if let Ok(shell) = std::fs::read_link("/private/var/select/sh") {
            programs.push(shell);
        }
        Confinement {
            runtime_dir: real(runtime_dir),
            binary: real(binary),
            extra_read: library_dirs(binary),
            loopback,
            ports: vec![port, port + 1],
            programs,
        }
    }

    pub fn profile(&self) -> String {
        let mut read = vec![
            format!("(subpath {})", quote(&self.runtime_dir)),
            format!("(literal {})", quote(&self.binary)),
        ];
        for (path, tree) in SYSTEM_READ {
            let kind = if *tree { "subpath" } else { "literal" };
            read.push(format!("({kind} {})", quote(Path::new(path))));
        }
        for dir in &self.extra_read {
            read.push(format!("(subpath {})", quote(&real(dir))));
            // dyld opens the sanitizer runtime by the name the binary has for it, so
            // each symlink on that path must be readable too.
            for link in symlinks_on(dir) {
                read.push(format!("(literal {})", quote(&link)));
            }
        }
        let mut exec = vec![format!("(literal {})", quote(&self.binary))];
        for program in &self.programs {
            exec.push(format!("(literal {})", quote(program)));
            read.push(format!("(literal {})", quote(program)));
        }
        // Only stat(2) of the directories above the runtime directory, not their
        // contents: the sanitizer runtime checks each before writing its log there.
        let ancestors: Vec<String> = self
            .runtime_dir
            .ancestors()
            .skip(1)
            .map(|dir| format!("(literal {})", quote(dir)))
            .collect();
        let host = if self.loopback { "localhost" } else { "*" };
        let ports: Vec<String> = self
            .ports
            .iter()
            .map(|p| format!("(local ip \"{host}:{p}\")"))
            .collect();

        format!(
            "(version 1)\n\
             (deny default)\n\
             (allow process-fork)\n\
             (allow process-exec {exec})\n\
             (allow signal (target self))\n\
             (allow sysctl-read)\n\
             ; getservbyname and gethostbyaddr ask this daemon\n\
             (allow mach-lookup (global-name \"com.apple.system.opendirectoryd.libinfo\"))\n\
             (allow file-read* {read})\n\
             (allow file-read-metadata {ancestors})\n\
             (allow file-write* (subpath {dir}) (literal \"/dev/null\"))\n\
             (allow network-bind network-inbound {ports})\n",
            exec = exec.join(" "),
            read = read.join("\n  "),
            ancestors = ancestors.join(" "),
            dir = quote(&self.runtime_dir),
            ports = ports.join(" "),
        )
    }

    /// A command that runs `self.binary` with `args` inside the profile.
    pub fn command(&self) -> Command {
        let mut command = Command::new(SANDBOX_EXEC);
        command.arg("-p").arg(self.profile()).arg(&self.binary);
        command
    }
}

/// Directories of the non-system libraries `binary` loads (such as a sanitizer
/// runtime), as the binary names them, from `otool -L`.
fn library_dirs(binary: &Path) -> Vec<PathBuf> {
    let Ok(out) = Command::new("otool").arg("-L").arg(binary).output() else {
        return Vec::new();
    };
    let beside = binary.parent().unwrap_or(Path::new("/"));
    let mut dirs: Vec<PathBuf> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .filter_map(|line| line.trim().split(" (compatibility").next())
        .filter_map(|lib| {
            // A library found beside the binary (the time travel library): that file only.
            let relative = ["@loader_path/", "@executable_path/"]
                .iter()
                .find_map(|prefix| lib.strip_prefix(prefix));
            match relative {
                Some(name) => Some(beside.join(name)),
                None => {
                    let lib = Path::new(lib);
                    let system = lib.starts_with("/usr/lib") || lib.starts_with("/System");
                    (lib.is_absolute() && !system).then(|| lib.parent().map(Path::to_path_buf))?
                }
            }
        })
        .collect();
    dirs.dedup();
    dirs
}

/// The symlinks met while resolving `path`, including those inside link targets.
fn symlinks_on(path: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![path.to_path_buf()];
    // A bound, in case of a symlink loop.
    while let Some(path) = todo.pop().filter(|_| found.len() < 40) {
        let parts: Vec<_> = path.components().collect();
        let mut prefix = PathBuf::new();
        for (i, part) in parts.iter().enumerate() {
            prefix.push(part);
            if let Ok(target) = std::fs::read_link(&prefix) {
                let mut next = prefix.parent().unwrap_or(Path::new("/")).join(target);
                next.extend(&parts[i + 1..]);
                found.push(prefix);
                todo.push(next);
                break;
            }
        }
    }
    found
}

/// Whether confinement is available here.
pub fn available() -> bool {
    cfg!(target_os = "macos") && Path::new(SANDBOX_EXEC).is_file()
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::fs;
    use std::net::TcpListener;
    use std::process::Stdio;

    /// Run `sh -c script` confined as a server whose binary is /bin/sh. `cat`, `nc`
    /// and `sleep` are allowed too, so that a failure below comes from the file and
    /// network rules, not from being unable to run the tool.
    fn confined_sh(runtime: &Path, port: u16, script: &str) -> std::process::Output {
        let mut c = Confinement::new(runtime, Path::new("/bin/sh"), true, port);
        for tool in ["/bin/cat", "/bin/sleep", "/usr/bin/nc"] {
            c.programs.push(PathBuf::from(tool));
        }
        c.command()
            .arg("-c")
            .arg(script)
            .current_dir(runtime)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    #[test]
    fn writes_only_inside_the_runtime_dir_and_reads_no_private_files() {
        let tmp = TempDir::new("confine-files");
        let runtime = tmp.path().join("run");
        fs::create_dir(&runtime).unwrap();
        let outside = tmp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let secret = outside.join("secret");
        fs::write(&secret, "do not read").unwrap();

        let out = confined_sh(
            &runtime,
            6390,
            &format!(
                "echo inside > {inside} && echo wrote-inside; \
                 cat {inside} >/dev/null && echo read-inside; \
                 echo outside > {outfile} && echo wrote-outside; \
                 cat {secret} && echo read-secret; \
                 cat {ssh} >/dev/null 2>&1 && echo read-ssh; \
                 cp {inside} {copy} && echo cp-inside",
                inside = runtime.join("f").display(),
                outfile = outside.join("written").display(),
                secret = secret.display(),
                ssh = std::env::var("HOME").unwrap_or_default() + "/.ssh/known_hosts",
                copy = runtime.join("g").display(),
            ),
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("wrote-inside"), "{stdout}");
        assert!(stdout.contains("read-inside"), "cat itself works: {stdout}");
        assert!(
            stdout.contains("cp-inside"),
            "allowed shell-out works: {stdout}"
        );
        assert!(!stdout.contains("wrote-outside"), "{stdout}");
        assert!(!outside.join("written").exists());
        assert!(!stdout.contains("read-secret"), "{stdout}");
        assert!(!stdout.contains("read-ssh"), "{stdout}");
    }

    #[test]
    fn no_outbound_connections_and_no_other_ports() {
        let tmp = TempDir::new("confine-net");
        let runtime = tmp.path().join("run");
        fs::create_dir(&runtime).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let (own, other) = (6388, 6377);

        // The confined shell may not signal its children, so it leaves the listeners
        // running, detached from its output, and this test checks and stops them.
        let out = confined_sh(
            &runtime,
            own,
            &format!(
                "nc -z -w 2 127.0.0.1 {target} && echo connected; \
                 nc -l 127.0.0.1 {other} </dev/null >/dev/null 2>&1 & echo pid $!; \
                 nc -l 127.0.0.1 {own} </dev/null >/dev/null 2>&1 & echo pid $!; \
                 sleep 0.5"
            ),
        );
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let reachable = |port: u16| {
            std::net::TcpStream::connect_timeout(
                &(std::net::Ipv4Addr::LOCALHOST, port).into(),
                std::time::Duration::from_millis(500),
            )
            .is_ok()
        };
        let (own_open, other_open) = (reachable(own), reachable(other));
        for pid in stdout.lines().filter_map(|l| l.strip_prefix("pid ")) {
            let _ = Command::new("kill").arg(pid).status();
        }
        assert!(!stdout.contains("connected"), "{stdout}");
        assert!(listener.accept().is_err(), "no connection may arrive");
        assert!(!other_open, "bound a port outside the profile");
        assert!(own_open, "its own port works");
    }

    #[test]
    fn finds_symlinks_along_a_path_and_inside_their_targets() {
        let tmp = TempDir::new("confine-links");
        let real = fs::canonicalize(tmp.path()).unwrap();
        fs::create_dir_all(real.join("cellar/llvm-22/lib")).unwrap();
        std::os::unix::fs::symlink("cellar/llvm-22", real.join("opt-llvm")).unwrap();
        std::os::unix::fs::symlink(real.join("opt-llvm"), real.join("current")).unwrap();
        assert_eq!(
            symlinks_on(&real.join("current/lib")),
            [real.join("current"), real.join("opt-llvm")]
        );
        assert!(symlinks_on(&real.join("cellar/llvm-22/lib")).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_library_beside_the_binary_is_readable_by_its_own_path_only() {
        let tmp = TempDir::new("confine-loader");
        let dir = fs::canonicalize(tmp.path()).unwrap();
        fs::write(dir.join("lib.c"), "int lib_value(void) { return 7; }\n").unwrap();
        fs::write(
            dir.join("main.c"),
            "int lib_value(void);\nint main(void) { return lib_value() - 7; }\n",
        )
        .unwrap();
        let cc = |args: &[&str]| {
            let ok = Command::new("cc")
                .args(args)
                .current_dir(&dir)
                .status()
                .unwrap();
            assert!(ok.success(), "cc {args:?}");
        };
        cc(&[
            "-dynamiclib",
            "-install_name",
            "@loader_path/libt.dylib",
            "-o",
            "libt.dylib",
            "lib.c",
        ]);
        cc(&["-o", "server", "main.c", "libt.dylib"]);
        let binary = dir.join("server");
        assert_eq!(library_dirs(&binary), [dir.join("libt.dylib")]);
        // And the server starts confined, reading it.
        let runtime = dir.join("run");
        fs::create_dir(&runtime).unwrap();
        let mut confinement = Confinement::new(&runtime, &binary, true, 6386);
        let status = confinement.command().status().unwrap();
        assert!(status.success(), "{status}");
        // Control: without that rule, dyld cannot load it.
        confinement.extra_read.clear();
        let status = confinement
            .command()
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(!status.success(), "{status}");
    }

    #[test]
    fn profile_quotes_paths() {
        assert_eq!(quote(Path::new("/a \"b\"\\c")), "\"/a \\\"b\\\"\\\\c\"");
    }
}
