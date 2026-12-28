//! From a step that the spec rejects to a server that stops just before it: `tw serve
//! --record`, `tw replay` with the file recorder, `spock_trace`, and `tw replay --at`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::play::{NAMES, Session, characters, sessions};
use crate::save_trace::{next_second, spec, trace_with_events};
use crate::side_by_side;
use crate::supervisor::tw;
use conformance::asked::Asked;
use conformance::compile::{self, Build};
use conformance::playable::{PASSWORD, now};
use conformance::server::{Client, Ports, World};
use conformance::{fileops, repo};
use ephyra::Source;
use serde_json::{Value, json};
use tw::telnet::Parser;

mod host;

const NAME: &str = "propreplay";

/// A `tw` command that works on `world`, and what it says.
struct Tw {
    child: Child,
    said: PathBuf,
}

impl Tw {
    fn run(world: &World, label: &str, adjust: impl FnOnce(&mut Command)) -> Tw {
        Tw::start(world, label, None, adjust)
    }

    /// With `confined`, `tw` and what it starts can write only in `world`, and start only
    /// themselves, `confined` and what a save needs: `tw` does not confine a server that
    /// loads a library.
    fn start(
        world: &World,
        label: &str,
        confined: Option<&Path>,
        adjust: impl FnOnce(&mut Command),
    ) -> Tw {
        Tw::launch(&tw(), world, label, confined, adjust)
    }

    fn launch(
        launcher: &Path,
        world: &World,
        label: &str,
        confined: Option<&Path>,
        adjust: impl FnOnce(&mut Command),
    ) -> Tw {
        let said = world.root.join(label);
        let file = File::create(&said).unwrap();
        let mut command = Command::new(launcher);
        adjust(&mut command);
        command.arg("--dir").arg(&world.root);
        if let Some(server) = confined {
            command = confine(world, command, server);
        }
        command
            .current_dir(repo())
            .stdin(Stdio::null())
            .stdout(file.try_clone().unwrap())
            .stderr(file);
        let child = command.spawn().expect("start tw");
        Tw { child, said }
    }

    fn said(&self) -> String {
        fs::read_to_string(&self.said).unwrap()
    }

    fn wait_until_it_says(&mut self, text: &str) {
        self.wait_for_mentions(text, 1);
    }

    fn wait_for_mentions(&mut self, text: &str, count: usize) {
        let start = Instant::now();
        loop {
            // A second launcher can report the lock and exit between polls.
            // If it has ended, read what it wrote right up to the end.
            let ended = self.child.try_wait().unwrap();
            let said = self.said();
            if said.matches(text).count() >= count {
                return;
            }
            assert!(
                ended.is_none() && start.elapsed() < Duration::from_secs(40),
                "tw never said {text:?} ({ended:?}):\n{said}"
            );
            sleep(Duration::from_millis(20));
        }
    }

    fn interrupt(&self) {
        // SAFETY: our own child, which has not been waited for.
        unsafe { libc::kill(self.child.id() as i32, libc::SIGINT) };
    }

    fn ends_well(mut self) -> String {
        let status = self.child.wait().unwrap();
        assert!(status.success(), "{status}:\n{}", self.said());
        self.said()
    }
}

/// A test that fails leaves no `tw` running, nor the server that it started: asked to stop,
/// `tw` stops it.
impl Drop for Tw {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            self.interrupt();
            let start = Instant::now();
            while let Ok(None) = self.child.try_wait() {
                if start.elapsed() > Duration::from_secs(30) {
                    let _ = self.child.kill();
                }
                sleep(Duration::from_millis(20));
            }
        }
    }
}

/// The lock belongs to this supervisor. Look at what its child is actually running.
fn check_server(world: &World, supervisor: &Tw, expected: &Path) -> i32 {
    let record = fs::read_to_string(world.root.join(tw::runtime::LOCK_FILE)).unwrap();
    let mut ids = record.lines();
    assert_eq!(ids.next().unwrap(), format!("tw {}", supervisor.child.id()));
    let pid: i32 = ids
        .next()
        .unwrap()
        .strip_prefix("server ")
        .unwrap()
        .parse()
        .unwrap();
    assert!(pid > 0 && ids.next().is_none());
    #[cfg(target_os = "linux")]
    let path = fs::read_link(format!("/proc/{pid}/exe")).unwrap();
    #[cfg(target_os = "macos")]
    let path = crate::timeline::program(pid).expect("the running game");
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    assert_eq!(
        path.canonicalize().unwrap(),
        expected.canonicalize().unwrap()
    );
    pid
}

/// The game that takes the command and its replacement run with ordinary
/// clocks. Only the synthetic god inside this temporary world asks to stop.
#[test]
fn a_reboot_replaces_only_the_game() {
    use conformance::playable::plain_character;
    use conformance::save::Save;

    const PLAYER: &str = "propann";
    const GOD: &str = "propgod";
    let binaries = [
        compile::server(Build::Normal),
        crate::supervisor::game_binary(),
    ];
    for binary in binaries {
        let world = World::for_client("reboot");
        for name in [PLAYER, GOD] {
            let mut player = plain_character(name);
            player.home = crate::gmcp::SQUARE as i32;
            player.in_room = player.home;
            player.flags = 0;
            player.conditions = [0, 24, 24];
            player.aliases.clear();
            if name == GOD {
                player.trust = 9;
                player.god_info = [1, 1 << 15]; // GCMD_SHUTDOWN
                player.log_flags = 0;
            }
            fs::write(world.save_path(name), player.encode()).unwrap();
        }
        let ports = Ports::reserve();
        let log = world.root.join("reboot.jsonl");
        let mut serve = Tw::run(&world, "serve", |cmd| {
            cmd.args(["serve", "--port", &ports.first.to_string()])
                .env("TW_SERVER", &binary)
                .env("TW_EVENTS", &log);
        });
        let launcher = serve.child.id();
        let enter = || {
            let login = |mut client: Client, name: &str| {
                client.log_in(name, PASSWORD);
                client.enter_game();
                client
            };
            let ann = Client::connect(ports.first).unwrap();
            let god = Client::connect(ports.first).unwrap();
            std::thread::scope(|scope| {
                let other = scope.spawn(|| login(god, GOD));
                (login(ann, PLAYER), other.join().unwrap())
            })
        };
        let saved = |word: &str| {
            let bytes = fs::read(world.save_path(PLAYER)).unwrap();
            let player = Save::decode(&bytes).unwrap();
            let expected = (b"ferry".to_vec(), word.as_bytes().to_vec());
            assert_eq!(player.aliases, [expected]);
        };

        serve.wait_until_it_says("server is ready on");
        let first = check_server(&world, &serve, &binary);
        let (mut ann, mut god) = enter();
        ann.send("alias ferry say out");
        ann.send("alias");
        ann.expect("ferry: say out");
        god.send("shutdown reboot");
        serve.wait_until_it_says("server rebooted from inside the game");
        serve.wait_for_mentions("server is ready on", 2);
        let second = check_server(&world, &serve, &binary);
        assert_ne!(first, second);
        assert!(world.log().contains("Reboot by Propgod."));
        saved("say out");

        let (mut ann, mut god) = enter();
        ann.send("alias");
        ann.expect("ferry: say out");
        ann.send("alias ferry say back");
        ann.send("alias");
        ann.expect("ferry: say back");
        god.send("shutdown");
        serve.wait_until_it_says("server shut down from inside the game (exit status 0)");
        serve.ends_well();
        assert!(world.log().contains("Shutdown by Propgod."));
        saved("say back");
        crate::supervisor::rebooted(&log, launcher, first, second);
        world.delete();
    }
}

/// The ordinary binaries trade places on one disposable world. One client
/// asks for GMCP, one declines. Both play through a save and the next boot.
#[test]
fn two_players_keep_their_coins_across_servers() {
    use crate::gmcp::{SQUARE, first_panels, wait_for_room};
    use conformance::playable::plain_character;
    use conformance::save::Save;
    let rust = crate::supervisor::game_binary();
    let cpp = compile::server(Build::Normal);
    let world = World::for_client("two-players");
    const NAMES: [&str; 2] = ["propann", "propbob"];
    for name in NAMES {
        let mut player = plain_character(name);
        player.home = SQUARE as i32;
        player.in_room = player.home;
        player.flags = 0;
        player.conditions = [0, 24, 24];
        player.points.gold = 500;
        fs::write(world.save_path(name), player.encode()).unwrap();
    }
    let files = || NAMES.map(|name| fs::read(world.save_path(name)).unwrap());
    let portfolios = || files().map(|bytes| Save::decode(&bytes).unwrap().points.gold);
    let [giver, recipient] = NAMES.map(|name| world.save_path(name));
    let [before, _] = files();
    let players = world.lib().join("players.d");
    let kept = players.join(format!(".giving-kept-save-{}-{}", NAMES[0], NAMES[1]));
    let staged = players.join(".incoming");
    let link = giver.with_extension("giving");
    let settled = || {
        machine::install::ready(&world.lib()).unwrap();
        for path in [&kept, &staged, &link] {
            assert!(!path.try_exists().unwrap());
        }
    };
    let mut interrupted = None;
    let order = [(&rust, "server"), (&cpp, "thievesworld"), (&rust, "server")];
    for (round, (binary, name)) in order.iter().copied().enumerate() {
        assert!(binary.ends_with(name), "{}", binary.display());
        let ports = Ports::reserve();
        let launch = |command: &mut Command, game: &Path| {
            command
                .args(["serve", "--port", &ports.first.to_string()])
                .env("TW_SERVER", game);
        };
        let events = world.root.join(format!("play-{round}.jsonl"));
        let mut serve = Tw::run(&world, "serve", |cmd| {
            launch(cmd, binary);
            #[cfg(target_os = "macos")]
            if round == 0 {
                cmd.arg("--record");
            } else if round + 1 == order.len() {
                cmd.arg("--time-travel");
            }
            cmd.env("TW_EVENTS", &events);
        });
        let launcher = serve.child.id();
        serve.wait_until_it_says("server is ready");
        let owner = check_server(&world, &serve, binary);
        #[cfg(target_os = "macos")]
        if round + 1 == order.len() {
            let mut list = Tw::run(&world, "moments", |cmd| {
                cmd.arg("timeline");
            });
            list.wait_until_it_says(" ago");
            list.ends_well();
            assert!(!world.root.join("recordings/2").try_exists().unwrap());
        }
        settled();
        if let Some(expected) = interrupted.take() {
            // The gift has to be complete before anybody logs in.
            assert!(files() == expected, "the gift changed at startup");
        }
        // Try the same game as before, and each replacement before the handoff.
        let again = (round == 0).then_some(binary);
        let replacement = order.get(round + 1).map(|&(next, _)| next);
        for next in again.into_iter().chain(replacement) {
            let saved = files();
            let mut other = Tw::run(&world, "other", |cmd| launch(cmd, next));
            other.wait_until_it_says(&format!(
                "is in use: another tw (pid {}) is using it",
                serve.child.id()
            ));
            assert!(!other.child.wait().unwrap().success());
            assert_eq!(check_server(&world, &serve, binary), owner);
            assert!(files() == saved, "a refused launch changed the players");
            settled();
        }
        let mut ann = Client::open(ports.first, Parser::with_gmcp()).unwrap();
        ann.log_in(NAMES[0], PASSWORD);
        ann.enter_game();
        let mut bob = Client::watching_refusal(ports.first).unwrap();
        bob.log_in(NAMES[1], PASSWORD);
        bob.enter_game();
        wait_for_room(&mut ann, SQUARE);
        // No one visits WHO. It must already be closed, before the stop.
        // The launcher appends each game to this same file.
        let log = fs::read(world.root.join("logs/server.log")).unwrap();
        let log = String::from_utf8_lossy(&log);
        let notices: Vec<_> = log
            .lines()
            .filter_map(|line| line.rsplit_once(" :: ").map(|(_, text)| text))
            .filter(|text| {
                text.starts_with("WHOD port ")
                    || *text == "Player authorization turned off."
                    || *text == "WizLock engaged"
            })
            .collect();
        assert_eq!(
            notices,
            [
                "Player authorization turned off.",
                "WHOD port opened.",
                "WHOD port closed."
            ]
            .repeat(round + 1)
        );
        ann.send("give 17 coins propbob");
        ann.expect("Ok.");
        bob.expect(" gives you 17 gold coins.");

        // Both saves are due at the end of give. A shutdown also saves
        // everybody, so check the transfer now and again after the stop.
        let paid = 17 * (round as i32 + 1);
        let balances = [500 - paid, 500 + paid];
        ann.send("gold");
        bob.send("gold");
        ann.expect(&format!("You carry {} gold", balances[0]));
        assert_eq!(first_panels(&ann, "Propann")["num"], SQUARE);
        bob.expect(&format!("You carry {} gold", balances[1]));
        assert_eq!(portfolios(), balances);
        assert!(bob.heard_no_panels());
        let given = (round == 0).then(files);
        if round + 1 == order.len() {
            // The final ordinary Rust executable, with the real clock
            // and launcher, must also follow one full generated walk.
            let _ = crate::login::walk(&world, || Client::connect(ports.first).unwrap(), 0);
        }
        serve.interrupt();
        let stopped = serve.ends_well();
        crate::supervisor::played(&events, launcher, owner);
        assert!(!stopped.contains("starting the server (run "), "{stopped}");
        assert_eq!(portfolios(), balances);
        #[cfg(target_os = "macos")]
        if round == 0 {
            // A whole game with recording alone, before the next game
            // has a chance to change the two balances.
            let mut replay = Tw::run(&world, "paid", |cmd| {
                cmd.args(["replay", "1"]);
            });
            replay.wait_until_it_says("reached the end of the recording");
            replay.ends_well();
            for name in NAMES {
                let saved = world.save_path(name);
                let file = saved.strip_prefix(world.lib()).unwrap();
                let played = world.root.join("replay/lib").join(file);
                assert!(fs::read(played).unwrap() == fs::read(saved).unwrap());
            }
        }
        if let Some(given) = given {
            // Recreate the cut after the recipient was installed. Use the
            // two in-game files, before the final saves on a clean stop.
            let _lock = tw::runtime::DirLock::acquire(&world.root).unwrap();
            settled();
            fs::write(&giver, &before).unwrap();
            fs::write(&kept, &given[0]).unwrap();
            fs::hard_link(&kept, &link).unwrap();
            fs::write(&recipient, &given[1]).unwrap();
            fs::hard_link(&recipient, &staged).unwrap();
            assert_eq!(portfolios(), [500, balances[1]]);
            assert!(machine::install::ready(&world.lib()).is_err());
            interrupted = Some(given);
        }
    }
    assert!(interrupted.is_none());
    world.delete();
}

/// Replay the recording with the file recorder in the server. `broken` is the operation
/// before which the save that was there is moved away.
fn replay(world: &World, label: &str, broken: Option<usize>, at: Option<u64>) -> (Tw, PathBuf) {
    let log = world.root.join(format!("{label}.fileops"));
    let run = Tw::run(world, label, |command| {
        command
            .arg("replay")
            .env("TW_REPLAY_INSERT", fileops::library())
            .env("FILEOPS_LOG", &log)
            .env("FILEOPS_WATCH", format!("p/{NAME}"));
        if let Some(n) = broken {
            command.env("FILEOPS_BREAK", n.to_string());
        }
        if let Some(pulse) = at {
            command.args(["--at", &pulse.to_string()]);
        }
    });
    (run, log)
}

/// The operations in a log, after a first event that says there was no character yet.
fn events(log: &Path) -> Vec<Value> {
    let none = json!({"live": null, "tmp": null, "bak": null, "god": null});
    let start = json!({"op": "start", "name": NAME, "files": none});
    [vec![start], fileops::read(log)].concat()
}

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "macOS only: tw's time travel library (runner/native/timetravel.c) uses dyld's __interpose"
)]
fn a_replay_stops_before_the_step_that_the_spec_rejects() {
    let world = World::new("replay");
    let ports = Ports::reserve();
    let mut serve = Tw::run(&world, "serve", |command| {
        command
            .args(["serve", "--record", "--port", &ports.first.to_string()])
            .env("TW_SERVER", compile::server(Build::Normal));
    });
    serve.wait_until_it_says("server is ready");
    let mut client = Client::connect(ports.first).expect("connect");
    client.create(NAME, PASSWORD);
    client.send("1");
    client.expect("watch your back!");
    for _ in 0..2 {
        next_second();
        client.send("save");
        client.expect("Saving.");
    }
    next_second();
    serve.interrupt();
    serve.ends_well();

    // The game as it was: every step is allowed.
    let (whole, log) = replay(&world, "whole", None, None);
    whole.ends_well();
    let good = events(&log);
    let (trace, _) = trace_with_events(&good, false);
    spec("trace_fixed").assert_conforms(&trace);

    // The same game, in which one save goes wrong.
    let renames = good.iter().filter(|e| e["op"] == "rename");
    let renames: Vec<u64> = renames.map(|e| e["n"].as_u64().unwrap()).collect();
    assert!(renames.len() > 3, "{good:?}");
    let broken = Some(renames[2] as usize);
    let (whole, log) = replay(&world, "broken", broken, None);
    whole.ends_well();
    let bad = events(&log);
    let (trace, about) = trace_with_events(&bad, false);
    let rejected = spec("trace_fixed").assert_diverges(&trace);
    let wrong = about[rejected.line.expect("a line") as usize - 1];
    let moved = format!("{NAME}.bak");
    assert_eq!(wrong["n"].as_u64(), Some(renames[2]), "{rejected}");
    assert!(wrong["b"].as_str().unwrap().ends_with(&moved), "{wrong}");

    // Stop there. What was done by then is all that came before that pulse.
    let pulse = wrong["pulse"].as_u64().expect("a pulse");
    let (mut stopped, log) = replay(&world, "stopped", broken, Some(pulse));
    stopped.wait_until_it_says("the server waits as process");
    assert!(
        stopped
            .said()
            .contains(&format!("stopped before pulse {pulse},")),
        "{}",
        stopped.said()
    );
    let before = bad.iter().take_while(|e| e["pulse"].as_u64() < Some(pulse));
    assert_eq!(events(&log), before.cloned().collect::<Vec<_>>());
    stopped.interrupt();
    stopped.ends_well();
    world.delete();
}

// ---- A replay repeats the game ----------------------------------------------------------------

/// `command` and what it starts, where they can write only in `world`, connect to nobody,
/// signal only themselves and their children, and start only `command`, `server`, the
/// programs in `world`, and what a save needs.
fn confine(world: &World, command: Command, server: &Path) -> Command {
    let quote = |path: &Path| format!("\"{}\"", path.display());
    let root = fs::canonicalize(&world.root).unwrap();
    let program = fs::canonicalize(command.get_program()).unwrap();
    let server = fs::canonicalize(server).unwrap();
    let mut programs: Vec<String> = [program.as_path(), &server]
        .into_iter()
        .chain(["/usr/bin/env", "/bin/sh", "/bin/bash", "/bin/cp", "/bin/mv"].map(Path::new))
        .map(|p| format!("(literal {})", quote(p)))
        .collect();
    programs.push(format!("(subpath {})", quote(&root)));
    let profile = format!(
        "(version 1)(allow default)\
         (deny file-write*)(allow file-write* (subpath {}) (literal \"/dev/null\"))\
         (deny network-outbound)\
         (deny signal)(allow signal (target self) (target children))\
         (deny process-exec)(allow process-exec {})",
        quote(&root),
        programs.join(" ")
    );
    // macOS takes the DYLD_ variables away from sandbox-exec, so `env` sets them after it.
    let mut confined = Command::new("/usr/bin/sandbox-exec");
    confined.args(["-p", &profile, "/usr/bin/env"]);
    for (name, value) in command.get_envs() {
        let mut setting = name.to_owned();
        setting.push("=");
        setting.push(value.expect("only sets variables"));
        confined.arg(setting);
    }
    confined.arg(&program).args(command.get_args());
    confined
}

/// The server reads a line from each player in each pulse, and `tw serve` does not shorten
/// them.
const PULSE: Duration = Duration::from_millis(250);

/// A session of `play`, recorded with `tw serve --record`.
#[derive(Clone, Debug)]
struct Game {
    session: Session,
    /// After how many of their lines the second player's connection drops.
    drop: Option<usize>,
    /// How many pulses after the players typed their lines the server crashes, at the start of
    /// a pulse, made to by `interpose/crash.c`.
    crash: Option<usize>,
}

impl Game {
    /// A game of up to `lines` lines. Each of `god`, `drop` and `crash` is what it must have,
    /// or left to chance.
    fn new(seed: u64, lines: usize, want: [Option<bool>; 3]) -> Game {
        let g = &mut Source::new(seed, 30);
        let [god, drop, crash] = want;
        let generator = sessions(lines);
        let session = loop {
            let session = g.draw(&generator);
            if god.is_none_or(|god| god == session.god) {
                break session;
            }
        };
        let count = |who| session.lines.iter().filter(|(w, _)| *w == who).count();
        let (drop_at, crash_at) = (g.int(0..=count(1)), g.int(0..=count(0)));
        let drop = drop.unwrap_or_else(|| g.int(0u8..=2) == 0);
        let crash = crash.unwrap_or_else(|| g.int(0u8..=3) == 0);
        Game {
            drop: drop.then_some(drop_at),
            crash: crash.then_some(crash_at),
            session,
        }
    }

    /// What player `who` types, all at once.
    fn typed(&self, who: usize) -> Vec<u8> {
        let lines = self.session.lines.iter().filter(|(w, _)| *w == who);
        let mut lines: Vec<&str> = lines.map(|(_, line)| line.as_str()).collect();
        // Leave an editor or a menu, and say that all has been read.
        let say = |last| ["@", "", "1", "wake", "stand", last];
        match (who, self.drop) {
            (1, Some(at)) => {
                lines.truncate(at);
                lines.extend(say("say the drop"));
            }
            _ => lines.extend(say("say the last")),
        }
        let text = lines.join("\n");
        text.chars().map(|c| c as u8).collect()
    }
}

/// `text` without the color codes (ESC, `[`, digits and `;`, then `m`) that a player who
/// asked for colors gets, so that "You say 'the drop'" is found in it.
fn without_colors(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("\x1b[") {
        plain.push_str(&rest[..at]);
        let code = &rest[at + 2..];
        let digits = code.find(|c: char| !c.is_ascii_digit() && c != ';');
        rest = match digits {
            Some(end) if code[end..].starts_with('m') => &code[end + 1..],
            _ => {
                plain.push_str("\x1b[");
                code
            }
        };
    }
    plain.push_str(rest);
    plain
}

/// What a recorded game left.
struct Recorded {
    /// The players, with all that they received.
    clients: Vec<Client>,
    /// What `tw serve` said.
    said: String,
    /// What the server wrote on each connection, and each pulse's fingerprint, from
    /// `interpose/sent.c`.
    sent: Vec<Vec<u8>>,
    pulses: Vec<Option<u64>>,
    /// The second player's line was to drop, and is still open: the game did not drop it.
    undropped: bool,
}

/// `interpose/crash.c`, which crashes the server when asked to in `crash_dir`, and again at the
/// same pulse in a replay.
fn crash_library() -> &'static Path {
    static LIBRARY: OnceLock<PathBuf> = OnceLock::new();
    LIBRARY.get_or_init(|| conformance::interposer("crash"))
}

/// Where a test asks `interpose/crash.c` for a crash.
fn crash_dir(world: &World) -> PathBuf {
    world.root.join("crash")
}

/// Play `game` under `tw serve --record`, and stop `tw` at the end, or while it waits to start
/// the server again after a crash.
fn record(world: &World, game: &Game) -> Recorded {
    static LIBRARY: OnceLock<PathBuf> = OnceLock::new();
    let library = LIBRARY.get_or_init(|| conformance::interposer("sent"));
    characters(world, &game.session);
    fs::create_dir(crash_dir(world)).unwrap();
    let ports = Ports::reserve();
    let server = compile::server(Build::Normal);
    let log = world.root.join("sent");
    // `tw` confines the server so that it cannot load a library: this does it instead.
    let mut serve = Tw::start(world, "serve", Some(&server), |command| {
        command
            .args(["serve", "--record", "--no-confine"])
            .args(["--port", &ports.first.to_string()])
            .env("TW_SERVER", &server)
            .env("DYLD_INSERT_LIBRARIES", library)
            .env("SENT_LOG", &log)
            .env("SENT_PROGRAM", server.file_name().unwrap());
        if game.crash.is_some() {
            conformance::insert(command, crash_library());
            command.env("CRASH_DIR", crash_dir(world));
        }
    });
    serve.wait_until_it_says("server is ready");
    let mut clients: Vec<Client> = NAMES
        .iter()
        .map(|name| {
            let mut client = Client::connect(ports.first).expect("connect");
            client.log_in(name, PASSWORD);
            client.send("1");
            client.expect("watch your back!");
            client
        })
        .collect();
    for (who, client) in clients.iter_mut().enumerate() {
        client.send(game.typed(who));
    }
    let crashed = |serve: &Tw| serve.said().contains("server crashed");
    let (start, mut last) = (Instant::now(), Instant::now());
    let enough = PULSE * (game.session.lines.len() as u32 + 20);
    let mut crash = game.crash.map(|pulses| start + PULSE * pulses as u32);
    loop {
        if crash.is_some_and(|at| Instant::now() >= at) {
            fs::write(crash_dir(world).join("now"), "").unwrap();
            crash = None;
        }
        for client in clients.iter_mut().filter(|c| !c.closed) {
            if client.poll() {
                last = Instant::now();
            }
        }
        let second = &mut clients[1];
        if game.drop.is_some()
            && !second.closed
            && without_colors(&second.transcript()).contains("say 'the drop'")
        {
            second.hang_up();
        }
        let done =
            |c: &Client| c.closed || without_colors(&c.transcript()).contains("say 'the last'");
        // Someone dead or gone does not say it, but then the server has no more to say.
        let quiet = start.elapsed() > enough && last.elapsed() > PULSE * 8;
        if crashed(&serve) || game.crash.is_none() && (clients.iter().all(done) || quiet) {
            break;
        }
        assert!(
            start.elapsed() < enough + Duration::from_secs(30),
            "no crash:\n{}",
            serve.said()
        );
    }
    let undropped = game.drop.is_some() && !crashed(&serve) && !clients[1].closed;
    if crashed(&serve) {
        serve.wait_until_it_says("restarting in");
    }
    serve.interrupt();
    // What the server says as it stops, up to the end of each connection.
    let start = Instant::now();
    while clients.iter().any(|c| !c.closed) {
        assert!(start.elapsed() < Duration::from_secs(30), "still connected");
        for client in clients.iter_mut().filter(|c| !c.closed) {
            client.is_open(Duration::from_millis(100));
        }
    }
    let said = serve.ends_well();
    let (mut sent, mut pulses) = (Vec::new(), Vec::new());
    let bytes = fs::read(&log).unwrap_or_default();
    let mut rest = bytes.as_slice();
    let number = |bytes: &[u8]| bytes.iter().rev().fold(0u64, |n, b| n << 8 | u64::from(*b));
    while let Some((&kind, more)) = rest.split_first() {
        if kind == b'W' {
            let (connection, length) = (number(&more[..4]) as usize, number(&more[4..8]) as usize);
            if sent.len() < connection {
                sent.resize(connection, Vec::new());
            }
            sent[connection - 1].extend(&more[8..8 + length]);
            rest = &more[8 + length..];
        } else {
            pulses.push((more[0] == 1).then(|| number(&more[1..9])));
            rest = &more[9..];
        }
    }
    let text = |bytes: &Vec<u8>| Parser::new().feed(bytes).data;
    Recorded {
        clients,
        said,
        sent: sent.iter().map(text).collect(),
        pulses,
        undropped,
    }
}

/// Each entry of a recording: its tag, a fingerprint's value, and where it is
/// (runner/native/timetravel.c describes the format). An entry cut short ends them.
fn entries(recording: &[u8]) -> Vec<(u8, u64, Range<usize>)> {
    let found = tw::replay::entries(recording).expect("a recording");
    found.into_iter().map(|e| (e.tag, e.value, e.at)).collect()
}

/// The fingerprint that a recording has for each pulse, if any.
fn fingerprints(recording: &[u8]) -> Vec<Option<u64>> {
    let (mut pulses, mut last) = (Vec::new(), None);
    for (tag, value, _) in entries(recording) {
        match tag {
            b'H' => last = Some(value),
            b'T' => pulses.push(last.take()),
            _ => {}
        }
    }
    pulses
}

/// Each file under the folders `names` in `dir`, with its contents.
fn files(dir: &Path, names: &[&str]) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders: Vec<PathBuf> = names.iter().map(|n| dir.join(n)).collect();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else {
                let contents = fs::read(&path).unwrap();
                found.insert(path.strip_prefix(dir).unwrap().to_owned(), contents);
            }
        }
    }
    found
}

/// Each file in `dir`, with a hash of its contents.
fn fingerprint(dir: &Path) -> BTreeMap<PathBuf, u64> {
    let hash = |bytes: &Vec<u8>| {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        hasher.finish()
    };
    let all = files(dir, &[""]);
    all.iter()
        .map(|(path, bytes)| (path.clone(), hash(bytes)))
        .collect()
}

/// How the server ended, as `tw` says it after `after`: "exit status: 0" and the like.
fn ending(said: &str, after: &str) -> Option<String> {
    let at = said.find(after)? + after.len();
    let rest = said[at..].strip_prefix('(')?;
    let end = rest.find([')', ','])?;
    Some(rest[..end].to_owned())
}

/// Replay run `which` of `world`, and say how it differs from the game that `tw serve` told
/// of in `said`: how it ended, the character files, and whether it changed the game's folder
/// or the recording's copy of it.
fn compare_replay(
    world: &World,
    said: &str,
    which: &str,
    adjust: impl FnOnce(&mut Command),
) -> Vec<String> {
    let mut problems = Vec::new();
    let lib = world.lib();
    let recorded_lib = world.root.join("recordings").join(which).join("lib");
    let before = (fingerprint(&lib), fingerprint(&recorded_lib));
    let mut run = Tw::run(world, &format!("replayed-{which}"), |command| {
        command.args(["replay", which]);
        adjust(command);
    });
    let well = run.child.wait().unwrap().success();
    let replayed = run.said();
    // The same end: a crash with the same signal, or a server that stopped by itself, or
    // the end of what was recorded.
    let crash = ending(said, "server crashed ");
    let end = ending(&replayed, "ended in the replay as well ");
    let same = match (&crash, &end) {
        (Some(crash), Some(end)) => crash == end,
        (None, Some(end)) => end == "exit status: 0",
        (None, None) => replayed.contains("reached the end of the recording"),
        (Some(_), None) => false,
    };
    if !well || !same {
        problems.push(format!("another end: {crash:?}, then:\n{replayed}"));
    }
    let characters = ["players.d", "gods.d"];
    let end = files(&lib, &characters);
    let again = files(&world.root.join("replay/lib"), &characters);
    if end != again {
        let names = |f: &BTreeMap<PathBuf, Vec<u8>>| f.keys().cloned().collect::<Vec<_>>();
        let differ = end.iter().filter(|(p, b)| again.get(*p) != Some(b));
        let differ: Vec<_> = differ.map(|(p, _)| p).collect();
        problems.push(format!(
            "other character files after the replay: {:?}, then {:?}; different: {differ:?}",
            names(&end),
            names(&again)
        ));
    }
    if (fingerprint(&lib), fingerprint(&recorded_lib)) != before {
        problems.push("the replay changed the game's folder, or the recording's copy of it".into());
    }
    problems
}

/// Record `game`, replay it, and say what differs.
fn replay_game(seed: u64, game: &Game) -> Vec<String> {
    let world = World::new("replays");
    let recorded = record(&world, game);
    let mut problems = Vec::new();
    let mut problem = |what: String| problems.push(format!("CONFORMANCE_SEED={seed}: {what}"));
    if recorded.undropped {
        problem("the second player's line was to drop, but it never said 'the drop'".into());
    }
    if world.root.join("recordings/2").exists() {
        problem(format!("more than one run:\n{}", recorded.said));
    }

    // What the players received is what the server sent, and the recording has the
    // fingerprint of each pulse of it.
    for (who, client) in recorded.clients.iter().enumerate() {
        let sent = recorded.sent.get(who).map_or(&[][..], Vec::as_slice);
        let received = client.received();
        // A connection that dropped does not get what the server sends after that.
        let same = match who == 1 && game.drop.is_some() {
            true => sent.starts_with(received),
            false => sent == received,
        };
        if !same {
            let at = received
                .iter()
                .zip(sent)
                .take_while(|(a, b)| a == b)
                .count();
            let show = |b: &[u8]| String::from_utf8_lossy(&b[at.min(b.len())..]).into_owned();
            problem(format!(
                "player {who} received other text than was sent, from byte {at}:\n{}\n\
                 ---- sent:\n{}",
                show(received),
                show(sent)
            ));
        }
    }
    let kept = fingerprints(&fs::read(world.root.join("recordings/1/1.rec")).unwrap());
    if kept != recorded.pulses {
        let at = kept
            .iter()
            .zip(&recorded.pulses)
            .take_while(|(a, b)| a == b)
            .count();
        problem(format!(
            "the recording's fingerprints differ from what was sent from pulse {at} of {} \
             ({} sent)",
            kept.len(),
            recorded.pulses.len()
        ));
    }

    // The crash is asked for again, at the same pulse.
    let crash = |command: &mut Command| {
        if game.crash.is_some() {
            command
                .env("TW_REPLAY_INSERT", crash_library())
                .env("CRASH_DIR", crash_dir(&world));
        }
    };
    for what in compare_replay(&world, &recorded.said, "1", crash) {
        problem(what);
    }
    if problems.is_empty() {
        world.delete();
    } else {
        problems.push(format!("CONFORMANCE_SEED={seed}: {game:?}"));
    }
    problems
}

/// Record and replay games from `seed` on, in four at a time, for `seconds`; or one of each
/// kind in `kinds` if there are no `seconds`.
fn replay_games(
    seed: u64,
    lines: usize,
    kinds: &[[Option<bool>; 3]],
    seconds: Option<u64>,
) -> Vec<String> {
    type Job<'a> = Box<dyn FnOnce() -> Vec<String> + Send + 'a>;
    let jobs: Vec<Job> = match seconds {
        None => (kinds.iter().enumerate())
            .map(|(i, want)| {
                let seed = seed + i as u64;
                Box::new(move || replay_game(seed, &Game::new(seed, lines, *want))) as Job
            })
            .collect(),
        Some(seconds) => (0..4u64)
            .map(|worker| {
                Box::new(move || {
                    let start = Instant::now();
                    let (mut seed, mut problems) = (seed + worker * 1_000_000, Vec::new());
                    while start.elapsed() < Duration::from_secs(seconds) && problems.is_empty() {
                        let want = kinds[seed as usize % kinds.len()];
                        problems.extend(replay_game(seed, &Game::new(seed, lines, want)));
                        seed += 1;
                    }
                    problems
                }) as Job
            })
            .collect(),
    };
    side_by_side(jobs).into_iter().flatten().collect()
}

/// Generated games, recorded: a god and a mortal whose line drops; two mortals, with a crash;
/// a god and a mortal, with a crash. The replay must end the same way, without doing anything
/// else than the recording, and leave the same character files, without changing the game's
/// folder. `REPLAY_SECONDS` plays games of up to 120 lines for that long, with a god, a
/// dropped line and a crash left to chance.
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "macOS only: tw's time travel library (runner/native/timetravel.c) uses dyld's __interpose"
)]
fn a_replay_repeats_the_game() {
    let seed = Asked::ConformanceSeed
        .number()
        .unwrap_or_else(|| now() as u64);
    // Whether there is a god, a dropped connection, a crash.
    let kinds = [
        [Some(true), Some(true), Some(false)],
        [Some(false), Some(false), Some(true)],
        [Some(true), Some(false), Some(true)],
    ];
    let problems = match Asked::ReplaySeconds.number() {
        None => replay_games(seed, 12, &kinds, None),
        seconds => replay_games(seed, 120, &[[None, None, None]], seconds),
    };
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A recording with one byte changed, of what a player typed or of the clock, is not replayed
/// as if it were the game. Nor is a replay that puts a save aside, from the right recording,
/// or one during which the game's folder or the recording's copy of it changes.
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "macOS only: tw's time travel library (runner/native/timetravel.c) uses dyld's __interpose"
)]
fn a_changed_recording_or_replay_is_found_out() {
    let world = World::new("replay-changed");
    let session = Session {
        seed: 1,
        room: 3,
        god: true,
        lines: vec![
            (1, "say abcdefgh".into()),
            (0, format!("stat {}", NAMES[1])),
        ],
    };
    let game = Game {
        session,
        drop: None,
        crash: None,
    };
    let said = record(&world, &game).said;
    // Unchanged, the replay repeats the game; the file operations it logs are numbered.
    let log = world.root.join("fileops");
    let watch = format!("p/{}", NAMES[1]);
    let library = fileops::library();
    let with_fileops = |command: &mut Command| {
        command
            .env("TW_REPLAY_INSERT", library)
            .env("FILEOPS_LOG", &log)
            .env("FILEOPS_WATCH", &watch);
    };
    assert_eq!(
        compare_replay(&world, &said, "1", with_fileops),
        Vec::<String>::new()
    );

    let runs = world.root.join("recordings");
    let recording = fs::read(runs.join("1/1.rec")).unwrap();
    let entries = entries(&recording);
    // A letter of what the second player says, which the game repeats to them.
    let typed = entries.iter().find_map(|(tag, _, at)| {
        let found = recording[at.clone()]
            .windows(8)
            .position(|w| w == b"abcdefgh");
        (*tag == b'R').then_some(at.start + found? + 2)
    });
    // The first time the clock moves by between 16 ms and 2 s: the last of its three bytes
    // counts 16,384 microseconds, so this moves it by a second. The god's `stat` shows the
    // time at which the second player came in.
    let clock = entries
        .iter()
        .find(|(tag, _, at)| *tag == b'T' && at.len() == 4);
    // While these two are replayed, the test changes a file in the game's folder, and adds
    // one to the recording's copy of it, as a replay must not.
    let game_file = world.lib().join("tinyworld.wld");
    let added = runs.join("3/lib/added");
    for (run, at, change, folder) in [
        ("2", typed, b'c' ^ b'x', &game_file),
        ("3", clock.map(|c| c.2.end - 1), 0x40, &added),
    ] {
        let at = at.expect("the byte to change");
        let status = Command::new("cp")
            .arg("-cR")
            .arg(runs.join("1"))
            .arg(runs.join(run))
            .status()
            .unwrap();
        assert!(status.success());
        let mut changed = recording.clone();
        changed[at] ^= change;
        fs::write(runs.join(run).join("1.rec"), changed).unwrap();
        let problems = compare_replay(&world, &said, run, |_| {
            let mut bytes = fs::read(folder).unwrap_or_default();
            bytes.push(b'\n');
            fs::write(folder, bytes).unwrap();
        });
        let replayed = fs::read_to_string(world.root.join(format!("replayed-{run}"))).unwrap();
        assert!(
            replayed.contains("did something else than the recording")
                || replayed.contains("is not a recording"),
            "byte {at} of recording {run}:\n{replayed}"
        );
        let changed = "the replay changed the game's folder, or the recording's copy of it";
        assert!(
            problems.iter().any(|p| p == changed),
            "{} changed during replay {run}: {problems:?}",
            folder.strip_prefix(&world.root).unwrap().display()
        );
    }

    // The replay renames the second player's last save to a backup, as a broken save would.
    let mut saves = fileops::read(&log)
        .into_iter()
        .filter(|op| op["op"] == "rename" && op["b"].as_str().is_some_and(|b| b.ends_with(&watch)));
    let last = saves.next_back().expect("a save")["n"].as_u64().unwrap();
    let broken = compare_replay(&world, &said, "1", |command| {
        with_fileops(command);
        command.env("FILEOPS_BREAK", last.to_string());
    });
    assert!(
        broken
            .iter()
            .any(|p| p.starts_with("other character files")),
        "{broken:?}"
    );
    world.delete();
}
