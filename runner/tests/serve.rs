//! `tw serve` end to end, with scripts standing in for the C++ server.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Behaves like src/thievesworld as far as `tw` can tell: logs "Entering game loop",
/// reboots (exit 52) on its first run, and on SIGTERM shuts down with exit 0.
const FAKE_SERVER: &str = r#"#!/bin/sh
state="$TW_FAKE_STATE"
runs=$(( $(cat "$state/runs" 2>/dev/null || echo 0) + 1 ))
echo $runs > "$state/runs"
echo "$*" >> "$state/args"
trap 'echo "LOG: Received SIGTERM. Shutting down"; echo $runs > "$state/terminated"; exit 0' TERM
echo "LOG: Entering game loop."
[ $runs = 1 ] && exit 52
while :; do sleep 0.05; done
"#;

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// A scratch area with a runtime directory, a state directory outside it, and a
/// stand-in server; `tw serve` is started on it with `args`.
struct Setup {
    tmp: PathBuf,
    state: PathBuf,
    run: PathBuf,
}

impl Setup {
    fn new(name: &str, script: &str) -> Setup {
        let tmp = std::env::temp_dir().join(format!("tw-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (state, run) = (tmp.join("state"), tmp.join("run"));
        fs::create_dir_all(&state).unwrap();
        // An existing lib/ is used as is, so the repository's game data is not copied.
        fs::create_dir_all(run.join("lib/players.d")).unwrap();
        let fake = tmp.join("fake-server");
        fs::write(&fake, script).unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        Setup { tmp, state, run }
    }

    fn serve(&self, port: &str, args: &[&str]) -> Child {
        Command::new(env!("CARGO_BIN_EXE_tw"))
            .args(["serve", "--port", port, "--dir"])
            .arg(&self.run)
            .args(args)
            .env("TW_SERVER", self.tmp.join("fake-server"))
            .env("TW_FAKE_STATE", &self.state)
            .env("TW_EVENTS", self.tmp.join("events.jsonl"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(fs::File::create(self.tmp.join("tw.stderr")).unwrap())
            .spawn()
            .unwrap()
    }

    fn messages(&self) -> String {
        read(&self.tmp.join("tw.stderr"))
    }

    /// The TW_EVENTS log: each line's event name, with `run`, `exit`, `signal` or
    /// `reason` appended when present, e.g. `tw_reaps exit=52`.
    fn events(&self) -> Vec<String> {
        let field = |line: &str, name: &str| {
            let at = line.find(&format!("\"{name}\":"))? + name.len() + 3;
            let rest = &line[at..];
            let end = rest.find([',', '}']).unwrap_or(rest.len());
            Some(rest[..end].trim_matches('"').to_string())
        };
        read(&self.tmp.join("events.jsonl"))
            .lines()
            .map(|line| {
                let mut e = field(line, "event").unwrap();
                for extra in ["exit", "signal", "reason"] {
                    if let Some(v) = field(line, extra) {
                        e += &format!(" {extra}={v}");
                    }
                }
                e
            })
            .collect()
    }

    fn log(&self) -> String {
        read(&self.run.join("logs/server.log"))
    }

    /// Wait until `done`, failing at once, with tw's messages, if tw exits first.
    fn wait_for(
        &self,
        tw: &mut Child,
        what: &str,
        timeout: Duration,
        mut done: impl FnMut() -> bool,
    ) {
        let until = Instant::now() + timeout;
        while !done() {
            if let Some(status) = tw.try_wait().unwrap() {
                panic!(
                    "tw exited ({status}) while waiting for {what}. Its messages:\n{}",
                    self.messages()
                );
            }
            assert!(
                Instant::now() < until,
                "timed out waiting for {what}. tw's messages:\n{}",
                self.messages()
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn wait_exit(&self, tw: &mut Child, timeout: Duration) -> ExitStatus {
        let until = Instant::now() + timeout;
        loop {
            if let Some(status) = tw.try_wait().unwrap() {
                return status;
            }
            assert!(
                Instant::now() < until,
                "timed out waiting for tw to exit. Its messages:\n{}",
                self.messages()
            );
            thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.tmp);
    }
}

/// What Ctrl-C in the terminal does to tw (the server is in its own process group).
fn ctrl_c(tw: &Child) {
    let sent = Command::new("kill")
        .args(["-INT", &tw.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
}

#[test]
fn restarts_after_reboot_and_ctrl_c_stops_cleanly() {
    let setup = Setup::new("serve-restart", FAKE_SERVER);
    let (state, run) = (&setup.state, &setup.run);
    // The stand-in keeps its state outside the runtime directory and runs `cat`
    // and `sleep`, which confinement forbids.
    let mut tw = setup.serve("6391", &["--no-confine"]);

    let log = run.join("logs/server.log");
    setup.wait_for(
        &mut tw,
        "the second run to be ready",
        Duration::from_secs(15),
        // tw's own record that it saw the second run become ready.
        || {
            setup
                .events()
                .iter()
                .filter(|e| *e == "server_ready")
                .count()
                == 2
        },
    );

    ctrl_c(&tw);
    let status = setup.wait_exit(&mut tw, Duration::from_secs(10));

    let messages = setup.messages();
    assert!(status.success(), "tw failed:\n{messages}");
    assert_eq!(
        read(&state.join("terminated")).trim(),
        "2",
        "SIGTERM reached run 2"
    );
    let lib = fs::canonicalize(run.join("lib")).unwrap();
    let expected_args = format!("-a -b 127.0.0.1 -d {} 6391", lib.display());
    for (n, args) in read(&state.join("args")).lines().enumerate() {
        assert_eq!(args, expected_args, "arguments of run {}", n + 1);
    }
    assert!(read(&log).contains("Received SIGTERM"));
    assert!(messages.contains("rebooted"), "{messages}");
    assert_eq!(
        setup.events(),
        [
            "tw_starts",
            "server_starts",
            "server_ready",
            "tw_reaps exit=52",
            "tw_restarts",
            "server_starts",
            "server_ready",
            "tw_sends_term",
            "tw_reaps exit=0",
            "tw_exits"
        ]
    );
    assert!(messages.contains("characters are saved"), "{messages}");
}

#[test]
fn passwords_are_skipped_only_when_asked_and_only_on_this_machine() {
    for (args, passed) in [
        (&["--no-confine", "--no-passwords"][..], true),
        (&["--no-confine"], false),
    ] {
        let setup = Setup::new("no-passwords", FAKE_SERVER);
        let mut tw = setup.serve("6386", args);
        setup.wait_for(&mut tw, "the server", Duration::from_secs(20), || {
            !read(&setup.state.join("args")).is_empty()
        });
        ctrl_c(&tw);
        setup.wait_exit(&mut tw, Duration::from_secs(20));
        let given = read(&setup.state.join("args"));
        assert_eq!(given.split(' ').any(|arg| arg == "-n"), passed, "{given}");
        assert_eq!(
            setup.messages().contains("passwords are not asked for"),
            passed
        );
    }

    let setup = Setup::new("no-passwords-open", FAKE_SERVER);
    let mut tw = setup.serve("6386", &["--no-passwords", "--bind", "0.0.0.0"]);
    let status = setup.wait_exit(&mut tw, Duration::from_secs(20));
    assert!(!status.success());
    assert!(
        setup
            .messages()
            .contains("any machine that reaches 0.0.0.0"),
        "{}",
        setup.messages()
    );
    assert_eq!(read(&setup.state.join("args")), "", "the server started");
}

/// What was built elsewhere has the rules that it was built with, whatever is asked for here.
#[test]
fn rules_are_not_chosen_for_a_server_that_is_built_already() {
    let setup = Setup::new("rules", FAKE_SERVER);
    let mut tw = setup.serve("6383", &["--no-confine", "--rules", "rust"]);
    let status = setup.wait_exit(&mut tw, Duration::from_secs(20));
    assert!(!status.success());
    assert!(
        setup
            .messages()
            .contains("--rules rust is for a server that tw builds"),
        "{}",
        setup.messages()
    );
    assert_eq!(read(&setup.state.join("args")), "", "the server started");
}

/// Uses only shell builtins, so that what it cannot do is down to the confinement.
#[cfg(target_os = "macos")]
const CONFINED_SERVER: &str = r#"#!/bin/sh
echo here > inside && echo "LOG: wrote inside"
echo here > "$TW_FAKE_STATE/outside" 2>/dev/null && echo "LOG: wrote outside"
read secret < "$TW_FAKE_STATE/secret" 2>/dev/null && echo "LOG: read $secret"
echo "LOG: Entering game loop."
exit 0
"#;

#[cfg(target_os = "macos")]
#[test]
fn server_is_confined_to_its_runtime_directory() {
    let setup = Setup::new("serve-confined", CONFINED_SERVER);
    fs::write(setup.state.join("secret"), "the-secret\n").unwrap();
    let mut tw = setup.serve("6393", &[]);
    let status = setup.wait_exit(&mut tw, Duration::from_secs(15));

    let (messages, log) = (setup.messages(), setup.log());
    assert!(status.success(), "{messages}\n{log}");
    assert!(messages.contains("the server is confined"), "{messages}");
    assert!(log.contains("wrote inside"), "it ran, in logs/: {log}");
    assert!(setup.run.join("logs/inside").exists());
    assert!(!log.contains("wrote outside"), "{log}");
    assert!(!setup.state.join("outside").exists());
    assert!(!log.contains("the-secret"), "{log}");
}

/// Run 1 grows by about 80 MB a second and ignores SIGTERM; later runs stay small
/// and exit on SIGTERM.
const LEAKING_SERVER: &str = r#"#!/bin/sh
state="$TW_FAKE_STATE"
runs=$(( $(cat "$state/runs" 2>/dev/null || echo 0) + 1 ))
echo $runs > "$state/runs"
if [ $runs = 1 ]; then
  exec perl -e '$| = 1; $SIG{TERM} = "IGNORE"; print "LOG: Entering game loop.
";
    my @hoard; while (1) { push @hoard, "x" x (4 << 20); select(undef, undef, undef, 0.05) }'
fi
exec perl -e '$| = 1; $SIG{TERM} = sub { print "LOG: Received SIGTERM
"; exit 0 };
  print "LOG: Entering game loop.
"; sleep 1 while 1'
"#;

#[test]
fn memory_ceiling_stops_a_leaking_server_and_restarts_it() {
    let setup = Setup::new("serve-memory", LEAKING_SERVER);
    // perl is not among the programs confinement allows.
    let mut tw = setup.serve("6395", &["--no-confine", "--max-memory", "64M"]);
    setup.wait_for(
        &mut tw,
        "the second run to be ready",
        Duration::from_secs(40),
        || {
            setup
                .events()
                .iter()
                .filter(|e| *e == "server_ready")
                .count()
                == 2
        },
    );
    ctrl_c(&tw);
    let status = setup.wait_exit(&mut tw, Duration::from_secs(10));

    let (messages, log) = (setup.messages(), setup.log());
    assert!(status.success(), "{messages}");
    assert!(
        messages.contains("over the memory ceiling of 64.0 MiB"),
        "{messages}"
    );
    assert!(
        messages.contains("killing it (SIGKILL)"),
        "it ignored SIGTERM: {messages}"
    );
    assert!(
        messages.contains("restarting in"),
        "counted as a crash: {messages}"
    );
    assert!(
        log.contains("tw: server uses"),
        "the reason is in the server log: {log}"
    );
    assert!(
        log.contains("Received SIGTERM"),
        "run 2 was stopped normally: {log}"
    );
    let events = setup.events();
    assert_eq!(
        events[..6],
        [
            "tw_starts",
            "server_starts",
            "server_ready",
            "over_limit",
            "deadline reason=limit",
            "tw_reaps signal=9"
        ],
        "{events:?}"
    );
    assert_eq!(events[6], "tw_restarts");
    assert_eq!(events.last().unwrap(), "tw_exits");
    let samples = read(&setup.run.join("logs/footprint.tsv"));
    assert!(samples.lines().count() >= 3, "footprint samples: {samples}");
}

/// Ignores the stop request, as a server stuck outside its game loop would.
const STUCK_SERVER: &str = r#"#!/bin/sh
echo $$ > "$TW_FAKE_STATE/pid"
exec perl -e '$| = 1; $SIG{TERM} = "IGNORE"; print "LOG: Entering game loop.\n"; sleep 1 while 1'
"#;

#[test]
fn one_stop_signal_stops_a_stuck_server_by_the_deadline() {
    let setup = Setup::new("serve-stuck", STUCK_SERVER);
    let mut tw = setup.serve("6389", &["--no-confine"]);
    setup.wait_for(
        &mut tw,
        "the server to be ready",
        Duration::from_secs(15),
        || setup.events().iter().any(|e| e == "server_ready"),
    );
    // A closed terminal: one SIGHUP, and nobody to press Ctrl-C again.
    let sent = Command::new("kill")
        .args(["-HUP", &tw.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let status = setup.wait_exit(&mut tw, Duration::from_secs(45));

    let (messages, log) = (setup.messages(), setup.log());
    assert!(
        !status.success(),
        "a killed server is not a clean stop: {messages}"
    );
    assert!(messages.contains("did not stop within 30 s"), "{messages}");
    assert!(
        !messages.contains("stopped; characters are saved"),
        "{messages}"
    );
    assert!(
        log.contains("tw: server still running 30 s after it was asked to stop"),
        "{log}"
    );
    let pid = read(&setup.state.join("pid"));
    let alive = Command::new("kill")
        .args(["-0", pid.trim()])
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!alive.success(), "the server is gone");
    assert_eq!(
        setup.events(),
        [
            "tw_starts",
            "server_starts",
            "server_ready",
            "tw_sends_term",
            "deadline reason=stop",
            "tw_reaps signal=9",
            "tw_exits"
        ]
    );
}

/// A game loop like the MUD's, to be linked with the real time travel library: it logs the
/// ready marker, counts `+` in lib/count and answers with the count, and on SIGTERM exits 0.
#[cfg(target_os = "macos")]
const TINY_GAME: &str = r#"
#include <netinet/in.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

static void bye(int signal) { (void)signal; _exit(0); }

int main(int count, char **args)
{
    for (int i = 1; i < count; i++)
        if (strcmp(args[i], "-d") == 0 && chdir(args[i + 1]) < 0) return 1;
    signal(SIGTERM, bye);
    struct sockaddr_in here = {.sin_family = AF_INET, .sin_port = htons(atoi(args[count - 1]))};
    here.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    int door = socket(AF_INET, SOCK_STREAM, 0), yes = 1, player = -1, n = 0;
    setsockopt(door, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes);
    if (bind(door, (struct sockaddr *)&here, sizeof here) < 0 || listen(door, 5) < 0) return 2;
    printf("LOG: Entering game loop.\n");
    fflush(stdout);
    for (;;) {
        fd_set in;
        struct timeval none = {0, 0}, pulse = {0, 20000};
        FD_ZERO(&in);
        FD_SET(door, &in);
        if (player >= 0) FD_SET(player, &in);
        if (select(32, &in, NULL, NULL, &none) < 0) return 3;
        select(0, NULL, NULL, NULL, &pulse);
        if (FD_ISSET(door, &in)) {
            struct sockaddr_in from;
            socklen_t size = sizeof from;
            player = accept(door, (struct sockaddr *)&from, &size);
        } else if (player >= 0 && FD_ISSET(player, &in)) {
            char text[64];
            ssize_t got = read(player, text, sizeof text);
            if (got <= 0) {
                close(player);
                player = -1;
                continue;
            }
            if (text[0] == '+') {
                FILE *save = fopen("count", "w");
                fprintf(save, "%d", ++n);
                fclose(save);
            }
            write(player, text, snprintf(text, sizeof text, "%d\n", n));
        }
    }
}
"#;

#[cfg(target_os = "macos")]
#[test]
fn time_travel_rewinds_the_game_files_and_undoes_it() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};

    let setup = Setup::new("serve-timetravel", STUCK_SERVER);
    // The game, built as `tw build` builds the server: the library beside it.
    let cc = |args: &[&str]| {
        let status = Command::new("cc")
            .current_dir(&setup.tmp)
            .args(args)
            .status();
        assert!(status.unwrap().success(), "cc {args:?}");
    };
    let library = concat!(env!("CARGO_MANIFEST_DIR"), "/native/timetravel.c");
    cc(&[
        "-std=gnu11",
        "-dynamiclib",
        "-lc++",
        "-install_name",
        "@loader_path/libtwtime.dylib",
        "-o",
        "libtwtime.dylib",
        library,
    ]);
    fs::write(setup.tmp.join("game.c"), TINY_GAME).unwrap();
    fs::remove_file(setup.tmp.join("fake-server")).unwrap();
    let link = format!(
        "-Wl,-needed_library,{}",
        setup.tmp.join("libtwtime.dylib").display()
    );
    cc(&["-o", "fake-server", "game.c", &link]);

    // Confined, as it runs by default.
    let mut tw = setup.serve("6387", &["--time-travel", "--record"]);
    let timeline = setup.run.join("timeline");
    setup.wait_for(&mut tw, "a frozen copy", Duration::from_secs(20), || {
        fs::read_dir(&timeline).is_ok_and(|mut d| d.next().is_some())
    });
    let first = read(&setup.run.join("tw.lock"));

    let stream = TcpStream::connect(("127.0.0.1", 6387)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut player = BufReader::new(stream);
    writeln!(player.get_mut(), "+").unwrap();
    let mut answer = String::new();
    player.read_line(&mut answer).unwrap();
    assert_eq!(answer, "1\n");
    let count = setup.run.join("lib/count");
    assert_eq!(read(&count), "1");

    let tw_command = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_tw"))
            .args(args)
            .arg("--dir")
            .arg(&setup.run)
            .output()
            .unwrap()
    };
    // The copy was made before the `+`.
    thread::sleep(Duration::from_millis(1200));
    let listed = tw_command(&["timeline"]);
    assert!(listed.status.success(), "{listed:?}");
    let rewound = tw_command(&["rewind", "1s"]);
    assert!(
        rewound.status.success(),
        "{rewound:?}\n{}",
        setup.messages()
    );
    assert!(!count.exists(), "the files are those of the copy");
    setup.wait_for(
        &mut tw,
        "tw to record the new live server",
        Duration::from_secs(5),
        || read(&setup.run.join("tw.lock")) != first,
    );
    let undone = tw_command(&["rewind", "--undo"]);
    assert!(undone.status.success(), "{undone:?}");
    assert_eq!(read(&count), "1");
    drop(player);

    // A stop reaches the live server even when it is not tw's child, and no copy is left.
    Command::new("kill")
        .args(["-TERM", &tw.id().to_string()])
        .status()
        .unwrap();
    let status = setup.wait_exit(&mut tw, Duration::from_secs(20));
    let messages = setup.messages();
    assert!(status.success(), "{messages}");
    assert!(
        messages.contains("server stopped; characters are saved"),
        "{messages}"
    );
    assert!(
        TcpListener::bind(("127.0.0.1", 6387)).is_ok(),
        "a copy still listens"
    );
    assert!(
        fs::read_dir(setup.run.join("recordings")).is_ok_and(|mut d| d.next().is_some()),
        "the run was recorded"
    );
}
