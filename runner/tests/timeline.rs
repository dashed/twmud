//! Rewinding and replaying, with the real library in a tiny game: the MUD takes seconds to
//! build and start, and what is tested here is in the library and in `tw`.
#![cfg(target_os = "macos")]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use tw::replay::{self, LIBRARY, Recording, Stop};
use tw::timeline::{self, Process, Timeline, To};

/// The MUD's game loop: poll, sleep, new players, commands. `+` counts, and saves the count;
/// `w` writes three lines a moment apart, and notes which one failed; `!` crashes, in a pulse
/// that sends nothing; `q` says goodbye and ends the game; `x` ends it without a word; every
/// other line only asks for the count.
const GAME: &str = r#"
#include <netinet/in.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

static volatile sig_atomic_t stopping;

static void stop(int signal) { stopping = signal; }

/* Run the two halves of the game's pulse without opening a listening socket.
 * The recorder has already sampled pending signals when the sleep returns. */
static volatile sig_atomic_t interrupted;
static void interrupt(int signal) { interrupted = signal; }

static void two_pulses(const char *timing)
{
    signal(SIGINT, interrupt);
    for (int i = 0; i < 2; i++) {
        struct timeval instant = {0, 0};
        sigsetmask(sigmask(SIGTERM) | sigmask(SIGINT));
        if (i == 0 && strcmp(timing, "before") == 0) raise(SIGTERM);
        if (i == 0 && strcmp(timing, "both") == 0) raise(SIGINT);
        if (select(0, NULL, NULL, NULL, &instant) < 0) exit(3);
        if (i == 0 && (strcmp(timing, "after") == 0 || strcmp(timing, "both") == 0))
            raise(SIGTERM);
        sigsetmask(0);
        putchar('0' + (stopping == SIGTERM) + 2 * (interrupted == SIGINT));
    }
    putchar('\n');
    exit(0);
}

int main(int count, char **args)
{
    signal(SIGTERM, stop);
    signal(SIGPIPE, SIG_IGN);
    if (count == 3 && strcmp(args[1], "--pulses") == 0) two_pulses(args[2]);
    for (int i = 1; i < count; i++)
        if (strcmp(args[i], "-d") == 0 && chdir(args[i + 1]) < 0) return 1;
    struct sockaddr_in here = {.sin_family = AF_INET, .sin_port = htons(atoi(args[count - 1]))};
    here.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    int door = socket(AF_INET, SOCK_STREAM, 0), yes = 1, player = -1, n = 0;
    setsockopt(door, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes);
    if (bind(door, (struct sockaddr *)&here, sizeof here) < 0 || listen(door, 5) < 0) return 2;
    for (;;) {
        fd_set in;
        struct timeval none = {0, 0}, pulse = {0, 20000};
        FD_ZERO(&in);
        FD_SET(door, &in);
        if (player >= 0) FD_SET(player, &in);
        if (select(32, &in, NULL, NULL, &none) < 0) return 3;
        select(0, NULL, NULL, NULL, &pulse);
        if (stopping) return 52;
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
                n++;
                FILE *save = fopen("count", "w");
                fprintf(save, "%d", n);
                fclose(save);
            }
            if (text[0] == 'w') {
                for (int i = 0; i < 3; i++) {
                    if (i) usleep(100000);
                    if (write(player, "line\n", 5) < 0) {
                        FILE *note = fopen("failed", "w");
                        fprintf(note, "%d", i);
                        fclose(note);
                        close(player);
                        player = -1;
                        break;
                    }
                }
                if (player < 0) continue;
            }
            if (text[0] == '!') abort();
            if (text[0] == 'q') {
                write(player, "bye\n", 4);
                return 0;
            }
            if (text[0] == 'x') return 0;
            write(player, text, snprintf(text, sizeof text, "%d\n", n));
        }
    }
}
"#;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The game and the library beside it, as `tw` builds the server.
fn build(dir: &Path) -> PathBuf {
    let cc = |args: &[&str]| {
        let status = Command::new("cc").current_dir(dir).args(args).status();
        assert!(status.unwrap().success(), "cc {args:?}");
    };
    let library = concat!(env!("CARGO_MANIFEST_DIR"), "/native/timetravel.c");
    let name = format!("@loader_path/{LIBRARY}");
    cc(&[
        "-std=gnu11",
        "-dynamiclib",
        "-lc++",
        "-install_name",
        &name,
        "-o",
        LIBRARY,
        library,
    ]);
    fs::write(dir.join("game.c"), GAME).unwrap();
    let link = format!("-Wl,-needed_library,{}", dir.join(LIBRARY).display());
    cc(&["-o", "game", "game.c", &link]);
    dir.join("game")
}

/// A stop pending before the sample belongs to this pulse. One arriving between
/// the sample and delivery must wait for the next, even with another stop pending.
/// The replay gets no external signals. Only its recording can make it stop.
#[test]
fn a_stop_belongs_to_the_pulse_that_recorded_it() {
    let dir = Folder(std::env::temp_dir().join(format!("tw-pulses-{}", std::process::id())));
    fs::create_dir(&dir.0).unwrap();
    let game = build(&dir.0);
    for (when, want) in [
        ("none", "00"),
        ("before", "11"),
        ("after", "01"),
        ("both", "23"),
    ] {
        let path = dir.0.join(format!("{when}.rec"));
        let observe = |key: &str, inject: &str| {
            let out = Command::new(&game)
                .env(key, &path)
                .args(["--pulses", inject])
                .output()
                .unwrap();
            assert!(out.status.success(), "{when} {key}: {out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let live = observe("TW_RECORD", when);
        let replay = observe("TW_REPLAY", "none");
        assert_eq!(live, replay, "{when}: recording and replay disagree");
        assert_eq!(live, format!("{want}\n"), "{when}: wrong pulse");
    }
}

struct Player(BufReader<TcpStream>);

impl Player {
    fn connect(port: u16) -> Self {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        Self(BufReader::new(stream))
    }

    fn was_warned(&mut self) {
        let mut line = String::new();
        assert!(self.0.read_line(&mut line).unwrap() > 0, "disconnected");
        assert!(self.0.read_line(&mut line).unwrap() > 0, "disconnected");
        assert_eq!(
            line,
            "\r\n*** Time has gone back to before you connected. Connect again to play on. ***\r\n"
        );
    }

    /// The count that the game answers, after what it says about time.
    fn types(&mut self, line: &str) -> u32 {
        writeln!(self.0.get_mut(), "{line}").unwrap();
        loop {
            let mut answer = String::new();
            assert!(self.0.read_line(&mut answer).unwrap() > 0, "disconnected");
            if let Ok(n) = answer.trim().parse() {
                return n;
            }
            assert!(
                !answer.contains("Connect again to play on."),
                "unexpected warning: {answer:?}"
            );
        }
    }
}

struct Run {
    dir: PathBuf,
    timeline: Timeline,
    live: Process,
    group: u32,
    /// Holds the game's port.
    _port: fs::File,
}

/// The ports that these tests may give the game.
const PORTS: std::ops::Range<u16> = 6450..6500;

/// A port for the game that no other test takes while the file is open, in this run or in
/// another: each port has a lock file.
fn reserve_port() -> (u16, fs::File) {
    let locks = std::env::temp_dir().join("tw-timeline-ports");
    fs::create_dir_all(&locks).unwrap();
    for port in PORTS {
        let lock = fs::File::create(locks.join(port.to_string())).unwrap();
        if lock.try_lock().is_ok() && TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return (port, lock);
        }
    }
    panic!("no port is free in {PORTS:?}");
}

impl Run {
    fn go_on(&mut self, time: Duration) {
        let start = Instant::now();
        while start.elapsed() < time {
            self.timeline.tick(&mut self.live);
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// What `tw rewind` does, in the other terminal.
    fn rewind(&mut self, to: To) -> tw::error::Result<()> {
        let dir = self.dir.clone();
        let other = thread::spawn(move || timeline::rewind(&dir, to));
        while !other.is_finished() {
            self.go_on(Duration::from_millis(5));
        }
        other.join().unwrap().map(drop)
    }

    fn saved(&self) -> String {
        fs::read_to_string(self.dir.join("lib/count")).unwrap()
    }
}

/// Also when a test fails: no game and no copy is left behind.
impl Drop for Run {
    fn drop(&mut self) {
        self.live.signal(libc::SIGKILL);
        let start = Instant::now();
        while matches!(self.live.try_wait(), Ok(None)) && start.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(5));
        }
        let _ = self.timeline.end(&self.live, self.group);
    }
}

/// The game, recorded, with a copy every 200 ms, and a player who connected after the first.
fn start(name: &str) -> (Folder, Run, Player, u16) {
    let folder = Folder(std::env::temp_dir().join(format!("tw-{name}-{}", std::process::id())));
    fs::create_dir_all(folder.0.join("lib")).unwrap();
    fs::create_dir_all(folder.0.join("built")).unwrap();
    let dir = fs::canonicalize(&folder.0).unwrap();
    let game = build(&dir.join("built"));
    let lib = dir.join("lib");
    let (port, port_lock) = reserve_port();

    let mut timeline = Timeline::new(&dir, &lib, Duration::from_millis(200)).unwrap();
    let recording = Recording::begin(&dir, &lib, &game, &[]).unwrap();
    let mut command = Command::new(&game);
    command
        .arg("-d")
        .arg(&lib)
        .arg(port.to_string())
        .process_group(0);
    recording.attach(&mut command);
    timeline.attach(&mut command, Some(recording)).unwrap();
    let child = command.spawn().unwrap();
    timeline.spawned();
    let live = Process::started(child);
    let group = live.pid();
    let mut run = Run {
        dir: dir.clone(),
        timeline,
        live,
        group,
        _port: port_lock,
    };

    let start = Instant::now();
    while fs::read_dir(dir.join("timeline")).unwrap().count() == 0 {
        assert!(start.elapsed() < Duration::from_secs(20), "no copy");
        run.go_on(Duration::from_millis(10));
    }
    assert!(run.rewind(To::Undo).is_err(), "there is nothing to undo");
    (folder, run, Player::connect(port), port)
}

#[test]
fn rewinds_the_game_with_its_files_and_players_and_replays_it() {
    let (_folder, mut run, mut player, port) = start("timeline");
    let dir = run.dir.clone();
    let first = run.live.pid();
    assert_eq!(player.types("+"), 1);
    run.go_on(Duration::from_millis(1500));
    assert_eq!((player.types("+"), player.types("+")), (2, 3));

    // The same connection, the count in memory and the one on disk.
    run.rewind(To::Ago(Duration::from_secs(1))).unwrap();
    assert_ne!(run.live.pid(), first);
    assert_eq!((player.types("?"), run.saved().as_str()), (1, "1"));
    run.rewind(To::Undo).unwrap();
    assert_eq!(run.live.pid(), first);
    assert_eq!((player.types("?"), run.saved().as_str()), (3, "3"));
    run.rewind(To::Undo).unwrap();
    assert_eq!((player.types("+"), run.saved().as_str()), (2, "2"));

    // Too much memory: the copies go, and the undo last. The game goes on.
    let before = run.timeline.footprint();
    while run.timeline.shed() {}
    assert!(run.rewind(To::Undo).is_err(), "the undo is gone");
    assert_eq!(player.types("?"), 2);
    assert!(before > 0 && run.timeline.footprint() < before);

    // A crash in a server that is not our child. After it, nothing holds the port.
    run.go_on(Duration::from_millis(300));
    assert!(run.timeline.footprint() > 0);
    writeln!(player.0.get_mut(), "!").unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = run.live.try_wait().unwrap() {
            break status;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "it goes on");
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(status.signal(), Some(libc::SIGABRT));
    run.timeline.end(&run.live, run.group).unwrap();
    let left = fs::read_dir(dir.join("timeline")).unwrap().count();
    assert_eq!(left, 0, "the next server can make its copies at once");
    drop(player);
    let bound = Command::new("/usr/sbin/lsof")
        .args(["-t", &format!("-iTCP:{port}"), "-sTCP:LISTEN"])
        .output()
        .unwrap();
    assert!(bound.stdout.is_empty(), "a copy still listens");

    // Every part of the recording: before the rewind, and after each one.
    for part in ["1.1", "1.2", "1.3", "1.4"] {
        let ended = replay::run(&dir, Some(part), false, Stop::End, false).unwrap();
        assert_eq!(ended, std::process::ExitCode::SUCCESS, "{part}");
    }
    let log = fs::read_to_string(dir.join("replay/lib/count")).unwrap();
    assert_eq!(log, "2", "the files at the end of the last replay");
}

/// A rewind sets the game's clock back, so after an undo the copies of the line of time that
/// it left are of the same times as those of the line it returned to. A rewind after that
/// goes back on this line, never on the other.
#[test]
fn after_an_undo_a_rewind_stays_on_its_line_of_time() {
    let (_folder, mut run, mut player, port) = start("lines");
    assert_eq!(player.types("+"), 1);
    run.go_on(Duration::from_millis(1500));
    assert_eq!(player.types("+"), 2);
    run.go_on(Duration::from_millis(1500));

    // Back to 1, where another line of time counts to 4 at once, and makes copies of that.
    // `tw rewind` counts in whole seconds.
    run.rewind(To::Ago(Duration::from_secs(2))).unwrap();
    assert_eq!(player.types("?"), 1);
    for n in 2..=4 {
        assert_eq!(player.types("+"), n);
    }
    run.go_on(Duration::from_millis(1000));

    // Undone: 2 again, and the copies of 4 are older than this moment.
    run.rewind(To::Undo).unwrap();
    assert_eq!(player.types("?"), 2);
    run.go_on(Duration::from_millis(200));
    run.rewind(To::Ago(Duration::from_secs(2))).unwrap();
    let n = player.types("?");
    assert!(
        n <= 2,
        "went back to {n}, on the line of time that the undo left"
    );

    // Each game has a second visitor. They have the same number,
    // but neither was there when the games parted.
    let mut here = Player::connect(port);
    assert_eq!(here.types("?"), n);
    run.rewind(To::Undo).unwrap();
    let mut there = Player::connect(port);
    assert_eq!(there.types("?"), 2);
    run.rewind(To::Undo).unwrap();
    here.was_warned();
    assert_eq!(here.types("?"), n);
    run.rewind(To::Undo).unwrap();
    there.was_warned();
    assert_eq!(there.types("?"), 2);
}

/// The game crashes on `!` from a new connection, and the recording ends there.
fn crash(run: &mut Run, port: u16) {
    let mut last = TcpStream::connect(("127.0.0.1", port)).unwrap();
    run.go_on(Duration::from_millis(100));
    writeln!(last, "!").unwrap();
    let start = Instant::now();
    while run.live.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(5), "it goes on");
        run.go_on(Duration::from_millis(5));
    }
    run.timeline.end(&run.live, run.group).unwrap();
}

/// `tw replay 1 --dir` with the folder of `dir` named relative to where `tw` runs, as people
/// type it; the server runs in another folder, and must find the recording all the same.
/// Whether it succeeded, and what it said.
fn replay_from_beside(dir: &Path) -> (bool, String) {
    let replayed = Command::new(env!("CARGO_BIN_EXE_tw"))
        .current_dir(dir.parent().unwrap())
        .args(["replay", "1", "--dir"])
        .arg(dir.file_name().unwrap())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&replayed.stderr).into_owned();
    (replayed.status.success(), said)
}

/// A player hangs up, and of three lines in one pulse the first is written and the second
/// fails. The recording says which write failed, so the replay fails that one too, and not
/// the first. It ends in the same crash, whose pulse sends nothing and has a fingerprint all
/// the same.
#[test]
fn a_replay_fails_the_write_that_failed() {
    let (_folder, mut run, mut player, port) = start("dropped");
    let dir = run.dir.clone();
    writeln!(player.0.get_mut(), "w").unwrap();
    drop(player);
    run.go_on(Duration::from_millis(600));
    let failed = || fs::read_to_string(dir.join("lib/failed")).unwrap();
    assert_eq!(failed(), "1", "the second line failed");
    crash(&mut run, port);

    let part = dir.join("recordings/1/1.rec");
    let recording = fs::read(&part).unwrap();
    let entries = replay::entries(&recording).unwrap();
    let write = entries
        .iter()
        .find(|e| e.tag == b'X')
        .expect("a failed write");
    assert_eq!(recording[write.at.start + 1], 1, "one write before it");
    let last = entries.last().unwrap();
    assert_eq!(last.tag, b'H', "the crash's pulse has a fingerprint");

    let (ok, said) = replay_from_beside(&dir);
    assert!(ok, "{said}");
    assert!(
        said.contains("ended in the replay as well (signal: 6"),
        "{said}"
    );
    let failed = fs::read_to_string(dir.join("replay/lib/failed")).unwrap();
    assert_eq!(failed, "1", "the replay failed the same line");

    // Another fingerprint for the crash's pulse is noticed.
    let mut changed = recording.clone();
    changed[last.at.start + 1] ^= 1;
    fs::write(&part, &changed).unwrap();
    let (ok, said) = replay_from_beside(&dir);
    assert!(!ok && said.contains("did something else"), "{said}");
}

/// The game ends by itself, and its last pulse has a fingerprint. A replay where it ends
/// before the recording does, or never begins, failed.
#[test]
fn a_replay_that_ends_early_fails() {
    let (_folder, mut run, mut player, _) = start("early");
    let dir = run.dir.clone();
    assert_eq!(player.types("+"), 1);
    assert_eq!(player.types("+"), 2);
    writeln!(player.0.get_mut(), "q").unwrap();
    let mut said = String::new();
    std::io::Read::read_to_string(&mut player.0, &mut said).unwrap();
    assert!(said.ends_with("bye\n"), "{said}");
    let start = Instant::now();
    while run.live.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(5), "it goes on");
        run.go_on(Duration::from_millis(5));
    }
    run.timeline.end(&run.live, run.group).unwrap();
    let part = dir.join("recordings/1/1.rec");
    let recording = fs::read(&part).unwrap();
    let entries = replay::entries(&recording).unwrap();
    let last = entries.last().unwrap();
    assert_eq!(last.tag, b'H', "the last pulse has a fingerprint");
    let (ok, said) = replay_from_beside(&dir);
    assert!(ok, "{said}");
    assert!(
        said.contains("ended in the replay as well (exit status: 0"),
        "{said}"
    );

    // Another fingerprint for the last pulse is noticed.
    let mut changed = recording.clone();
    changed[last.at.start + 1] ^= 1;
    fs::write(&part, &changed).unwrap();
    let (ok, said) = replay_from_beside(&dir);
    assert!(!ok && said.contains("did something else"), "{said}");

    // The game ends at the first `+`, which the replay reads as `x`, and not at the end.
    let typed = entries.iter().find(|e| e.tag == b'R').unwrap();
    let plus = typed.at.start
        + recording[typed.at.clone()]
            .iter()
            .position(|&b| b == b'+')
            .unwrap();
    let mut changed = recording.clone();
    changed[plus] = b'x';
    fs::write(&part, &changed).unwrap();
    let (ok, said) = replay_from_beside(&dir);
    assert!(
        !ok && said.contains("the recording goes on to pulse"),
        "{said}"
    );

    // A server that cannot begin to replay.
    fs::write(&part, &recording).unwrap();
    fs::remove_file(dir.join("recordings/1").join(LIBRARY)).unwrap();
    let (ok, said) = replay_from_beside(&dir);
    assert!(!ok && said.contains("did not begin"), "{said}");
}
