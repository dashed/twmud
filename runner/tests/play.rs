//! Players on the real server, through `tw serve` and its telnet port: a new character is
//! played, saved and found as it was after a restart, whether the next server has the C++
//! rules or those of rules/, and a returning character plays with `--no-passwords`.
//! They build the server and generate the saves, so they are ignored by default:
//!
//! ```sh
//! cargo test -p tw --test play -- --ignored
//! ```
//!
//! They listen on 6398 to 6401, or from `TW_PLAY_PORT` on. What an old character's session
//! shows is never printed whole: it names the host its player last came from.

#[path = "support/fresh_world.rs"]
mod fresh_world;
#[path = "support/older.rs"]
mod older;

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use older::OLD_CHARACTER;
use tw::saves::Whole;
use tw::telnet::{Parser, encode_input};

/// Far longer than anything here takes; reaching it means something hangs.
const PATIENCE: Duration = Duration::from_secs(60);

fn port(offset: u16) -> u16 {
    let base = std::env::var("TW_PLAY_PORT").map_or(6398, |p| p.parse().unwrap());
    base + offset
}

/// A separate runtime directory, kept for the restarts of the same test.
struct Runtime {
    tmp: PathBuf,
    port: u16,
}

impl Runtime {
    fn new(name: &str, port: u16) -> Runtime {
        let tmp = std::env::temp_dir().join(format!("tw-play-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        Runtime { tmp, port }
    }

    fn dir(&self) -> PathBuf {
        self.tmp.join("game")
    }

    /// Start `tw serve` and wait until it says the server is ready.
    fn serve(&self, args: &[&str]) -> Serve {
        let messages = self.tmp.join("tw.stderr");
        let mut tw = Command::new(env!("CARGO_BIN_EXE_tw"))
            .args(["serve", "--port", &self.port.to_string(), "--dir"])
            .arg(self.dir())
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(fs::File::create(&messages).unwrap())
            .spawn()
            .unwrap();
        let until = Instant::now() + Duration::from_secs(600);
        while !read(&messages).contains("server is ready on") {
            if let Some(status) = tw.try_wait().unwrap() {
                panic!(
                    "tw exited ({status}) before the server was ready:\n{}",
                    read(&messages)
                );
            }
            assert!(
                Instant::now() < until,
                "no server after 10 minutes:\n{}",
                read(&messages)
            );
            thread::sleep(Duration::from_millis(100));
        }
        Serve { tw, messages }
    }

    fn save(&self, name: &str) -> PathBuf {
        let lower = name.to_lowercase();
        self.dir()
            .join("lib/players.d")
            .join(&lower[..1])
            .join(lower)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        if !thread::panicking() {
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }
}

struct Serve {
    tw: Child,
    messages: PathBuf,
}

impl Serve {
    /// Ctrl-C, as in the terminal, and how tw ended. None if it has not after [`PATIENCE`].
    fn interrupt(&mut self) -> Option<ExitStatus> {
        if let Some(status) = self.tw.try_wait().unwrap() {
            return Some(status);
        }
        // SAFETY: kill(2) on our own child, which has not been waited for.
        unsafe { libc::kill(self.tw.id() as i32, libc::SIGINT) };
        let until = Instant::now() + PATIENCE;
        while Instant::now() < until {
            if let Some(status) = self.tw.try_wait().unwrap() {
                return Some(status);
            }
            thread::sleep(Duration::from_millis(50));
        }
        None
    }

    /// Every character is saved and tw exits with success.
    fn stop(mut self) {
        let status = self.interrupt();
        let messages = read(&self.messages);
        assert!(
            status.is_some_and(|s| s.success()),
            "tw ended with {status:?}:\n{messages}"
        );
        assert!(messages.contains("characters are saved"), "{messages}");
    }
}

impl Drop for Serve {
    /// Also after a failure: killed, tw would leave the server running.
    fn drop(&mut self) {
        if self.interrupt().is_none() {
            let _ = self.tw.kill();
            let _ = self.tw.wait();
        }
    }
}

fn read(path: &Path) -> String {
    String::from_utf8_lossy(&fs::read(path).unwrap_or_default()).into_owned()
}

/// Text as it reads, without carriage returns and colours.
fn plain(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes).replace('\r', "");
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("\x1b[") {
        out += &rest[..at];
        let after = &rest[at + 2..];
        rest = after.find('m').map_or("", |m| &after[m + 1..]);
    }
    out + rest
}

/// The line without the prompts in front of it: `> `, and before it `H:n `, `M:n ` and
/// `V:n ` for each of hit, mana and move points that is below its maximum
/// (mortal_prompt, comm.c).
fn after_prompts(line: &str) -> &str {
    let mut rest = line;
    loop {
        let mut next = rest;
        for points in ["H:", "M:", "V:"] {
            if let Some(after) = next.strip_prefix(points) {
                let digits =
                    after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                match after[digits..].strip_prefix(' ') {
                    Some(after) if digits > 0 => next = after,
                    _ => return rest,
                }
            }
        }
        match next.strip_prefix("> ") {
            Some(after) => rest = after,
            None => return rest,
        }
    }
}

#[test]
fn prompts_are_taken_off_the_front_of_a_line() {
    for (line, after) in [
        ("> Your aliases:", "Your aliases:"),
        ("H:17 V:142 > Your aliases:", "Your aliases:"),
        ("H:3 M:0 V:9 > > You are using:", "You are using:"),
        ("Your aliases:", "Your aliases:"),
        ("H:17 says hello", "H:17 says hello"),
        ("V: > x", "V: > x"),
    ] {
        assert_eq!(after_prompts(line), after, "{line:?}");
    }
}

/// A player at a telnet connection, who waits for each prompt before answering.
struct Player {
    stream: TcpStream,
    parser: Parser,
    unread: Vec<u8>,
    transcript: Vec<u8>,
    closed: bool,
    /// Lines that hold this text are left out when the session is shown.
    private: Option<&'static str>,
}

impl Player {
    fn connect(port: u16) -> Player {
        let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to the server");
        stream
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let mut player = Player {
            stream,
            parser: Parser::new(),
            unread: Vec::new(),
            transcript: Vec::new(),
            closed: false,
            private: None,
        };
        player.expect("wish to be known? ");
        player
    }

    fn send(&mut self, line: &str) {
        let line = format!("{line}\n");
        self.stream
            .write_all(&encode_input(line.as_bytes()))
            .unwrap();
    }

    fn poll(&mut self) {
        let mut buf = [0; 8192];
        match self.stream.read(&mut buf) {
            Ok(0) => self.closed = true,
            Ok(n) => {
                let out = self.parser.feed(&buf[..n]);
                self.unread.extend(&out.data);
                self.transcript.extend(&out.data);
                let _ = self.stream.write_all(&out.reply);
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) if e.kind() == ErrorKind::ConnectionReset => self.closed = true,
            Err(e) => panic!("receive: {e}"),
        }
    }

    /// Read until `text`, and return everything before it.
    fn expect(&mut self, text: &str) -> String {
        let until = Instant::now() + PATIENCE;
        loop {
            if let Some(at) = self
                .unread
                .windows(text.len())
                .position(|w| w == text.as_bytes())
            {
                let seen: Vec<u8> = self.unread.drain(..at + text.len()).collect();
                return plain(&seen[..at]);
            }
            assert!(
                !self.closed && Instant::now() < until,
                "no {text:?} ({}). The session:\n{}",
                if self.closed {
                    "connection closed"
                } else {
                    "timed out"
                },
                self.shown()
            );
            self.poll();
        }
    }

    /// Send a command in the game and return what it shows. A command that does not exist
    /// marks the end, because others in the room can show something, and a prompt, at any
    /// time.
    fn command(&mut self, line: &str) -> String {
        self.send(line);
        self.send("qqend");
        self.expect("Wanna try typing that again?")
    }

    /// The session so far, without private lines.
    fn shown(&self) -> String {
        plain(&self.transcript)
            .lines()
            .filter(|line| self.private.is_none_or(|p| !line.contains(p)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// From the game, leave it and disconnect.
    fn leave(&mut self) {
        self.send("quit");
        self.expect("Pick one: ");
        self.send("0");
        let until = Instant::now() + PATIENCE;
        while !self.closed {
            assert!(
                Instant::now() < until,
                "still connected after leaving the menu"
            );
            self.poll();
        }
    }

    /// From the menu into the game, up to its first prompt.
    fn enter(&mut self) {
        self.expect("Pick one: ");
        self.send("1");
        self.expect("> ");
    }

    /// What a character is and has, as `alias`, `score`, `inventory`, `equipment` and
    /// `look in bag` show it. Only their own lines count: others in the room act at any
    /// time. Carried items are sorted, because each login turns their order round.
    ///
    /// The armor class is left out. A login adds the dexterity bonus to the armor
    /// (reset_char, db.player.c:239), and `score` adds it again (act.info.c:2437), so after
    /// a login it counts twice; a new character has it once until its first login. With a
    /// dexterity of 15 or more the number shown changes, as from 18 to 17 in run
    /// 51214275671. That is the original game's, and is reported.
    fn state(&mut self) -> Vec<String> {
        let mut state = Vec::new();
        for command in ["alias", "score", "inventory", "equipment", "look in bag"] {
            let shown = self.command(command);
            let mut lines: Vec<String> = shown
                .lines()
                .map(after_prompts)
                .filter(|l| l.starts_with("You") || l.starts_with('[') || l.contains(": say "))
                .filter(|l| !l.starts_with("Your ac is"))
                .map(|l| match command {
                    "inventory" | "look in bag" => l.split_once("] ").map_or(l, |(_, item)| item),
                    _ => l,
                })
                .map(str::to_owned)
                .collect();
            if command != "equipment" {
                lines.sort();
            }
            state.push(format!("{command}:"));
            state.extend(lines);
        }
        state
    }
}

#[test]
#[ignore = "builds and runs the real server: cargo test -p tw --test play -- --ignored"]
fn a_new_character_is_found_as_it_was_after_a_restart() {
    let runtime = Runtime::new("new", port(0));
    fresh_world::create(&runtime.dir().join("lib"));
    let server = runtime.serve(&[]);
    let mut player = Player::connect(runtime.port);
    player.send("Ciplayer");
    // The first race, class and behaviour on offer.
    for (prompt, answer) in [
        ("(Y/N)? ", "y"),
        ("Give me a password for ", "secret1"),
        ("retype password: ", "secret1"),
        ("1) ", "1"),
        ("ale", "m"),
        ("Class:  ", "1"),
        ("Behavior:", "1"),
        ("Hit Enter", ""),
        ("PRESS RETURN: ", ""),
    ] {
        player.expect(prompt);
        player.send(answer);
    }
    player.enter();
    player.command("alias greet say Well met");
    assert!(player.command("greet").contains("You say 'Well met"));
    for command in ["wear helmet", "wear shield", "put bread bag"] {
        player.command(command);
    }
    assert!(player.command("save").contains("Saving."));
    let before = player.state();
    let has = |wanted: &[&str]| before.windows(wanted.len()).any(|w| w == wanted);
    assert!(
        has(&["Your aliases:", "greet: say Well met"]),
        "{before:#?}"
    );
    assert!(has(&["look in bag:", "a load of bread"]), "{before:#?}");
    assert!(
        before
            .iter()
            .any(|l| l.starts_with("[ 6] <worn on head>") && l.contains("helmet")),
        "{before:#?}"
    );
    player.leave();
    server.stop();

    // Once more, then with the rules of rules/, and back to the usual ones.
    for (rules, built) in [
        (&[][..], "normal"),
        (&["--rules", "rust"], "normal-rust"),
        (&["--rules", "cpp"], "normal"),
    ] {
        let saved = fs::read(runtime.save("Ciplayer")).unwrap();
        assert_eq!(tw::saves::check(&saved), Ok(()));
        let server = runtime.serve(rules);
        assert_eq!(
            read(&server.messages).contains("the rules in rules/ decide"),
            built == "normal-rust",
            "{}",
            read(&server.messages)
        );
        assert!(
            fs::read(runtime.save("Ciplayer")).unwrap() == saved,
            "tw changed the save before the server started"
        );
        let mut player = Player::connect(runtime.port);
        player.send("Ciplayer");
        player.expect("Password: ");
        player.send("secret1");
        player.expect("PRESS RETURN: ");
        player.send("");
        player.enter();
        let after = player.state();
        assert_eq!(
            before,
            after,
            "the character changed with {rules:?}. The session:\n{}",
            player.shown()
        );
        player.leave();
        server.stop();

        // The names of what counts the calls of each rule: the server has the rule that it was
        // built with, and nothing of the other.
        let server = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../build")
            .join(built)
            .join("thievesworld");
        let server = fs::read(server).unwrap();
        let has = |name: &[u8]| server.windows(name.len()).any(|bytes| bytes == name);
        assert_eq!(
            (has(b"cpp_position_calls"), has(b"RULES_POSITION_ANSWERS")),
            (built == "normal", built == "normal-rust"),
            "{built}"
        );
    }
}

#[test]
#[ignore = "builds and runs the real server: cargo test -p tw --test play -- --ignored"]
fn an_old_character_plays_without_its_password() {
    let runtime = Runtime::new("old", port(2));
    let lib = runtime.dir().join("lib");
    fresh_world::create(&lib);
    older::populate(&lib);
    let password = |save: Vec<u8>| {
        let save = Whole::read(save).unwrap();
        save.save().character.password.clone()
    };
    let old = password(fs::read(runtime.save(OLD_CHARACTER)).unwrap());
    assert!(!old.0.as_bytes().is_empty());
    let server = runtime.serve(&["--no-passwords"]);
    assert!(password(fs::read(runtime.save(OLD_CHARACTER)).unwrap()) == old);

    let mut player = Player::connect(runtime.port);
    player.private = Some("connected from");
    player.send(OLD_CHARACTER);
    let asked = player.expect("PRESS RETURN: ");
    assert!(
        !asked.contains("assword"),
        "asked for the password:\n{}",
        player.shown()
    );
    player.send("");
    player.enter();
    assert!(player.command("save").contains("Saving."));
    let score = player.command("score");
    assert!(
        score.contains(&format!("You are {OLD_CHARACTER} a level ")),
        "{}",
        player.shown()
    );
    // Confirm that the game rewrote the fixture before the character left.
    let saved = Whole::read(fs::read(runtime.save(OLD_CHARACTER)).unwrap()).unwrap();
    let written = &saved.save().character;
    let host = written.host.0.as_bytes();
    assert!(!host.is_empty() && host != older::LAST_HOST.as_bytes());
    assert!(written.password == old);
    player.leave();
    server.stop();

    // The host its player last came from must not reach the server's log either, which CI
    // keeps when a test fails.
    let host = plain(&player.transcript)
        .lines()
        .find_map(|l| l.split_once("Last connected from: "))
        .map(|(_, host)| host.trim().to_owned())
        .expect("the game names the host the character last came from");
    assert_eq!(host, older::LAST_HOST);
    let bytes = fs::read(runtime.dir().join("logs/server.log")).unwrap();
    let log = String::from_utf8_lossy(&bytes);
    assert!(
        !host.is_empty() && !log.contains(&host),
        "the server's log names the host the character last came from"
    );

    let save = fs::read(runtime.save(OLD_CHARACTER)).unwrap();
    assert_eq!(tw::saves::check(&save), Ok(()));
    // Not printed: a password hash.
    assert!(password(save) == old, "the password in the save changed");

    // Before it started the server, tw mended the two saves that came damaged.
    let out = Command::new(env!("CARGO_BIN_EXE_tw"))
        .arg("check-saves")
        .arg(runtime.dir().join("lib/players.d"))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{stdout}");
    for (name, count) in [("Kestrel", 58), ("Maple", 45)] {
        let repaired = Whole::read(fs::read(runtime.save(name)).unwrap()).unwrap();
        assert_eq!(repaired.save().items.len(), count);
    }
}

/// Recreate two historical cuts. The checker names both before recovery, and
/// `an_old_character_plays_without_its_password` checks both after it.
#[test]
fn check_saves_finds_the_two_damaged_historical_saves() {
    let runtime = Runtime::new("damaged", port(2));
    let lib = runtime.dir().join("lib");
    older::populate(&lib);
    let players = lib.join("players.d");
    let out = Command::new(env!("CARGO_BIN_EXE_tw"))
        .arg("check-saves")
        .arg(&players)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let bad: Vec<&str> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("BAD   "))
        .map(|l| l.split(':').next().unwrap())
        .collect();
    assert_eq!(bad, ["k/kestrel", "m/maple"], "{stdout}");
    assert!(stdout.contains("1391 saves, 1389 exact, 2 bad"), "{stdout}");
    assert_eq!(out.status.code(), Some(1), "{stdout}");
}
