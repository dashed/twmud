//! The server in Rust, played on through real connections as `login` and `play` do with the C++
//! server. Each story here is told on both, so what it expects of the one is true of the other.

use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use conformance::compile::Build;
use conformance::save::Save;
use conformance::server::{Client, QUICK, Server, World, tail};

use crate::side_by_side;

const PASSWORD: &str = "sesame";
const SERVERS: [Build; 2] = [Build::Normal, Build::Port];
/// Where a newcomer begins, and what is below it.
const PHOENIX: &str = "The Phoenix";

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

/// What the time away has cost, each time that they came into the game in this connection.
fn bills(client: &Client) -> Vec<String> {
    let text = client.transcript();
    let is_a_bill = |line: &&str| line.starts_with("Rent ") || line.starts_with("Char re");
    let lines = text.lines().map(str::trim).filter(is_a_bill);
    lines.map(str::to_owned).collect()
}

/// The way of the first milestone: somebody is made, comes in, looks, walks, speaks, and quits.
#[test]
fn a_newcomer_plays_and_is_saved() {
    on_both("newcomer", |server| {
        let mut ann = server.connect();
        ann.create("propann", PASSWORD);
        let made = save_of(server.world, "propann");
        assert_eq!(made.name, b"Propann");
        ann.enter_game();
        types(&mut ann, "look", PHOENIX);
        let below = types(&mut ann, "down", "Exits:");
        assert!(!below.contains(PHOENIX), "still there:\n{below}");
        types(&mut ann, "say hello", "You say 'hello'");
        // Nobody was in the game before they came from the menu.
        ann.quit();
        ann.enter_game();
        assert_eq!(bills(&ann), ["Rent 0 for 0.0 hours"; 2]);
        ann.leave();
        let left = save_of(server.world, "propann");
        assert_eq!((&left.name, left.birth), (&made.name, made.birth));
        assert!(left.level.iter().any(|level| *level > 0), "{left:?}");
        // They come back with the same password, and with no other.
        let mut ann = server.connect();
        ann.send("propann");
        ann.expect("Password: ");
        types(&mut ann, "simsim", "Wrong password.");
        ann.expect("Password: ");
        types(&mut ann, PASSWORD, "PRESS RETURN: ");
        types(&mut ann, "", "Pick one: ");
        ann.enter_game();
        assert_eq!(bills(&ann), ["Char reconnecting after auto-rent"]);
        ann.leave();
    });
}

/// Two who hear each other. One loses the link and finds the body where it was. Then the player comes
/// again while they are connected, and the end of the old connection, which comes last, changes nothing.
#[test]
fn a_body_waits_for_its_player() {
    on_both("two", |server| {
        let [mut ann, mut bob] = ["propann", "propbob"].map(|name| {
            let mut client = server.connect();
            client.create(name, PASSWORD);
            client.enter_game();
            client
        });
        bob.send("say hello");
        ann.expect("Propbob says 'hello'");
        bob.hang_up();
        ann.expect("Propbob has lost ");

        let comes = |question: &str| {
            let mut bob = server.connect();
            types(&mut bob, "propbob", question);
            types(&mut bob, PASSWORD, "Reconnecting.");
            bob
        };
        let mut old = comes("Password: ");
        ann.expect("Propbob has reconnected.");
        types(&mut old, "say back", "You say 'back'");
        ann.expect("Propbob says 'back'");

        let mut new = comes("Enter Password:");
        types(&mut new, "say again", "You say 'again'");
        ann.expect("Propbob says 'again'");
        old.hang_up();
        types(&mut new, "say still", "You say 'still'");
        let heard = ann.expect("Propbob says 'still'");
        assert!(!heard.contains("has lost"), "{heard}");
        new.leave();
        ann.leave();
        save_of(server.world, "propbob");
    });
}

/// The disk of the log is full. The game goes on all the same.
#[test]
fn the_game_goes_on_without_a_log() {
    both("full", |world, build| {
        let full = || fs::File::options().write(true).open("/dev/full").unwrap();
        let mut server = world.launch(build, |command| {
            World::hurry(command, QUICK);
            command.stdout(full()).stderr(full());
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
        types(&mut ann, "say hello", "You say 'hello'");
        ann.leave();
        save_of(world, "propann");
        assert_eq!(world.log(), "", "{build:?} could write");
        server.stop();
    });
}

/// No more files than these can be open: enough to load the world and for some connections.
const FEW_FILES: libc::rlim_t = 12;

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
    let is_let_in = last.wait_for(&[GREETING], Duration::from_secs(1));
    assert!(is_let_in.is_none(), "there was room for all");
    let refused = || world.log().matches("Nobody can be let in: ").count();
    assert_eq!(refused(), 1, "{}", world.log());

    first.hang_up();
    drop(clients);
    last.expect(GREETING);
    server.stop();
    world.delete();
}
