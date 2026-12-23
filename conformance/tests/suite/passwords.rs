//! Playing without passwords: the server option -n (`tw serve --no-passwords`, patch 0060).
//! A name that has a save goes where the right password would lead, without a password being
//! asked for, and the stored password stays as it was. Everything else is as without -n.

use std::fs;
use std::time::{Duration, Instant};

use conformance::compile::Build;
use conformance::playable::{PASSWORD, character, hash, named, now};
use conformance::save::Save;
use conformance::server::{Client, Server, World, tail};
use ephyra::Source;

use crate::sweep::{QUIET_ROOM, quiet_world};

/// A character whose password nobody knows, as with the old characters.
const UNKNOWN: &str = "proppwa";
/// A character whose password is [`PASSWORD`].
const KNOWN: &str = "proppwb";
/// A character made on the server with -n.
const MADE: &str = "proppwn";
const MADE_PASSWORD: &str = "chosen";

/// What the server says when it asks for the password of a character that has a save: when
/// nobody plays it, and when somebody does.
const ASKED: [&str; 2] = ["Password: ", "Enter Password:"];

/// Short pulses, as in `login`: each step of logging in waits for one.
const PULSE_US: u32 = 10_000;

const PATIENCE: Duration = Duration::from_secs(20);

fn seed() -> u64 {
    match std::env::var("CONFORMANCE_SEED") {
        Ok(seed) => seed.parse().expect("CONFORMANCE_SEED is a number"),
        Err(_) => now() as u64,
    }
}

fn stored_password(world: &World, name: &str) -> Vec<u8> {
    let bytes = fs::read(world.save_path(name)).unwrap();
    Save::decode(&bytes)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .password
}

/// Read until `wanted` comes; fail if one of `never` comes first.
fn reach(client: &mut Client, wanted: &str, never: &[&str], what: &str) {
    let texts: Vec<&str> = [wanted].into_iter().chain(never.iter().copied()).collect();
    match client.wait_for(&texts, Duration::from_secs(20)) {
        Some((0, _)) => {}
        found => panic!(
            "{what}: {:?} instead of {wanted:?}; the session ended with:\n{}",
            found.map(|(i, _)| texts[i]),
            tail(&client.transcript(), 25)
        ),
    }
}

/// How often the server has logged that it closed a connection of `name`.
fn closed_links(world: &World, name: &str) -> usize {
    let mut title = name.to_string();
    title[..1].make_ascii_uppercase();
    world
        .log()
        .matches(&format!("Closing link to: {title}."))
        .count()
}

/// How often the server has logged `line`.
fn logged(world: &World, line: &str) -> usize {
    world.log().matches(line).count()
}

/// What a web page can make a browser send to the game port: a request whose first line has
/// a '/', then lines of the page's choice, here the name of a character with a save and the
/// answers that would go on. The connection closes before any of them is read as a name. So
/// does one whose first line is longer than the server takes, and is cut. A name that is
/// only mistyped, with no '/', is asked for again.
fn web_requests(server: &Server, world: &World, who: &str) {
    let mut title = KNOWN.to_string();
    title[..1].make_ascii_uppercase();
    let opened = [
        format!("Losing player: {title}"),
        format!("Closing link to: {title}."),
    ];
    let opened = || opened.iter().map(|line| logged(world, line)).sum::<usize>();
    // A connection gets a character with no name at once; it is lost when nobody named it.
    let closed = || logged(world, "Losing player: unnamed");
    let body = format!("{KNOWN}\r\n\r\n1\r\n");
    for address in ["/".to_string(), format!("/{}", "x".repeat(1999))] {
        let what = format!(
            "{who}: a web request to an address of {} characters",
            address.len()
        );
        let (opened_before, closed_before) = (opened(), closed());
        let mut browser = server.connect();
        browser.send_raw(
            format!(
                "POST {address} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
                 Content-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
        assert!(
            !browser.is_open(Duration::from_secs(5)),
            "{what}: the connection is still open:\n{}",
            tail(&browser.transcript(), 10)
        );
        let start = Instant::now();
        while opened() == opened_before && closed() == closed_before {
            assert!(
                start.elapsed() < PATIENCE,
                "{what}: the server did not log the end of the connection"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            opened(),
            opened_before,
            "{what}: the character was opened:\n{}",
            tail(&browser.transcript(), 10)
        );
        for prompt in ["PRESS RETURN: ", "Password: ", "Pick one: "] {
            assert!(
                !browser.transcript().contains(prompt),
                "{what}: answered with {prompt:?}"
            );
        }
    }
    let mut typist = server.connect();
    typist.send("pr0ppwb");
    typist.expect("Illegal name, please try another.");
    typist.send(KNOWN);
    let wanted = ["PRESS RETURN: ", "Password: "];
    assert!(
        typist.wait_for(&wanted, PATIENCE).is_some(),
        "{who}: a mistyped name was not asked for again:\n{}",
        tail(&typist.transcript(), 10)
    );
    typist.hang_up();
}

/// Make a character called `name`, up to the stage `stage`: 0 has given the name, 1 has said
/// that it is right, 2 has chosen a password.
fn start_making(server: &Server, name: &str, stage: usize) -> Client {
    let mut maker = server.connect();
    maker.send(name);
    maker.expect("(Y/N)? ");
    if stage >= 1 {
        maker.send("y");
        maker.expect("Give me a password for ");
    }
    if stage >= 2 {
        maker.send(PASSWORD);
        maker.expect("retype password: ");
        maker.send(PASSWORD);
        maker.expect("1) ");
    }
    maker
}

/// Go on making the character from [`start_making`], into the game.
fn finish_making(maker: &mut Client, stage: usize) {
    if stage < 1 {
        maker.send("y");
        maker.expect("Give me a password for ");
    }
    if stage < 2 {
        maker.send(PASSWORD);
        maker.expect("retype password: ");
        maker.send(PASSWORD);
        maker.expect("1) ");
    }
    maker.make();
    maker.enter_game();
}

/// With -n: a name goes to the menu, or back into the game when the character plays or is
/// link-dead, with no password asked for; the stored password stays as it was, after a save
/// and after a clean stop; a new character still chooses a password; a name that someone is
/// still making a character with is not handed over. Then, without -n, the password is asked
/// for again, and a wrong one is refused. With and without -n, a web request does not reach
/// a character.
#[test]
fn no_passwords_lets_names_in_and_keeps_the_passwords() {
    let seed = seed();
    let who = format!("CONFORMANCE_SEED={seed}");
    let world = quiet_world("passwords");
    let mut g = Source::new(seed, 30);
    // A password hash that no password is known for: what crypt(3) gives is 13 of these.
    let alphabet: Vec<u8> = (b'.'..=b'9')
        .chain(b'A'..=b'Z')
        .chain(b'a'..=b'z')
        .collect();
    let unknown: Vec<u8> = (0..13).map(|_| *g.pick(&alphabet)).collect();
    for (name, password) in [(UNKNOWN, unknown.clone()), (KNOWN, hash(PASSWORD))] {
        let mut save = named(character(&mut g), name);
        save.home = QUIET_ROOM;
        save.password = password;
        fs::write(world.save_path(name), save.encode()).unwrap();
    }

    let mut server = world.launch_with(Build::Normal, &["-n"], |c| World::hurry(c, PULSE_US));
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));

    // To the menu, and into the game.
    let mut first = server.connect();
    first.send(UNKNOWN);
    reach(
        &mut first,
        "PRESS RETURN: ",
        &ASKED,
        &format!("{who}: log in"),
    );
    first.send("");
    reach(&mut first, "Pick one: ", &ASKED, &format!("{who}: log in"));
    first.enter_game();
    assert_eq!(
        stored_password(&world, UNKNOWN),
        unknown,
        "{who}: after a save"
    );

    // Take over the character, which plays.
    let mut second = server.connect();
    second.send(UNKNOWN);
    reach(
        &mut second,
        "Reconnecting.",
        &ASKED,
        &format!("{who}: take over"),
    );
    assert!(
        !first.is_open(Duration::from_secs(2)),
        "{who}: the connection that was taken over is still open"
    );
    second.send("save");
    second.expect("Saving.");

    // Back to the character after its line dropped.
    let before = closed_links(&world, UNKNOWN);
    second.hang_up();
    let start = Instant::now();
    while closed_links(&world, UNKNOWN) == before {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{who}: no link dropped"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut third = server.connect();
    third.send(UNKNOWN);
    reach(
        &mut third,
        "Reconnecting.",
        &ASKED,
        &format!("{who}: link-dead"),
    );
    third.send("save");
    third.expect("Saving.");
    assert_eq!(
        stored_password(&world, UNKNOWN),
        unknown,
        "{who}: after saves"
    );

    // A new character chooses a password.
    let mut maker = server.connect();
    maker.create(MADE, MADE_PASSWORD);
    maker.enter_game();
    maker.leave();

    web_requests(&server, &world, &who);

    // A name that someone is making a character with, at three stages of making it.
    let handed_over = [
        "Reconnecting.",
        "PRESS RETURN: ",
        "Pick one: ",
        "Csocketed.",
    ];
    for stage in 0..3 {
        let name = ["proppwc", "proppwd", "proppwe"][stage];
        let what = format!("{who}: a name being made, stage {stage}");
        let mut maker = start_making(&server, name, stage);
        let mut other = server.connect();
        other.send(name);
        let mut prompts = handed_over.to_vec();
        prompts.extend(ASKED);
        if let Some((i, _)) = other.wait_for(&prompts, Duration::from_secs(5)) {
            assert!(
                i >= handed_over.len(),
                "{what}: handed over:\n{}",
                tail(&other.transcript(), 25)
            );
            other.send("wrong");
            assert!(
                other
                    .wait_for(&handed_over, Duration::from_secs(1))
                    .is_none(),
                "{what}: handed over after a password:\n{}",
                tail(&other.transcript(), 25)
            );
        }
        other.hang_up();
        assert!(
            maker.is_open(Duration::from_millis(200)),
            "{what}: the connection making the character was closed:\n{}",
            tail(&maker.transcript(), 5)
        );
        finish_making(&mut maker, stage);
        maker.leave();
    }

    // The character still plays, and is saved at a clean stop.
    server.stop();
    assert_eq!(
        stored_password(&world, UNKNOWN),
        unknown,
        "{who}: after a stop"
    );

    // Without -n.
    let mut server = world.launch(Build::Normal, |c| World::hurry(c, PULSE_US));
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    web_requests(&server, &world, &who);
    let mut client = server.connect();
    for (name, wrong, right) in [
        (KNOWN, "wrong", Some(PASSWORD)),
        (MADE, PASSWORD, Some(MADE_PASSWORD)),
        (UNKNOWN, PASSWORD, None),
    ] {
        client.send(name);
        client.expect("Password: ");
        client.send(wrong);
        client.expect("Wrong password.");
        client.expect("Password: ");
        let Some(right) = right else { break };
        client.send(right);
        client.expect("PRESS RETURN: ");
        client.send("");
        client.expect("Pick one: ");
        client.enter_game();
        if name == KNOWN {
            // Taking over asks for the password too.
            let mut other = server.connect();
            other.send(name);
            other.expect("Enter Password:");
            other.send("wrong");
            assert!(
                !other.is_open(Duration::from_secs(2)),
                "{who}: wrong take-over"
            );
            client.send("save");
            client.expect("Saving.");
        }
        client.leave();
        client = server.connect();
    }
    drop(client);
    server.stop();
    world.delete();
}

/// The server refuses -n on an address that other machines can reach.
#[test]
fn no_passwords_only_on_this_machine() {
    let world = World::new("passwords-open");
    for options in [["-n", "-b", "0.0.0.0"], ["-b", "0.0.0.0", "-n"]] {
        let mut server = world.launch_with(Build::Normal, &options, |_| {});
        let status = server.wait(Duration::from_secs(20));
        assert!(
            status.is_some_and(|s| !s.success()),
            "{options:?}: {status:?}\n{}",
            tail(&world.log(), 10)
        );
        assert!(!world.log().contains("Entering game loop"), "{options:?}");
    }
    world.delete();
}
