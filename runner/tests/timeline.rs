//! Rewinding and replaying, with the real library in a tiny game: the MUD takes seconds to
//! build and start, and what is tested here is in the library and in `tw`.
#![cfg(target_os = "macos")]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use tw::replay::{self, LIBRARY, Recording, Stop};
use tw::timeline::{self, Process, Timeline, To};

/// The MUD's game loop: poll, sleep, new players, commands. `+` counts, and saves the count;
/// every other line only asks for it.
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

int main(int count, char **args)
{
    signal(SIGTERM, stop);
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
            if (text[0] == '!') abort();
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

struct Player(BufReader<TcpStream>);

impl Player {
    /// The count that the game answers, after what it says about time.
    fn types(&mut self, line: &str) -> u32 {
        writeln!(self.0.get_mut(), "{line}").unwrap();
        loop {
            let mut answer = String::new();
            assert!(self.0.read_line(&mut answer).unwrap() > 0, "disconnected");
            if let Ok(n) = answer.trim().parse() {
                return n;
            }
        }
    }
}

struct Run {
    dir: PathBuf,
    timeline: Timeline,
    live: Process,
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
        self.timeline.end();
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
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .unwrap()
        .port();

    let mut timeline = Timeline::new(&dir, &lib, Duration::from_millis(200)).unwrap();
    let recording = Recording::begin(&dir, &lib, &game).unwrap();
    let mut command = Command::new(&game);
    command.arg("-d").arg(&lib).arg(port.to_string());
    recording.attach(&mut command);
    timeline.attach(&mut command, Some(recording)).unwrap();
    let child = command.spawn().unwrap();
    timeline.spawned();
    let mut run = Run {
        dir: dir.clone(),
        timeline,
        live: Process::started(child),
    };

    let start = Instant::now();
    while fs::read_dir(dir.join("timeline")).unwrap().count() == 0 {
        assert!(start.elapsed() < Duration::from_secs(20), "no copy");
        run.go_on(Duration::from_millis(10));
    }
    assert!(run.rewind(To::Undo).is_err(), "there is nothing to undo");
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    (folder, run, Player(BufReader::new(stream)), port)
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
    run.timeline.end();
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
        let _ = replay::run(&dir, Some(part), Stop::End, false).unwrap();
    }
    let log = fs::read_to_string(dir.join("replay/lib/count")).unwrap();
    assert_eq!(log, "2", "the files at the end of the last replay");
}

/// A rewind sets the game's clock back, so after an undo the copies of the line of time that
/// it left are of the same times as those of the line it returned to. A rewind after that
/// goes back on this line, never on the other.
#[test]
fn after_an_undo_a_rewind_stays_on_its_line_of_time() {
    let (_folder, mut run, mut player, _) = start("lines");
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
}
