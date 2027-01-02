//! GMCP on the real server (compat/0063-gmcp.patch): the room a player is told of is the
//! room a god sees them in, through `tw web` as well; what the game hides from a mortal is
//! not sent; and a client that refuses GMCP gets what it got before, byte for byte. They
//! build the server and copy the game data, so they are ignored by default:
//!
//! ```sh
//! cargo test -p tw --test gmcp -- --ignored
//! ```
//!
//! They listen on 6570 to 6594, or from `TW_GMCP_PORT` on (each game on two ports: its own
//! and the next one, for `whod`). Their characters are new ones.

#[path = "support/fresh_world.rs"]
mod fresh_world;
#[cfg(target_os = "linux")]
#[path = "support/handoff.rs"]
mod handoff;
#[path = "support/program.rs"]
mod program;

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::{Message, WebSocket};
use tw::telnet::{Parser, encode_gmcp, encode_input};

/// Far longer than anything here takes; reaching it means something hangs.
const PATIENCE: Duration = Duration::from_secs(60);

const GOD: &str = "Gmwatcher";
const MORTAL: &str = "Gmwalker";
const SUPPORTS: &str = r#"Core.Supports.Set ["Char 1","Room 1"]"#;

/// Give each server its own listeners for the whole run. Waiting for another
/// world's walk to finish counts against the minute allowed for our own.
fn ports(count: u32) -> u16 {
    static NEXT: LazyLock<AtomicU32> = LazyLock::new(|| {
        let base: u16 = std::env::var("TW_GMCP_PORT").map_or(6570, |p| p.parse().unwrap());
        AtomicU32::new(base.into())
    });
    let first = NEXT.fetch_add(count, Ordering::Relaxed);
    assert!(first + count <= 65536, "not enough ports from TW_GMCP_PORT");
    first as u16
}

fn tw() -> Command {
    Command::new(env!("CARGO_BIN_EXE_tw"))
}

fn read(path: &Path) -> String {
    String::from_utf8_lossy(&fs::read(path).unwrap_or_default()).into_owned()
}

/// Only the world, a greeting and the characters created in this test.
struct Runtime {
    binary: Option<PathBuf>,
    tmp: PathBuf,
    port: u16,
}

impl Runtime {
    fn new(name: &str) -> Runtime {
        let tmp = std::env::temp_dir().join(format!("tw-gmcp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let runtime = Runtime {
            binary: None,
            tmp,
            port: ports(2), // game and whod
        };
        fresh_world::create(&runtime.dir().join("lib"));
        runtime
    }

    fn dir(&self) -> PathBuf {
        self.tmp.join("game")
    }

    fn serve(&self, args: &[&str]) -> Serve {
        let messages = self.tmp.join("tw.stderr");
        let mut command = tw();
        if let Some(binary) = &self.binary {
            command.env("TW_SERVER", binary);
        } else {
            // The reference walk always uses the patched C++ game.
            command.env_remove("TW_SERVER");
        }
        let tw = command
            .args(["serve", "--port", &self.port.to_string(), "--dir"])
            .arg(self.dir())
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(fs::File::create(&messages).unwrap())
            .spawn()
            .unwrap();
        let mut serve = Serve { tw, messages };
        let until = Instant::now() + Duration::from_secs(600);
        while !read(&serve.messages).contains("server is ready on") {
            let ended = serve.tw.try_wait().unwrap();
            assert!(
                ended.is_none() && Instant::now() < until,
                "no server ({ended:?}):\n{}",
                read(&serve.messages)
            );
            thread::sleep(Duration::from_millis(100));
        }
        if let Some(binary) = &self.binary {
            let from = format!("using {} from TW_SERVER", binary.display());
            assert!(read(&serve.messages).contains(&from), "expected {from}");
        }
        serve
    }

    /// A server with a god and a mortal, new characters both, to play without passwords.
    fn with_god(&self) -> Serve {
        self.with_god_in(|world| world)
    }

    /// The same, in a world that `change` made of the game's.
    fn with_god_in(&self, change: impl Fn(Vec<u8>) -> Vec<u8>) -> Serve {
        let server = self.serve(&["--no-passwords"]);
        for name in [GOD, MORTAL] {
            let mut player = Telnet::connect(self.port, false);
            player.create(name);
            player.leave();
        }
        server.stop();
        let made = tw()
            .args(["make-god", GOD, "--dir"])
            .arg(self.dir())
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let world = self.dir().join("lib/tinyworld.wld");
        fs::write(&world, change(fs::read(&world).unwrap())).unwrap();
        self.serve(&["--no-passwords"])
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
    fn interrupt(&mut self) -> bool {
        if self.tw.try_wait().unwrap().is_some() {
            return true;
        }
        // SAFETY: kill(2) on our own child, which has not been waited for.
        unsafe { libc::kill(self.tw.id() as i32, libc::SIGINT) };
        let until = Instant::now() + PATIENCE;
        while Instant::now() < until {
            if self.tw.try_wait().unwrap().is_some() {
                return true;
            }
            thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn stop(mut self) {
        assert!(self.interrupt(), "tw serve did not stop");
        let messages = read(&self.messages);
        assert!(messages.contains("characters are saved"), "{messages}");
    }
}

impl Drop for Serve {
    fn drop(&mut self) {
        if !self.interrupt() {
            let _ = self.tw.kill();
            let _ = self.tw.wait();
        }
    }
}

/// What a connection has been told: text, and GMCP messages as JSON.
#[derive(Default)]
struct Heard {
    unread: Vec<u8>,
    messages: Vec<(String, Value)>,
}

impl Heard {
    fn message(&mut self, message: &[u8]) {
        let text = std::str::from_utf8(message).expect("GMCP in UTF-8");
        let (name, body) = text.split_once(' ').unwrap_or((text, "null"));
        let body = serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {text:?}"));
        self.messages.push((name.to_owned(), body));
    }

    fn take_text(&mut self, text: &str) -> Option<String> {
        let at = self
            .unread
            .windows(text.len())
            .position(|w| w == text.as_bytes())?;
        let seen: Vec<u8> = self.unread.drain(..at + text.len()).collect();
        Some(String::from_utf8_lossy(&seen[..at]).replace('\r', ""))
    }

    fn last(&self, name: &str) -> Option<&Value> {
        self.messages
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, body)| body)
    }
}

/// A connection to the game that is read a little at a time.
trait Connection {
    /// Read what has arrived, if anything, into [`Connection::heard`].
    fn poll(&mut self);
    fn heard(&mut self) -> &mut Heard;
    /// Whether the other end has closed the connection.
    fn closed(&self) -> bool {
        false
    }

    /// Read until `text`, and return what came before it.
    fn expect(&mut self, text: &str) -> String {
        let until = Instant::now() + PATIENCE;
        loop {
            if let Some(seen) = self.heard().take_text(text) {
                return seen;
            }
            assert!(!self.closed() && Instant::now() < until, "no {text:?}");
            self.poll();
        }
    }

    /// Wait until the last message `name` is one that `wanted` accepts, and return it.
    fn latest(&mut self, name: &str, wanted: impl Fn(&Value) -> bool) -> Value {
        let until = Instant::now() + PATIENCE;
        loop {
            if let Some(body) = self.heard().last(name).filter(|b| wanted(b)) {
                return body.clone();
            }
            assert!(
                Instant::now() < until,
                "the last {name} is {:?}",
                self.heard().last(name)
            );
            self.poll();
        }
    }

    fn room(&mut self, wanted: impl Fn(&Value) -> bool) -> Value {
        self.latest("Room.Info", wanted)
    }
}

/// A telnet connection to the game, which takes GMCP or refuses it as `tw connect` does.
struct Telnet {
    stream: TcpStream,
    parser: Parser,
    heard: Heard,
    received: Vec<u8>,
    closed: bool,
}

impl Telnet {
    fn connect(port: u16, gmcp: bool) -> Telnet {
        let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to the server");
        stream
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let parser = if gmcp {
            Parser::with_gmcp()
        } else {
            Parser::new()
        };
        let mut player = Telnet {
            stream,
            parser,
            heard: Heard::default(),
            received: Vec::new(),
            closed: false,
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

    /// A command and what it shows, up to the answer to a command that does not exist.
    fn command(&mut self, line: &str) -> String {
        self.send(line);
        self.send("qqend");
        self.expect("Wanna try typing that again?")
    }

    fn create(&mut self, name: &str) {
        self.send(name);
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
            self.expect(prompt);
            self.send(answer);
        }
        self.enter();
    }

    /// An existing character, without its password.
    fn log_in(&mut self, name: &str) {
        self.send(name);
        self.expect("PRESS RETURN: ");
        self.send("");
        self.enter();
    }

    fn enter(&mut self) {
        self.expect("Pick one: ");
        self.send("1");
        self.expect("> ");
    }

    fn leave(&mut self) {
        self.send("quit");
        self.expect("Pick one: ");
        self.send("0");
        let until = Instant::now() + PATIENCE;
        while !self.closed {
            assert!(Instant::now() < until, "still connected after the menu's 0");
            self.poll();
        }
    }

    /// The room a god sees `name` in, from `where`.
    fn where_is(&mut self, name: &str) -> i64 {
        let shown = self.command(&format!("where {}", name.to_lowercase()));
        let line = shown
            .lines()
            .find(|l| l.contains(name) && l.contains('['))
            .unwrap_or_else(|| panic!("where shows {shown:?}"));
        let number = line.rsplit_once('[').unwrap().1.trim_end_matches(']');
        number.trim().parse().unwrap()
    }
}

impl Connection for Telnet {
    fn closed(&self) -> bool {
        self.closed
    }

    fn poll(&mut self) {
        let mut buf = [0; 8192];
        match self.stream.read(&mut buf) {
            Ok(0) => self.closed = true,
            Ok(n) => {
                self.received.extend(&buf[..n]);
                let out = self.parser.feed(&buf[..n]);
                self.heard.unread.extend(&out.data);
                for message in &out.gmcp {
                    self.heard.message(message);
                }
                let _ = self.stream.write_all(&out.reply);
                if out.gmcp_started {
                    self.stream
                        .write_all(&encode_gmcp(SUPPORTS.as_bytes()))
                        .unwrap();
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) if e.kind() == ErrorKind::ConnectionReset => self.closed = true,
            Err(e) => panic!("receive: {e}"),
        }
    }

    fn heard(&mut self) -> &mut Heard {
        &mut self.heard
    }
}

/// `tw web` and the page's end of its WebSocket.
struct Web {
    child: Child,
    address: String,
}

impl Web {
    fn start(game: &Runtime) -> Web {
        let port = ports(1);
        let mut child = tw()
            .args(["web", "--port", &port.to_string(), "--game-port"])
            .arg(game.port.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut out = child.stdout.take().unwrap();
        let mut line = Vec::new();
        let mut byte = [0];
        while out.read(&mut byte).unwrap() == 1 && byte[0] != b'\n' {
            line.push(byte[0]);
        }
        let address = String::from_utf8(line).unwrap();
        assert!(address.contains("/#k="), "tw web printed {address:?}");
        Web { child, address }
    }

    fn page(&self) -> Page {
        let (origin, key) = self.address.split_once("/#k=").unwrap();
        let mut request = format!("{}/ws?k={key}", origin.replace("http:", "ws:"))
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("Origin", HeaderValue::from_str(origin).unwrap());
        let host = origin.trim_start_matches("http://");
        let stream = TcpStream::connect(host).unwrap();
        // The answer to the request may take its time on a busy machine.
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let (socket, _) = tungstenite::client(request, stream).unwrap();
        socket
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        Page {
            socket,
            heard: Heard::default(),
        }
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Page {
    socket: WebSocket<TcpStream>,
    heard: Heard,
}

impl Page {
    fn send(&mut self, line: &str) {
        self.socket.send(Message::text(format!("L{line}"))).unwrap();
    }
}

impl Connection for Page {
    fn poll(&mut self) {
        match self.socket.read() {
            Ok(Message::Text(text)) => {
                let text = text.as_str();
                match text.split_at(1) {
                    ("T", body) => self.heard.unread.extend(body.chars().map(|c| c as u8)),
                    ("G", body) => self.heard.message(body.as_bytes()),
                    ("S", _) => self
                        .socket
                        .send(Message::text(format!("G{SUPPORTS}")))
                        .unwrap(),
                    ("X", why) => panic!("the game ended: {why}"),
                    _ => {}
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => panic!("the WebSocket: {e}"),
        }
    }

    fn heard(&mut self) -> &mut Heard {
        &mut self.heard
    }
}

#[test]
#[ignore = "builds and runs the real server: cargo test -p tw --test gmcp -- --ignored"]
fn the_page_is_told_the_room_a_god_sees_the_player_in() {
    watch_the_walk("room", None);
}

#[test]
#[ignore = "builds and runs the real server: cargo test -p tw --test gmcp -- --ignored"]
fn the_page_follows_the_player_on_the_rust_server() {
    watch_the_walk("rust-room", Some(game_binary()));
}

fn game_binary() -> PathBuf {
    static GAME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    GAME.get_or_init(|| program::build("server")).clone()
}

#[test]
#[ignore = "builds and runs both real servers: cargo test -p tw --test gmcp -- --ignored"]
fn worn_effects_and_hidden_items_follow_the_equipment_command() {
    for (name, binary) in [("gear-cpp", None), ("gear-rust", Some(game_binary()))] {
        let mut runtime = Runtime::new(name);
        runtime.binary = binary;
        // Give the starting helmet BLIND and HASTE in just this copy
        // of the world. The effects come from different sets of flags.
        let objects = runtime.dir().join("lib/tinyworld.obj");
        let mut bytes = fs::read(&objects).unwrap();
        assert!(bytes.starts_with(b"#1\nhelmet dwarven mining~"));
        let next = bytes.windows(4).position(|w| w == b"\n#2\n").unwrap() + 1;
        bytes.splice(next..next, b"A\n29 1\nA\n48 1\n".iter().copied());
        fs::write(objects, bytes).unwrap();
        let _server = runtime.serve(&[]);
        let mut player = Telnet::connect(runtime.port, true);
        player.create(MORTAL);
        let bare = player.latest("Char.Appearance", |_| true);
        player.command("wear helmet");
        let hidden = player.latest("Char.Appearance", |v| {
            v["equipment"].get("6") == Some(&Value::Null)
        });
        assert!(!hidden.to_string().contains("helmet"));
        // The helmet changes flags. It adds no spell or skill of its own.
        assert_eq!(hidden["effects"], bare["effects"]);
        assert_eq!(hidden["more"], bare["more"]);
        assert!(player.command("equipment").contains("Something"));
        let effects = player.command("affects");
        for word in ["BLIND", "HASTE"] {
            assert!(effects.contains(word), "{effects}");
            assert!(
                hidden["states"].as_array().unwrap().contains(&json!(word)),
                "{hidden}"
            );
        }
        player.command("remove 6");
        player.latest("Char.Appearance", |v| v == &bare);
    }
}

#[test]
#[ignore = "builds and runs both real servers: cargo test -p tw --test gmcp -- --ignored"]
fn effect_lines_change_when_a_skill_ends_and_truncate_only_between_lines() {
    use savefile::record::Effect;
    use tw::saves::Whole;

    const MANY: &str = "Gmcrowded";
    const LINES: usize = 161;
    let check = |name: &str, binary| {
        let mut runtime = Runtime::new(name);
        runtime.binary = binary;
        let first = runtime.serve(&["--no-passwords"]);
        for name in [MORTAL, MANY] {
            let mut player = Telnet::connect(runtime.port, false);
            player.create(name);
            player.leave();
        }
        first.stop();

        // Login reads the save in reverse and drops spells whose last hour
        // is over. Keep the fixture independent of spell success and timers.
        let under = |name: &str, spells: Vec<Effect>| {
            let path = runtime
                .dir()
                .join("lib/players.d/g")
                .join(name.to_lowercase());
            let mut save = Whole::read(fs::read(&path).unwrap())
                .unwrap()
                .save()
                .clone();
            save.character.effects.0 = spells;
            fs::write(path, Whole::of(save).unwrap().bytes()).unwrap();
        };
        let active = |spell| Effect {
            spell,
            duration: 12,
            ..Effect::default()
        };
        let meditate = Effect {
            flags: 1 << 29,
            ..active(131)
        };
        let expired = Effect {
            duration: 0,
            ..active(45)
        };
        under(
            MORTAL,
            vec![
                active(3),
                active(1),
                active(1),
                meditate,
                active(1),
                active(1),
                expired,
            ],
        );
        under(
            MANY,
            [1, 45]
                .into_iter()
                .cycle()
                .take(LINES)
                .map(active)
                .collect(),
        );

        let _server = runtime.serve(&["--no-passwords"]);
        let mut player = Telnet::connect(runtime.port, true);
        player.log_in(MORTAL);
        let before = player.latest("Char.Appearance", |_| true);
        let armor = json!({"name":"armor", "kind":"spell"});
        let bless = json!({"name":"bless", "kind":"spell"});
        let meditation = json!({"name":"meditate", "kind":"skill"});
        assert_eq!(before["effects"], json!([armor, meditation, armor, bless]));
        assert_eq!(before["more"], false);
        assert!(
            before["states"]
                .as_array()
                .unwrap()
                .contains(&json!("MEDITATE"))
        );
        let text = player.command("affects");
        assert!(
            text.contains(
                "Spell : 'armor'\nSkill : 'meditate'\nSpell : 'armor'\nSpell : 'bless'\n"
            ),
            "{text}"
        );
        assert!(!text.contains("sneak"));

        // Standing ends meditation and makes both runs of armor adjacent.
        player.command("sit");
        assert!(player.command("stand").contains("stop meditating"));
        let after = player.latest("Char.Appearance", |v| v != &before);
        assert_eq!(after["effects"], json!([armor, bless]));
        assert_eq!(after["more"], false);
        assert!(
            !after["states"]
                .as_array()
                .unwrap()
                .contains(&json!("MEDITATE"))
        );
        let text = player.command("affects");
        assert_eq!(text.matches("Spell : 'armor'").count(), 1, "{text}");
        assert!(!text.contains("meditate"));

        // A second body gets a prefix of *whole* entries and a continuation
        // indication. Both servers must cut the snapshot at the same place.
        let mut other = Telnet::connect(runtime.port, true);
        other.log_in(MANY);
        let crowded = other.latest("Char.Appearance", |_| true);
        let entries = crowded["effects"].as_array().unwrap();
        assert_eq!(crowded["more"], true);
        assert!((1..LINES).contains(&entries.len()));
        assert!(crowded.to_string().len() + b"Char.Appearance ".len() < 4096);
        let sneak = json!({"name":"sneak", "kind":"skill"});
        for (i, entry) in entries.iter().enumerate() {
            assert_eq!(entry, if i % 2 == 0 { &armor } else { &sneak });
        }
        crowded
    };
    assert_eq!(
        check("effects-cpp", None),
        check("effects-rust", Some(game_binary()))
    );
}

fn watch_the_walk(name: &str, binary: Option<PathBuf>) {
    let mut runtime = Runtime::new(name);
    runtime.binary = binary;
    let _server = runtime.with_god();
    let web = Web::start(&runtime);
    let mut god = Telnet::connect(runtime.port, false);
    god.log_in(GOD);

    let mut page = web.page();
    page.expect("wish to be known? ");
    page.send(MORTAL);
    page.expect("PRESS RETURN: ");
    page.send("");
    page.expect("Pick one: ");
    page.send("1");
    page.expect("> ");
    let start = page.room(|r| r["num"].is_i64());
    assert_eq!(start["num"], json!(god.where_is(MORTAL)), "{start}");
    let player = |page: &mut Page| {
        page.latest("Char.Name", |n| n == &json!({"name": MORTAL}));
        let vitals = page.latest("Char.Vitals", |_| true);
        for key in ["hp", "maxhp", "mana", "maxmana", "move", "maxmove"] {
            assert!(vitals[key].is_i64(), "{vitals}");
        }
    };
    player(&mut page);

    // Equipment alone changes a panel. Only what is actually worn
    // should travel, never the contents of the backpack.
    let bare = page.latest("Char.Appearance", |_| true);
    assert!(bare["equipment"].is_object(), "{bare}");
    assert!(bare["equipment"].get("6").is_none());
    assert!(bare["states"].is_array());
    assert!(bare["effects"].is_array());
    assert_eq!(bare["more"], false);
    page.send("wear helmet");
    let worn = page.latest("Char.Appearance", |v| v["equipment"]["6"].is_string());
    let name = worn["equipment"]["6"].as_str().unwrap();
    assert!(name.contains("helmet"), "{worn}");
    assert!(!worn.to_string().contains("bread"));
    page.send("equipment");
    page.expect(name);
    page.send("remove helmet");
    page.latest("Char.Appearance", |v| v["equipment"] == bare["equipment"]);

    // Walking: each room is told once the player is in it, and it is where the god sees them.
    for step in [
        "down", "down", "north", "north", "south", "south", "east", "west", "south",
    ] {
        let from = page.room(|_| true);
        let to = from["exits"][&step[..1]]["to"]
            .as_i64()
            .unwrap_or_else(|| panic!("no way {step}: {from}"));
        page.send(step);
        let room = page.room(|r| r["num"] == json!(to));
        if to == 3005 {
            // Fountain Square is a city sector, but marked indoors. Check
            // both pieces against what a player actually reads.
            assert_eq!(room["terrain"], json!({"type": "city", "outdoors": false}));
            assert!(room.get("sky").is_none(), "{room}");
            page.send("terrain");
            page.expect("The terrain of this indoor area is city.");
        }
        assert_eq!(
            god.where_is(MORTAL),
            to,
            "{step} from {}: {room}",
            from["num"]
        );
    }

    // Moved by someone else: transferred by the god.
    god.command("goto 3001");
    god.command(&format!("transfer {}", MORTAL.to_lowercase()));
    let destination = page.room(|r| r["num"] == json!(3001));
    assert_eq!(
        destination["terrain"],
        json!({"type": "inside", "outdoors": false})
    );
    assert_eq!(god.where_is(MORTAL), 3001);

    // Wait for the room to see the loss before opening a fresh page.
    // The new connection has not seen any of the earlier panels.
    page.socket.close(None).unwrap();
    drop(page);
    god.expect("has lost his link.");
    let mut back = web.page();
    back.expect("wish to be known? ");
    back.send(MORTAL);
    back.expect("Reconnecting.");
    god.expect("has reconnected.");
    let here = back.room(|r| r["num"].is_i64());
    assert_eq!(here["num"], destination["num"]);
    assert_eq!(here["terrain"], destination["terrain"]);
    assert_eq!(here["num"], json!(god.where_is(MORTAL)));
    player(&mut back);
}

#[test]
#[ignore = "builds and runs the real server: cargo test -p tw --test gmcp -- --ignored"]
fn what_the_game_hides_from_a_mortal_is_not_sent() {
    let runtime = Runtime::new("hidden");
    let _server = runtime.with_god();
    let mut god = Telnet::connect(runtime.port, true);
    god.log_in(GOD);
    let mut mortal = Telnet::connect(runtime.port, true);
    mortal.log_in(MORTAL);
    mortal.room(|r| r["num"].is_i64());
    mortal.command("wear helmet");
    let worn = mortal.latest("Char.Appearance", |v| v["equipment"]["6"].is_string());
    // The god brings the mortal to a room, and is told of the room in full.
    let bring = |god: &mut Telnet, room: i64| {
        god.command(&format!("at {room} transfer {}", MORTAL.to_lowercase()));
        god.command(&format!("goto {room}"));
        god.room(|r| r["num"] == json!(room))
    };

    // Both clients see the sky over the hills, never the sky of a destination.
    let hills = bring(&mut god, 1901);
    let outdoors = mortal.room(|r| r["num"] == json!(1901));
    assert_eq!(outdoors["sky"], hills["sky"]);
    assert!(matches!(
        outdoors["sky"]["light"].as_str(),
        Some("dawn" | "day" | "dusk" | "night")
    ));
    assert!(matches!(
        outdoors["sky"]["weather"].as_str(),
        Some("clear" | "cloudy" | "rain" | "snow" | "storm" | "blizzard")
    ));
    assert!(
        outdoors["exits"]
            .as_object()
            .unwrap()
            .values()
            .all(|exit| exit.get("sky").is_none())
    );

    // A dark room: nothing of it, as `look` shows nothing.
    let seen = bring(&mut god, 111);
    assert_eq!(seen["name"], json!("Darkened Hallway"));
    assert_eq!(
        mortal.room(|r| r.get("name").is_none()),
        json!({"num": null})
    );

    // IS_LIGHT (equipment) and IS_DARK (the room) are independent.
    // Even here the player may see things they wear by daylight.
    let text = mortal.command("equipment");
    let gear = mortal.latest("Char.Appearance", |_| true);
    let helmet = &worn["equipment"]["6"];
    if text.contains(helmet.as_str().unwrap()) {
        assert_eq!(&gear["equipment"]["6"], helmet);
    } else {
        assert!(text.contains("Something"), "{text}");
        assert_eq!(gear["equipment"].get("6"), Some(&Value::Null));
    }

    // Doors: someone in the game may have opened or closed one, so the god sets each first,
    // and the mortal's room is awaited in any state but the one before.

    // A secret door, closed: no exit at all. The god is told of it.
    bring(&mut god, 451);
    god.command("close symbollic");
    let seen = god.room(|r| r["num"] == json!(451) && r["exits"]["n"]["closed"] == json!(true));
    assert_eq!(
        seen["exits"]["n"],
        json!({"to": 452, "door": "symbollic", "closed": true})
    );
    let room = mortal.room(|r| {
        r["num"] == json!(451)
            && (!r["exits"]["n"].is_object() || r["exits"]["n"]["closed"] == json!(true))
    });
    assert_eq!(room["exits"], json!({"s": {"to": 450}}), "{room}");

    // A closed door with a name: the door, not where it leads.
    let seen = bring(&mut god, 30740);
    assert_eq!(seen["exits"]["e"]["to"], json!(30716));
    god.command("close door");
    let room =
        mortal.room(|r| r["num"] == json!(30740) && r["exits"]["e"]["closed"] == json!(true));
    assert_eq!(room["name"], json!("Inside \"Zhdsrqv\""));
    assert_eq!(
        room["exits"]["e"],
        json!({"door": "door", "closed": true}),
        "{room}"
    );

    // A door closed by someone else, and opened again.
    bring(&mut god, 1802);
    god.command("open trapdoor");
    let open = mortal.room(|r| r["num"] == json!(1802) && r["exits"]["d"]["closed"].is_null());
    assert_eq!(open["exits"]["d"], json!({"to": 3005, "door": "trapdoor"}));
    god.command("close trapdoor");
    let closed = mortal.room(|r| r["exits"]["d"]["closed"] == json!(true));
    assert_eq!(
        closed["exits"]["d"],
        json!({"door": "trapdoor", "closed": true})
    );
    god.command("open trapdoor");
    mortal.room(|r| r["exits"]["d"]["to"] == json!(3005));

    // A maze, whose rooms look alike: no number for the room, nor for the maze around it.
    let seen = bring(&mut god, 2738);
    assert_eq!(seen["name"], json!("A maze of side Streets"));
    assert!(seen["terrain"].is_object(), "{seen}");
    let room = mortal.room(|r| r["name"] == json!("A maze of side Streets"));
    assert_eq!(room["num"], json!(null), "{room}");
    assert!(room.get("terrain").is_none(), "{room}");
    assert!(room.get("sky").is_none(), "{room}");
    assert_eq!(
        room["exits"],
        json!({"n": {}, "e": {}, "s": {"to": 2722}, "w": {}}),
        "{room}"
    );

    // Asleep: nothing; awake again: the room.
    bring(&mut god, 3001);
    mortal.room(|r| r["num"] == json!(3001));
    mortal.command("sleep");
    mortal.room(|r| r.get("name").is_none());
    mortal.command("wake");
    mortal.room(|r| r["num"] == json!(3001));

    // A name with a line break in it reaches the god whole.
    let room = bring(&mut god, 33249);
    assert_eq!(room["name"], json!("1\n\rA Dark and Wet Passage"));
}

/// Char.Died comes with every death, after the Room.Info of the room it happened in, and with
/// nothing else that leads to the menu (spec/death.spock).
#[test]
#[ignore = "builds and runs the real server: cargo test -p tw --test gmcp -- --ignored"]
fn a_death_is_told_with_its_room() {
    const PORTAL: i64 = 3001;
    // One of the world's two death traps. No exit leads there, so the test digs one.
    const TRAP: i64 = 2634;
    let runtime = Runtime::new("death");
    let _server = runtime.with_god_in(|world| {
        let find = |text: &str, from: usize| {
            from + world[from..]
                .windows(text.len())
                .position(|w| w == text.as_bytes())
                .unwrap()
        };
        let end = find("\nS\n", find(&format!("\n#{PORTAL}\n"), 0)) + 1;
        let hole = format!("D2\n~\n~\n0 -1 {TRAP}\n");
        [&world[..end], hole.as_bytes(), &world[end..]].concat()
    });
    let mut god = Telnet::connect(runtime.port, true);
    god.log_in(GOD);
    let mut mortal = Telnet::connect(runtime.port, true);
    mortal.log_in(MORTAL);
    let bring = |god: &mut Telnet, mortal: &mut Telnet, room: i64| {
        god.command(&format!("at {room} transfer {}", MORTAL.to_lowercase()));
        mortal.room(|r| r["num"] == json!(room));
        mortal.heard.messages.clear();
    };
    // What the player was told on the way to the menu, but for their hit points.
    let told = |mortal: &mut Telnet| -> Vec<(String, Value)> {
        mortal.expect("Pick one: ");
        mortal
            .heard
            .messages
            .drain(..)
            .filter(|(name, _)| name != "Char.Vitals")
            .collect()
    };
    let rooms = |told: &[(String, Value)]| -> Vec<(String, Value)> {
        told.iter()
            .map(|(name, body)| (name.clone(), body["num"].clone()))
            .collect()
    };
    let is = |name: &str, num: i64| (name.to_owned(), json!(num));

    // A trap kills in the pulse in which the player walks in.
    bring(&mut god, &mut mortal, PORTAL);
    mortal.send("south");
    let trap = told(&mut mortal);
    assert_eq!(
        rooms(&trap),
        [is("Room.Info", TRAP), is("Char.Died", TRAP)],
        "{trap:?}"
    );

    // A fight, with somebody who is asleep and so sees no room.
    mortal.send("1");
    mortal.expect("> ");
    bring(&mut god, &mut mortal, PORTAL);
    mortal.command("sleep");
    mortal.room(|r| r.get("name").is_none());
    mortal.heard.messages.clear();
    god.command(&format!("goto {PORTAL}"));
    god.send(&format!("kill {}", MORTAL.to_lowercase()));
    let fight = told(&mut mortal);
    assert_eq!(
        rooms(&fight).last(),
        Some(&is("Char.Died", PORTAL)),
        "{fight:?}"
    );

    // Who quits did not die, whatever they type ahead.
    mortal.send("1");
    mortal.expect("> ");
    mortal.heard.messages.clear();
    mortal.send("quit");
    mortal.send("3");
    let quit = told(&mut mortal);
    assert!(quit.iter().all(|(name, _)| name != "Char.Died"), "{quit:?}");
}

#[test]
#[ignore = "builds and runs the real server: cargo test -p tw --test gmcp -- --ignored"]
fn telnet_commands_in_odd_places_are_taken_out_of_what_is_typed() {
    let runtime = Runtime::new("input");
    let _server = runtime.serve(&["--no-passwords"]);
    let mut player = Telnet::connect(runtime.port, false);
    player.create("Gmodd");
    let raw = |player: &mut Telnet, parts: &[&[u8]]| {
        for part in parts {
            player.stream.write_all(part).unwrap();
        }
    };
    // In one line: a NOP, a long subnegotiation of another option, a 255, and options
    // the server does not answer.
    let long = [&[255, 250, 24][..], &[b'x'; 5000], &[255, 240]].concat();
    raw(
        &mut player,
        &[
            b"say hi",
            &[255, 241],
            b" th",
            &long,
            b"ere",
            &[255, 255],
            &[255, 253, b'A'],
            b"\r\n",
        ],
    );
    player.send("qqend");
    let said = player.expect("Wanna try typing that again?");
    assert!(said.contains("You say 'hi there'"), "{said}");
    // A GMCP message cut between two reads.
    raw(&mut player, &[b"say one ", &[255, 250, 201], b"Core.Hel"]);
    thread::sleep(Duration::from_millis(600));
    raw(&mut player, &[b"lo {}", &[255, 240], b"two\r\n"]);
    player.send("qqend");
    let said = player.expect("Wanna try typing that again?");
    assert!(said.contains("You say 'one two'"), "{said}");
    assert!(player.heard.messages.is_empty());
}

/// Telnet commands leave nothing in the input buffer, so a client can send them without end.
/// The game must still turn to the others.
#[test]
#[ignore = "builds and runs the real server: cargo test -p tw --test gmcp -- --ignored"]
fn endless_telnet_commands_do_not_hold_up_the_others() {
    let runtime = Runtime::new("flood");
    let _server = runtime.serve(&["--no-passwords"]);
    let mut player = Telnet::connect(runtime.port, false);
    player.create("Gmpatient");
    // Subnegotiations that never end, on several connections with two writers each, so that
    // there is always more to read on one of them.
    let floods: Vec<TcpStream> = (0..8)
        .map(|_| {
            let mut flood = TcpStream::connect(("127.0.0.1", runtime.port)).unwrap();
            flood
                .set_write_timeout(Some(Duration::from_millis(200)))
                .unwrap();
            flood.write_all(&[255, 250, 24]).unwrap();
            flood
        })
        .collect();
    let more = [b'x'; 256 * 1024];
    let stop = AtomicBool::new(false);
    let answered = thread::scope(|scope| {
        for mut flood in floods.iter().chain(&floods) {
            let (stop, more) = (&stop, &more);
            scope.spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = flood.write(more);
                }
            });
        }
        thread::sleep(Duration::from_millis(500));
        // Each line takes a pulse or two, a quarter of a second each.
        let until = Instant::now() + Duration::from_secs(10);
        let mut answered = 0;
        while answered < 3 && Instant::now() < until {
            player.send("qqend");
            let heard = |p: &mut Telnet| p.heard.take_text("Wanna try typing that again?");
            while heard(&mut player).is_none() && Instant::now() < until {
                player.poll();
            }
            answered += usize::from(Instant::now() < until);
        }
        stop.store(true, Ordering::Relaxed);
        answered
    });
    assert_eq!(
        answered, 3,
        "answers in 10 seconds beside a client that floods"
    );
}

/// Recording and replaying need macOS (runner/native/timetravel.c).
#[cfg(target_os = "macos")]
mod refused {
    use super::*;

    /// Both stubs use the same freshly built objects, apart from the one for GMCP.
    /// Keep the build private so a previous run or another test cannot supply either binary.
    fn build_stubs(dir: &Path) -> (PathBuf, PathBuf) {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        fs::create_dir(dir).unwrap();
        fs::create_dir(dir.join("lib")).unwrap();
        for part in ["src", "compat", "runner/native"] {
            fs::create_dir_all(dir.join(part).parent().unwrap()).unwrap();
            let copied = Command::new("cp")
                .arg("-R")
                .arg(repo.join(part))
                .arg(dir.join(part))
                .status()
                .unwrap();
            assert!(copied.success(), "copy {part}");
        }
        fs::File::create_new(dir.join("compat/9999-gmcp-stubs.patch"))
            .unwrap()
            .write_all(include_bytes!("support/gmcp-stubs.patch"))
            .unwrap();
        let built = tw().arg("build").current_dir(dir).output().unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let build = dir.join("build/normal");
        // Neither link may have had the real GMCP implementation available.
        assert!(!build.join("stage/gmcp.o").try_exists().unwrap());
        (build.join("thievesworld"), build.join("stage/without"))
    }

    /// Replay the recording in `run` with `server` in place of the one that recorded it.
    fn replays_with(run: &Path, server: &Path) -> Result<(), String> {
        fs::copy(server, run.join("recordings/1/server")).unwrap();
        let out = tw().args(["replay", "--dir"]).arg(run).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        if out.status.success() {
            assert!(
                said.contains("the server ended in the replay as well"),
                "{said}"
            );
            Ok(())
        } else {
            Err(said)
        }
    }

    #[test]
    #[ignore = "builds and runs the real server: cargo test -p tw --test gmcp -- --ignored"]
    fn a_client_that_refuses_gmcp_gets_what_it_got_before() {
        let runtime = Runtime::new("refused");
        let server = runtime.serve(&["--record"]);
        let mut player = Telnet::connect(runtime.port, false);
        player.create("Gmrefuser");
        for line in [
            "look",
            "down",
            "down",
            "north",
            "say hello",
            "score",
            "who",
            "south",
        ] {
            player.command(line);
        }
        player.leave();
        server.stop();
        assert!(player.heard.messages.is_empty());
        // The only telnet the server sent is the offer, then echo off and on for the password.
        let iac: Vec<&[u8]> = player.received.windows(3).filter(|w| w[0] == 255).collect();
        assert_eq!(iac[0], [255, 251, 201]);
        assert!(iac[1..].iter().all(|w| w[2] == 1), "{iac:?}");

        let run = runtime.dir();
        let recorded = runtime.tmp.join("recorded-server");
        fs::copy(run.join("recordings/1/server"), &recorded).unwrap();
        let (offer, none) = build_stubs(&runtime.tmp.join("stubs"));

        assert_eq!(replays_with(&run, &recorded), Ok(()));
        // Byte for byte what the server without GMCP sends, but for the offer...
        assert_eq!(replays_with(&run, &offer), Ok(()));
        // ...which the replay would find missing.
        let without = replays_with(&run, &none).unwrap_err();
        assert!(
            without.contains("the replay did something else than the recording at pulse"),
            "{without}"
        );
    }
}
