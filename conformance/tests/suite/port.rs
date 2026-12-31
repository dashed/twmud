//! What the server in Rust makes of the machine around it: a signal and a full disk, as the C++ server
//! does, and files that run out; and what players write for others, also when it cannot be saved. What
//! else they read is in `stories`.

use std::fs;
use std::io;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::Command;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

use conformance::compile::Build;
use conformance::playable::{PASSWORD, now, plain_character};
use conformance::save::{Affect, Save};
use conformance::server::{Client, QUICK, Server, World, tail};

use crate::side_by_side;

const SERVERS: [Build; 2] = [Build::Normal, Build::Port];

/// Starts both servers, each in a world as it is shipped, but without its characters.
fn both(label: &str, story: impl Fn(&World, Build) + Sync) {
    let story = &story;
    let told = |build: Build| {
        let label = format!("{label}-{build:?}");
        Box::new(move || {
            let world = World::new(&label);
            story(&world, build);
            world.delete();
        }) as Box<dyn FnOnce() + Send>
    };
    side_by_side(SERVERS.map(told).into());
}

fn ready(world: &World, build: Build, adjust: impl FnOnce(&mut Command)) -> Server<'_> {
    let mut server = world.launch(build, |command| {
        World::hurry(command, QUICK);
        adjust(command);
    });
    let is_ready = server.wait_until_ready();
    let log = || tail(&world.log(), 30);
    assert!(is_ready, "{build:?} did not start:\n{}", log());
    server
}

/// Tells a story on both servers.
fn on_both(label: &str, story: impl Fn(&Server) + Sync) {
    both(label, |world, build| {
        let server = ready(world, build, |_| ());
        story(&server);
        server.stop();
    });
}

fn save_of(world: &World, name: &str) -> Save {
    let path = world.save_path(name);
    let bytes = fs::read(&path).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    Save::decode(&bytes).unwrap()
}

fn types(client: &mut Client, line: &str, expected: &str) -> String {
    client.send(line);
    client.expect(expected)
}

/// Each of the four requests to end closes the game and saves whoever is playing.
/// The log tells a request from an interruption.
#[test]
fn a_request_to_end_saves_everybody() {
    const ANN: &str = "propann";
    const REQUEST: &str = "Received USR2 - shutdown request";
    const INTERRUPTED: &str = "Received SIGHUP, SIGINT, or SIGTERM. Shutting down";
    for (signal, notice, absent) in [
        (libc::SIGUSR2, REQUEST, INTERRUPTED),
        (libc::SIGTERM, INTERRUPTED, REQUEST),
        (libc::SIGINT, INTERRUPTED, REQUEST),
        (libc::SIGHUP, INTERRUPTED, REQUEST),
    ] {
        both(&format!("ends-{signal}"), |world, build| {
            fs::write(world.save_path(ANN), plain_character(ANN).encode()).unwrap();
            let mut server = ready(world, build, |_| ());
            let mut client = server.connect();
            client.log_in(ANN, PASSWORD);
            client.enter_game();
            if signal == libc::SIGUSR2 {
                ring_alarm(&server, build);
                client.send("inventory");
                client.expect("You are carrying:");
            }
            fs::remove_file(world.save_path(ANN)).unwrap();
            server.signal(signal);
            let ended = server.wait(Duration::from_secs(30));
            let code = ended.unwrap_or_else(|| panic!("{build:?} goes on")).code();
            assert_eq!(code, Some(0), "{build:?} {signal}");
            save_of(world, ANN);
            let log = world.log();
            assert!(log.contains(notice), "{build:?} {signal}");
            assert!(!log.contains(absent), "{build:?} {signal}");
        });
    }
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "port::a_request_to_end_saves_everybody";
    shows_behaviors(
        TEST,
        &[
            Observation::paired(
                "operator",
                "SIGTERM, SIGINT, SIGHUP",
                TEST,
                "signal:SIGTERM_SIGINT_SIGHUP",
                "signal_stop",
                "exit=0;saved=true",
                "exit=0;saved=true",
            ),
            Observation::paired(
                "operator",
                "SIGUSR2",
                TEST,
                "signal:SIGUSR2",
                "signal_reboot",
                "exit=0;saved=true",
                "exit=0;saved=true",
            ),
            Observation::paired(
                "operator",
                "SIGALRM",
                TEST,
                "signal:SIGALRM",
                "signal_alarm",
                "exit=0;saved=true",
                "exit=0;saved=true",
            ),
        ],
    );
}

/// The effects of a save are over for whoever was away for 24 hours, and go on for whoever comes back
/// an hour before that. And whoever has slept at an inn for two hours of the game has as much of
/// everything as in the other server, which is not all that they can have.
#[test]
fn the_time_away_does_the_same() {
    const HOUR: i32 = 60 * 60;
    /// Two hours of the game, and half of a third.
    const TWO: i32 = 75 * 5 / 2;
    const INN: i32 = 3008;
    const LEFT: (i16, i32, i16) = (1, 1, 1);
    /// `SPELL_ARMOR`, with more hours to go than the test takes, and what it changes: `APPLY_AC`.
    const ARMOR: Affect = Affect {
        kind: 1,
        duration: 100,
        modifier: -20,
        location: 17,
        bitvector: 0,
    };
    let rested = Mutex::new(Vec::new());
    both("time-away", |world, build| {
        let server = ready(world, build, |_| ());
        let come = |name, change: &dyn Fn(&mut Save)| {
            let mut save = plain_character(name);
            change(&mut save);
            fs::write(world.save_path(name), save.encode()).unwrap();
            let mut client = server.connect();
            client.log_in(name, PASSWORD);
            // Both servers save just before the welcome. A second save, even
            // in the next pulse, might already include an hour in the game.
            client.send("1");
            client.expect("Enjoy The Thieves World.");
            let save = save_of(world, name);
            client.leave();
            save
        };
        let after = |hours| {
            move |save: &mut Save| {
                save.affects = vec![ARMOR];
                save.logon = now() - hours * HOUR;
            }
        };
        let kinds = |save: Save| -> Vec<i16> { save.affects.iter().map(|one| one.kind).collect() };
        let none: [i16; 0] = [];
        assert_eq!(kinds(come("propann", &after(24))), none, "{build:?}");
        assert_eq!(
            kinds(come("propbob", &after(23))),
            [ARMOR.kind],
            "{build:?}"
        );

        let points = come("propcat", &|save| {
            (save.in_room, save.rent_cost) = (INN, 0);
            save.logon = now() - TWO;
            let points = &mut save.points;
            (points.mana, points.hit, points.moves) = LEFT;
            (points.max_mana, points.max_hit, points.max_move) = (2_000, 2_000, 2_000);
        })
        .points;
        server.stop();
        let has = (points.mana, points.hit, points.moves);
        rested.lock().unwrap().push(has);
    });
    let rested = rested.into_inner().unwrap();
    assert_eq!(rested[0], rested[1]);
    let (mana, hit, moves) = rested[0];
    let all = [i32::from(mana), hit, i32::from(moves)];
    assert!(all.iter().all(|has| (2..2_000).contains(has)), "{all:?}");
}

/// SIGABRT breaks the server: everybody has a new save beside their last one, and it aborts.
#[test]
fn an_abort_saves_everybody_beside() {
    // Whoever cannot be saved is neither the first nor the last, in whatever order it goes.
    const NOT_SAVED: &str = "propbob";
    const PLAYERS: [&str; 3] = ["propann", NOT_SAVED, "propcid"];
    both("aborts", |world, build| {
        for name in PLAYERS {
            fs::write(world.save_path(name), plain_character(name).encode()).unwrap();
        }
        let mut server = ready(world, build, |_| ());
        let mut clients = PLAYERS.map(|name| {
            let mut client = server.connect();
            client.log_in(name, PASSWORD);
            client.enter_game();
            client
        });
        // An alarm is different. The game reports it and carries on.
        ring_alarm(&server, build);
        clients[0].send("say these are my last words");
        clients[1].expect("my last words");
        let saves = || PLAYERS.map(|name| fs::read(world.save_path(name)).unwrap());
        let last = saves();
        let beside = world.lib().join("panic.d");
        fs::create_dir_all(beside.join(format!("{NOT_SAVED}.tmp"))).unwrap();
        match build {
            // It hears the signal between two pulses, whenever it comes.
            Build::Port => {
                server.signal(libc::SIGABRT);
                let ended = server.wait(Duration::from_secs(30)).expect("it goes on");
                assert_eq!(ended.signal(), Some(libc::SIGABRT));
            }
            _ => server.crash(),
        }
        for name in PLAYERS {
            let saved = fs::read(beside.join(name)).ok();
            let saved = saved.map(|save| Save::decode(&save).unwrap());
            assert_eq!(saved.is_some(), name != NOT_SAVED, "{build:?}: {name}");
        }
        assert_eq!(saves(), last, "{build:?}");
        let log = world.log();
        assert!(log.contains(ALARM), "{build:?}");
        assert!(
            log.contains("my last words"),
            "{build:?}: {}",
            tail(&log, 60)
        );
    });
}

const ALARM: &str = "Signal received. Ignoring.";

// A pulse can read a command after it has already checked for alarms. Before asking the
// server to end, let it take the alarm and show that it still takes commands afterwards.
fn ring_alarm(server: &Server<'_>, build: Build) {
    assert!(!server.world.log().contains(ALARM), "{build:?}");
    server.signal(libc::SIGALRM);
    let start = Instant::now();
    while !server.world.log().contains(ALARM) {
        assert!(start.elapsed() < Duration::from_secs(30), "{build:?}");
        sleep(Duration::from_millis(50));
    }
}

/// Whoever does no pulse any more is ended. Whoever does goes on, however long the processor works.
/// Only in Rust: the C++ server has 15 minutes that nobody can change.
#[test]
fn a_server_that_hangs_ends() {
    let world = World::new("hangs");
    let launch = |adjust: &dyn Fn(&mut Command)| {
        world.launch(Build::Port, |command| {
            // So the processor has always something to do.
            World::hurry(command, 1);
            adjust(command);
        })
    };
    let is_short = |command: &mut Command| {
        command.env("PATIENCE_MS", "1000");
    };
    let mut server = launch(&is_short);
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    assert_eq!(server.wait(Duration::from_secs(5)), None, "ended");
    server.stop();

    let hangs = |adjust: &dyn Fn(&mut Command)| {
        let mut server = launch(&|command| {
            command.env("HANGS", "yes");
            adjust(command);
        });
        assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
        let client = server.dial(false);
        let start = Instant::now();
        while !world.log().contains("It hangs.") {
            sleep(Duration::from_millis(50));
            assert!(start.elapsed() < Duration::from_secs(30), "it goes on");
        }
        (server, client)
    };
    let ends = |mut server: Server<'_>| {
        let ended = server.wait(Duration::from_secs(60)).expect("it hangs");
        assert_eq!(ended.signal(), Some(libc::SIGABRT));
    };
    let (server, _client) = hangs(&is_short);
    ends(server);
    assert!(
        world.log().contains("CHECKPOINT"),
        "{}",
        tail(&world.log(), 30)
    );

    // Whoever does not want to wait for 15 minutes sends it two signals.
    let (mut server, _client) = hangs(&|_| ());
    server.signal(libc::SIGABRT);
    assert_eq!(server.wait(Duration::from_secs(2)), None, "ended");
    server.signal(libc::SIGABRT);
    ends(server);
    world.delete();
    conformance::inventory::behavior::shows_behaviors(
        "port::a_server_that_hangs_ends",
        &[conformance::inventory::behavior::Observation::rust_only(
            "operator",
            "15 minutes of CPU time without a pulse",
            "port::a_server_that_hangs_ends",
            "watchdog:cpu_without_pulse",
            "hang_timeout",
            "signal=SIGABRT",
        )],
    );
}

/// A failed write of the log must not stop play. Linux has a full disk
/// for this. On macOS give the server a read-only descriptor instead.
#[test]
fn the_game_goes_on_without_a_log() {
    use std::io::Write;

    both("full", |world, build| {
        let mut server = world.launch(build, |command| {
            World::hurry(command, QUICK);
            let (mut log, why) = if cfg!(target_os = "macos") {
                (fs::File::open("/dev/null").unwrap(), libc::EBADF)
            } else {
                (
                    fs::File::options().write(true).open("/dev/full").unwrap(),
                    libc::ENOSPC,
                )
            };
            assert_eq!(log.write_all(b"x").unwrap_err().raw_os_error(), Some(why));
            command.stdout(log.try_clone().unwrap()).stderr(log);
        });
        // It cannot say when it is ready.
        let start = Instant::now();
        let mut ann = loop {
            let ended = server.ended();
            assert_eq!(ended, None, "{build:?} ended");
            assert!(start.elapsed() < Duration::from_secs(90), "{build:?}");
            match server.try_connect() {
                Some(client) => break client,
                None => sleep(Duration::from_millis(50)),
            }
        };
        ann.create("propann", PASSWORD);
        ann.enter_game();
        ann.send("say hello");
        ann.expect("You say 'hello'");
        ann.leave();
        save_of(world, "propann");
        assert_eq!(world.log(), "", "{build:?} could write");
        server.stop();
    });
}

/// On macOS the server can run out of files during startup at twelve.
/// The limit and the number of callers rise together, so even after a
/// successful startup the last caller must wait for a free descriptor.
const FEW_FILES: libc::rlim_t = if cfg!(target_os = "macos") { 32 } else { 12 };

fn has_few_files(command: &mut Command) {
    let few = || {
        let limit = libc::rlimit {
            rlim_cur: FEW_FILES,
            rlim_max: FEW_FILES,
        };
        // SAFETY: setrlimit(2) reads one struct, and is allowed after a fork.
        match unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    };
    // SAFETY: `few` allocates nothing and takes no lock.
    unsafe { command.pre_exec(few) };
}

/// Whoever finds no room waits until somebody leaves. The log says why once, and not in each pulse.
#[test]
fn whoever_cannot_be_let_in_waits() {
    const GREETING: &str = "wish to be known? ";
    let world = World::new("few-files");
    let server = ready(&world, Build::Port, has_few_files);
    let mut clients: Vec<_> = (0..FEW_FILES).map(|_| server.dial(false)).collect();
    let mut first = clients.remove(0);
    first.expect(GREETING);
    let mut last = clients.pop().unwrap();
    // The game tries to let one visitor in per turn. Each reply to the
    // first visitor shows that another turn has actually passed. A name
    // with a digit keeps the visitor at the prompt without opening a file.
    for _ in 0..FEW_FILES {
        types(&mut first, "1", "Illegal name, please try another.Name: ");
    }
    assert!(!last.poll(), "there was room for all");
    let log = world.log();
    let why = io::Error::from_raw_os_error(libc::EMFILE);
    assert_eq!(log.matches("Nobody can be let in: ").count(), 1, "{log}");
    assert!(
        log.contains(&format!("Nobody can be let in: {why}")),
        "{log}"
    );

    // On Linux, EMFILE leaves the waiting connection in the listen queue.
    // On macOS, XNU aborts queued connections on EMFILE, so drop the other
    // clients, wait one confirmed turn for Phase::Input to free their
    // descriptors, and verify a fresh visitor is greeted.
    let mut visitor = if cfg!(target_os = "macos") {
        drop(last);
        drop(clients);
        types(&mut first, "1", "Illegal name, please try another.Name: ");
        first.hang_up();
        server.dial(false)
    } else {
        first.hang_up();
        drop(clients);
        last
    };
    visitor.expect(GREETING);
    server.stop();
    world.delete();
}

/// From the room where a newcomer begins to the board that is for everybody.
const TO_THE_BOARD: [&str; 5] = ["down", "down", "north", "north", "north"];

fn walks(client: &mut Client, way: &[&str], to: &str) {
    for step in way {
        types(client, step, "Exits:");
    }
    types(client, "look", to);
}

/// Comes into the game, new or not, and walks to the board that is for everybody.
fn at_the_board(server: &Server, name: &str, is_new: bool) -> Client {
    let mut client = server.connect();
    if is_new {
        client.create(name, PASSWORD);
    } else {
        types(&mut client, name, "Password: ");
        types(&mut client, PASSWORD, "PRESS RETURN: ");
        types(&mut client, "", "Pick one: ");
    }
    client.enter_game();
    walks(&mut client, &TO_THE_BOARD, "The Writing Room");
    client
}

/// What somebody writes on a board is there for others when it ends, also when they lose the link in the
/// middle, and when the server has started again.
#[test]
fn a_message_stays_on_the_board() {
    both("board", |world, build| {
        let server = ready(world, build, |_| ());
        let mut ann = at_the_board(&server, "propann", true);
        let mut bob = at_the_board(&server, "propbob", true);
        let list = types(&mut bob, "look at board", " messages on the board.");
        let count = list.split("There are ").nth(1).unwrap();
        let count: usize = count.split(' ').next().unwrap().parse().unwrap();
        // The rest of a long list.
        bob.send("q");
        for (n, ends) in [(1, true), (2, false)] {
            let write = format!("write for {n} friends");
            types(&mut ann, &write, "Write your message.");
            types(&mut bob, "write another", "someone has stolen the pen");
            ann.send(format!("The text of {n}."));
            if ends {
                ann.send("@");
                types(&mut ann, "save", "Saving.");
            } else {
                ann.hang_up();
                bob.expect("Propann has lost ");
            }
            let read = format!("read {}", count + n);
            let text = types(&mut bob, &read, &format!("The text of {n}."));
            assert!(
                text.contains(&format!("Propann/  for {n} friends")),
                "{text}"
            );
        }
        bob.leave();
        server.stop();
        let server = ready(world, build, |_| ());
        let mut bob = at_the_board(&server, "propbob", false);
        types(&mut bob, &format!("read {}", count + 2), "The text of 2.");
        bob.leave();
        server.stop();
    });
}

/// Somebody new, who is a god as they come into the game.
fn a_god(server: &Server, name: &str) -> Client {
    /// `GCMD_REDIT`
    const COMMANDS: i32 = 1 << 1;
    let mut god = server.connect();
    god.create(name, PASSWORD);
    let mut save = save_of(server.world, name);
    (save.trust, save.god_info[1]) = (9, COMMANDS);
    fs::write(server.world.save_path(name), save.encode()).unwrap();
    god.enter_game();
    god
}

/// Gods write one text for everybody at a time. Nobody changes meanwhile which one it is, it waits until it
/// is in its file, and whoever has written nothing has nothing for a file.
#[test]
fn gods_write_the_news() {
    const SAVED_NOT: &str = "It could not be saved, and the log says why.";
    on_both("news", |server| {
        let mut ann = a_god(server, "propann");
        let mut ben = a_god(server, "propben");
        let file = |name: &str| server.world.lib().join(name);
        let today = fs::read(file("motd")).unwrap();
        types(&mut ann, "fsave", "There is no file to be saved.");

        types(&mut ann, "fedit news", "Writing news.");
        let refused = types(&mut ben, "fedit motd", "writing a message.");
        assert!(refused.contains("Someone is currently"), "{refused}");
        ann.send("It rains.");
        ann.send("@");
        types(&mut ann, "fedit", "fedit report: show what's ready");
        types(&mut ann, "fedit report", "Filename: news");

        // Nothing takes the place of a folder.
        fs::remove_file(file("news")).unwrap();
        fs::create_dir(file("news")).unwrap();
        types(&mut ben, "fsave", SAVED_NOT);
        fs::remove_dir(file("news")).unwrap();
        types(&mut ben, "fsave", "NEWS saved.");
        types(&mut ben, "news", "It rains.");
        assert_eq!(fs::read(file("news")).unwrap(), b"It rains.\n\r");
        assert_eq!(fs::read(file("motd")).unwrap(), today);

        types(&mut ann, "fedit imotd", "Writing imotd.");
        ann.hang_up();
        ben.expect("Propann has lost ");
        types(&mut ben, "fsave", "There is no file to be saved.");
        types(&mut ben, "fedit imotd", "Writing imotd.");
        ben.send("Mend the clock.@");
        types(&mut ben, "fsave", "IMOTD saved.");
        ben.leave();
        let mut ben = server.connect();
        types(&mut ben, "propben", "Password: ");
        types(&mut ben, PASSWORD, "Mend the clock.");
        types(&mut ben, "", "Pick one: ");
        ben.leave_menu();
    });
}
