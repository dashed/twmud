//! Two players type anything: commands, with arguments that fit and that do not, and text that
//! is no command at all. The server must not crash, hang or upset the sanitizers, and both
//! characters must be saved in full when it stops.
//!
//! Each session has its own server, confined to its own directory, whose random numbers start
//! from the session's seed. The players' lines are sent all at once, and the server takes one
//! from each player per pulse, so a session goes the same way each time, or nearly so.

use std::collections::BTreeMap;
use std::fs;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::side_by_side;
use crate::sweep::{KNOWN_UNDEFINED, commands, report};
use conformance::compile::{self, Build};
use conformance::playable::{PASSWORD, character, named};
use conformance::repo;
use conformance::server::{Client, Server, World, tail};
use ephyra::prelude::*;
use ephyra::{BoxGen, ReplayPoint, Source, check, check_shrinker};

pub(crate) const NAMES: [&str; 2] = ["propplaya", "propplayb"];
/// Where they start: the usual first room, two shops, and two rooms with monsters around.
const ROOMS: [i32; 5] = [1800, 3010, 2628, 531, 532];
const WORKERS: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Session {
    /// For the characters and the server's random numbers.
    pub(crate) seed: u32,
    pub(crate) room: usize,
    /// Whether the first player is a god.
    pub(crate) god: bool,
    /// Who types what, in Latin-1.
    pub(crate) lines: Vec<(usize, String)>,
}

/// Words that mean something to the server.
struct Vocabulary {
    mortal: Vec<String>,
    god: Vec<String>,
    spells: Vec<String>,
    /// What monsters and items in the world answer to.
    things: Vec<String>,
}

fn vocabulary() -> &'static Vocabulary {
    static WORDS: OnceLock<Vocabulary> = OnceLock::new();
    WORDS.get_or_init(|| {
        let of = |god: bool| {
            let entries = commands().into_iter().filter(|e| e.god == god);
            let names = entries.map(|e| e.name);
            names.filter(|n| n != "shutdown").collect::<Vec<_>>()
        };
        let source = compile::server(Build::Sanitize).with_file_name("spelltab.c");
        let spells = String::from_utf8_lossy(&fs::read(source).unwrap())
            .split("spello(\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().to_owned())
            .collect::<Vec<_>>();
        let mut things = Vec::new();
        for file in ["tinyworld.mob", "tinyworld.obj"] {
            let text = fs::read(repo().join("lib").join(file)).unwrap();
            let text = String::from_utf8_lossy(&text).into_owned();
            let mut lines = text.lines();
            while let Some(line) = lines.next() {
                if line.starts_with('#') {
                    let names = lines.next().unwrap_or_default().trim_end_matches('~');
                    things.extend(names.split_whitespace().map(str::to_owned));
                }
            }
        }
        things.sort();
        things.dedup();
        assert!(spells.len() > 100 && things.len() > 1000);
        Vocabulary {
            mortal: of(false),
            god: of(true),
            spells,
            things,
        }
    })
}

fn argument(g: &mut Source) -> String {
    let words = vocabulary();
    let thing = |g: &mut Source| match g.int(0u8..=3) {
        0 => "thing".to_owned(),
        1 => g.pick(&NAMES).to_string(),
        _ => g.pick(&words.things).clone(),
    };
    match g.int(0u8..=15) {
        0..=5 => thing(g),
        6 => format!(
            "{}.{}",
            g.pick(&["2", "all", "0", "-1", "99999999999", ""]),
            thing(g)
        ),
        7 => g
            .pick(&["all", "self", "me", "here", "off", "on", "list", "in", "to"])
            .to_string(),
        8 => g
            .pick(&["north", "south", "east", "west", "up", "down"])
            .to_string(),
        9 => g.int(-2i32..=60).to_string(),
        10 => g
            .pick(&[
                "2147483648",
                "-2147483648",
                "99999999999999999999",
                "0x10",
                "1e9",
            ])
            .to_string(),
        11 => format!("'{}'", g.pick(&words.spells)),
        12 => g.pick(&words.mortal).clone(),
        13 => odd(g),
        14 => "a".repeat(*g.pick(&[1usize, 19, 79, 100, 200, 246])),
        _ => format!("{} coins", g.int(0u32..=5000)),
    }
}

/// Text with characters that something may treat as special.
fn odd(g: &mut Source) -> String {
    const PIECES: [&str; 26] = [
        "%s",
        "%n",
        "%d",
        "$n",
        "$N",
        "$$",
        "$",
        "~",
        "~N",
        "'",
        "\"",
        "\\",
        "-",
        ",",
        ".",
        "*",
        "&",
        "|",
        ";",
        ":",
        "#",
        "\t",
        "\u{1b}[2J",
        "\u{e9}",
        "\u{ff}\u{fd}\u{1}",
        "x",
    ];
    let len = g.int(1usize..=4);
    (0..len).map(|_| *g.pick(&PIECES)).collect()
}

fn line(g: &mut Source, god: bool) -> String {
    let words = vocabulary();
    let mut line = match g.int(0u8..=19) {
        0 => return String::new(),
        1 => return odd(g),
        2 => return " ".repeat(g.int(1usize..=260)),
        3 | 4 => {
            return g
                .pick(&[
                    "n", "s", "e", "w", "u", "d", "look", "1", "stand", "wake", "@",
                ])
                .to_string();
        }
        5 => {
            return format!("cast '{}' {}", g.pick(&words.spells), argument(g));
        }
        6 => return format!("say {}", argument(g)),
        // Not only what a mortal may do.
        7 | 8 => g.pick(&words.god).clone(),
        9..=12 if god => g.pick(&words.god).clone(),
        _ => g.pick(&words.mortal).clone(),
    };
    for _ in 0..*g.pick(&[0u8, 1, 1, 1, 2, 2, 3]) {
        line.push(' ');
        line += &argument(g);
    }
    line
}

pub(crate) fn sessions(max: usize) -> BoxGen<Session> {
    (move |g: &mut Source| {
        let god = g.int(0u8..=3) == 0;
        let len = g.int(1..=max);
        Session {
            seed: g.int(1u32..=u32::MAX),
            room: g.index(ROOMS.len()),
            god,
            lines: (0..len)
                .map(|_| {
                    let who = g.index(2);
                    (who, line(g, god && who == 0))
                })
                .collect(),
        }
    })
    .with_shrink(shrink_session)
    .boxed()
}

/// Fewer lines, in ever smaller pieces, and then fewer words.
#[ephyra::shrinker]
fn shrink_session(session: &Session) -> Vec<Session> {
    let len = session.lines.len();
    let mut smaller = Vec::new();
    let mut piece = len.div_ceil(2);
    while piece > 0 && len > 1 {
        for start in (0..len).step_by(piece) {
            let end = (start + piece).min(len);
            let mut fewer = session.clone();
            fewer.lines.drain(start..end);
            smaller.push(fewer);
        }
        piece /= 2;
    }
    if len <= 10 {
        for (i, (_, line)) in session.lines.iter().enumerate() {
            let words: Vec<&str> = line.split(' ').collect();
            for word in (0..words.len()).filter(|_| words.len() > 1) {
                let mut left = words.clone();
                left.remove(word);
                let mut fewer = session.clone();
                fewer.lines[i].1 = left.join(" ");
                smaller.push(fewer);
            }
        }
    }
    smaller
}

#[test]
fn generator_and_shrinker_hold() {
    let size = |s: &Session| s.lines.iter().map(|(_, l)| 1 + l.len() as u64).sum();
    let valid = |s: &Session| {
        let one_line = |l: &str| !l.contains(['\n', '\r']) && l.chars().all(|c| (c as u32) < 256);
        s.lines.iter().all(|(who, l)| *who < 2 && one_line(l))
    };
    let config = Config::default().tests(300).name("session_shrinker");
    check_shrinker(&config, sessions(60), valid, size).assert_passed();
}

/// What a player types can reach a shell, so the shell must not reach anything else.
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "macOS only: World::confine uses sandbox-exec"
)]
fn the_server_is_confined() {
    let world = World::new("confined");
    let outside = conformance::scratch("outside");
    let script = format!(
        "echo x > inside; /bin/cp inside copied; echo x > {0}/written; /usr/bin/touch touched;\
         kill -0 {1} && echo x > signalled; exit 0",
        outside.display(),
        std::process::id()
    );
    let mut command = Command::new("/bin/sh");
    command.args(["-c", &script]).current_dir(world.lib());
    world.confine(&mut command);
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let there = ["inside", "copied", "touched", "signalled"].map(|f| world.lib().join(f).exists());
    assert_eq!(there, [true, true, false, false], "{output:?}");
    assert!(!outside.join("written").exists());
    fs::remove_dir_all(outside).unwrap();
    world.delete();
}

/// The two players' characters, in `world`.
pub(crate) fn characters(world: &World, session: &Session) {
    for (i, name) in NAMES.iter().enumerate() {
        let mut g = Source::new(u64::from(session.seed) + i as u64, 30);
        let mut save = named(character(&mut g), name);
        save.home = ROOMS[session.room];
        // Hard to kill: a dead player types into the menu.
        (save.points.max_hit, save.points.hit) = (30_000, 30_000);
        save.points.max_mana = 5_000;
        save.points.mana = 5_000;
        save.conditions = [0, 24, 24];
        save.flags |= 1 << 9; // PLR_ECHO: they see what they say, so `play` sees the last line
        if g.bool() {
            save.class = 0x7ff;
            save.level[..11].fill(40);
            save.max_level = save.level;
            save.skills = vec![(90, 0); save.skills.len().max(200)];
        }
        if let Some(object) = save.objects.first_mut() {
            object.name = b"thing".to_vec();
        }
        if session.god && i == 0 {
            save.trust = 9;
            save.god_info = [1, -1]; // position, and every command group
        }
        fs::write(world.save_path(name), save.encode()).unwrap();
    }
}

fn enter<'w>(world: &'w World, session: &Session) -> (Server<'w>, Vec<Client>) {
    characters(world, session);
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, 200);
        command
            .env("PACE_SEED", session.seed.to_string())
            .env(
                "ASAN_OPTIONS",
                "halt_on_error=0:abort_on_error=0:exitcode=99:detect_leaks=0:\
                 handle_segv=2:handle_sigbus=2:handle_sigfpe=2:handle_sigill=2",
            )
            .env("UBSAN_OPTIONS", "print_stacktrace=0");
        world.confine(command);
    });
    assert!(
        server.wait_until_ready(),
        "setup: {}",
        tail(&world.log(), 30)
    );
    let clients = NAMES.map(|name| {
        let mut client = server.connect();
        client.log_in(name, PASSWORD);
        client.send("1");
        client.expect("watch your back!");
        client
    });
    (server, clients.into())
}

/// Play a session, and print the end of what each player saw if `show`. Returns all that
/// went wrong, by a name for the place or kind.
fn play(session: &Session, show: bool) -> BTreeMap<String, String> {
    let world = World::new("play");
    let (mut server, mut clients) = enter(&world, session);
    for (who, client) in clients.iter_mut().enumerate() {
        let lines = session.lines.iter().filter(|(w, _)| *w == who);
        let text: String = lines.map(|(_, line)| format!("{line}\n")).collect();
        // Leave an editor or a menu, and say that all has been read.
        let text = text + "@\n\n1\nwake\nstand\nsay the last\n";
        client.send(text.chars().map(|c| c as u8).collect::<Vec<u8>>());
    }
    // Someone dead or gone does not say it, but then the server has no more to say to them.
    let (start, mut last) = (Instant::now(), Instant::now());
    while start.elapsed() < Duration::from_secs(5) && last.elapsed() < Duration::from_millis(400) {
        for client in &mut clients {
            if client.poll() {
                last = Instant::now();
            }
        }
        let said = |c: &Client| c.closed || c.transcript().contains("say 'the last'");
        if clients.iter().all(said) {
            break;
        }
    }
    if show {
        for client in &clients {
            println!("{}\n--------", tail(&client.transcript(), 60));
        }
    }
    let mut problems = BTreeMap::new();
    if let Some((name, what)) = verdict(&mut server, &world, session) {
        problems.insert(name, what);
    }
    drop(clients);
    drop(server);
    // The server goes on after an error, so there can be several.
    let log = world.log();
    const ERROR: &str = "ERROR: AddressSanitizer: ";
    for (at, _) in log.match_indices(ERROR) {
        let rest = &log[at..];
        let end = rest[1..].find(ERROR).map_or(rest.len(), |i| i + 1);
        let what = report(&rest[..end], "");
        problems.insert(what.split(" < ").next().unwrap().to_owned(), what);
    }
    for line in log.lines() {
        // The place says enough: the values differ each time.
        if let Some((place, what)) = line.split_once(": runtime error: ") {
            let place = place.rsplit('/').next().unwrap();
            if KNOWN_UNDEFINED.contains(&place.split(':').next().unwrap()) {
                continue;
            }
            problems.insert(format!("undefined: {place}"), what.to_owned());
        }
    }
    world.delete();
    problems
}

/// Whether the server still works after a session, and saves both characters as it stops.
fn verdict(server: &mut Server, world: &World, session: &Session) -> Option<(String, String)> {
    let problem = |name: &str, what: String| Some((name.to_owned(), what));
    // It is well if it greets someone new.
    if server.ended().is_none()
        && server.try_connect().is_none()
        && server.wait(Duration::from_secs(2)).is_none()
    {
        return problem("hang", "no greeting for a new connection".into());
    }
    if server.ended().is_none() {
        server.signal(libc::SIGTERM);
    }
    let Some(status) = server.wait(Duration::from_secs(20)) else {
        return problem("hang", "it does not stop".into());
    };
    // After a sanitizer report it exits with 99, and the report is the problem.
    if !status.success() && !world.log().contains("ERROR: AddressSanitizer: ") {
        return problem("crash", format!("{status}: {}", tail(&world.log(), 3)));
    }
    for name in NAMES {
        // A god can delete characters, and a player their own, from the menu.
        let Ok(bytes) = fs::read(world.save_path(name)) else {
            continue;
        };
        if let Err(e) = tw::saves::check(&bytes) {
            return problem("damaged save", format!("{e} (god: {})", session.god));
        }
    }
    None
}

/// Play for `PLAY_SECONDS`, 60 if not set, with seeds from `PLAY_SEED` on. Then find the
/// shortest session for each different problem. `PLAY_REPLAY` repeats one session: it is the
/// point that a problem is reported with.
#[test]
#[ignore = "a long run, see README.md"]
fn play_finds_no_bug() {
    let number = |name: &str, otherwise: u64| {
        std::env::var(name).map_or(otherwise, |text| text.parse().unwrap())
    };
    let budget = Duration::from_secs(number("PLAY_SECONDS", 60));
    let first = number("PLAY_SEED", u64::from(std::process::id()) * 1000);
    let config = || Config::default().name("play").no_regressions();
    let found: Mutex<BTreeMap<String, (ReplayPoint, String)>> = Mutex::default();
    let explore = |config: Config, seed: u64| {
        let only_one = config.replay.is_some();
        let start = config.replay.map_or(0, |point| point.iteration);
        let mut iteration = start;
        // semguard: -properties-leave-a-line -- a long run, which says itself what it did and is no evidence
        let report = check(&config, sessions(400), |session: Session| {
            let point = ReplayPoint { seed, iteration };
            iteration += 1;
            if only_one && iteration > start + 1 {
                return;
            }
            for (name, what) in play(&session, only_one) {
                found.lock().unwrap().entry(name).or_insert((point, what));
            }
        });
        report.assert_passed();
        report.tests
    };
    let mut jobs: Vec<Box<dyn FnOnce() -> u64 + Send + '_>> = Vec::new();
    if let Ok(point) = std::env::var("PLAY_REPLAY") {
        let point: ReplayPoint = point.parse().unwrap();
        let (config, explore) = (config().tests(1).replay(point), &explore);
        jobs.push(Box::new(move || explore(config, point.seed)));
    } else {
        for seed in first..first + WORKERS as u64 {
            let config = config().tests(1_000_000).budget(budget).seed(seed);
            let explore = &explore;
            jobs.push(Box::new(move || explore(config, seed)));
        }
    }
    let sessions_played: u64 = side_by_side(jobs).iter().sum();
    let found = found.into_inner().unwrap();
    println!("{sessions_played} sessions, {} problems", found.len());

    let problems = Mutex::new(found.iter());
    let next = || problems.lock().unwrap().next();
    let worker = || {
        while let Some((name, (point, what))) = next() {
            let mut config = config().replay(*point);
            config.shrink.timeout_ms = Some(60_000);
            // ephyra goes on to other sessions after one that passes: those do not matter here.
            let (mut first, mut gone) = (true, false);
            // semguard: -properties-leave-a-line -- a long run, which says itself what it did and is no evidence
            let report = check(&config, sessions(400), |session: Session| {
                let tries = if std::mem::take(&mut first) { 3 } else { 1 };
                let fails = !gone && (0..tries).any(|_| play(&session, false).contains_key(name));
                gone |= tries > 1 && !fails;
                !fails
            });
            let shortest = report
                .failure
                .as_ref()
                .map_or("(not this time)", |f| f.counterexample().debug.as_str());
            println!("\n== {name}\n{what}\nPLAY_REPLAY={point}\n{shortest}");
        }
    };
    side_by_side((0..WORKERS).map(|_| Box::new(worker) as Box<_>).collect());
    assert!(found.is_empty(), "{} different problems", found.len());
}
