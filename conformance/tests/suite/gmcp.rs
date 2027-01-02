//! GMCP (compat/0063-gmcp.patch) to a client that does not keep up. A message that is cut
//! short would leave the client inside it, taking the game's text for the rest. So the server
//! keeps what the connection does not take, and writes nothing else to it before that.
//!
//! `interpose/slow.c` makes the C++ server's writes to one client stop
//! short. `rust-server.rs` does so where the server hands bytes to its line.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use conformance::asked::Asked;
use conformance::compile::Build;
use conformance::server::{Client, Server, World};
use conformance::{insert, interposer};
use serde_json::{Value, json};
use tw::telnet::encode_gmcp;

use crate::side_by_side;

/// Microseconds. The 120 pulses that a client may be stuck are then 3.6 seconds.
const PULSE: u32 = 30_000;
const STUCK_PULSES: u32 = 120;
const PATIENCE: Duration = Duration::from_secs(30);

fn both(reference: Build, task: fn(Build)) {
    let run = |build| Box::new(move || task(build)) as Box<dyn FnOnce() + Send>;
    side_by_side([reference, Build::Port].map(run).into());
}

fn slow_file(world: &World) -> PathBuf {
    world.root.join("slow")
}

fn launch(world: &World, build: Build, seed: u64) -> Server<'_> {
    let mut server = world.launch(build, |command: &mut Command| {
        World::hurry(command, PULSE);
        if build != Build::Port {
            world.watch(command, build);
            insert(command, &interposer("slow"));
        }
        command.env("SLOW_FILE", slow_file(world));
        command.env("SLOW_SEED", seed.to_string());
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    server
}

/// Put `mode` in force for this client, all at once.
fn slow_down(world: &World, client: &Client, mode: &str) {
    let new = world.root.join("slow.new");
    fs::write(&new, format!("{} {mode}\n", client.port())).unwrap();
    fs::rename(new, slow_file(world)).unwrap();
}

/// The messages so far, each of which must be whole: a name that the server uses, and JSON.
fn messages(client: &Client) -> Vec<(String, Value)> {
    let read = |message: &Vec<u8>| {
        let text = std::str::from_utf8(message).expect("GMCP is UTF-8");
        let (name, body) = text.split_once(' ').unwrap_or((text, ""));
        let known = ["Char.Name", "Room.Info", "Char.Vitals", "Char.Appearance"].contains(&name);
        let body: Value = serde_json::from_str(body)
            .ok()
            .filter(|_| known)
            .unwrap_or_else(|| panic!("a broken message: {text:?}"));
        if name == "Char.Appearance" {
            // Every replacement is whole, including updates on a slow
            // connection. Only the name and kind of each line are public.
            assert_eq!(body.as_object().unwrap().len(), 4);
            assert!(
                body.get("equipment")
                    .is_some_and(|v| v.is_object() || v.is_null())
            );
            assert!(
                body["states"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(Value::is_string)
            );
            for entry in body["effects"].as_array().unwrap() {
                assert_eq!(entry.as_object().unwrap().len(), 2);
                assert!(entry["name"].is_string());
                assert!(matches!(entry["kind"].as_str(), Some("skill" | "spell")));
            }
            assert!(body["more"].is_boolean());
        }
        (name.to_owned(), body)
    };
    client.gmcp.iter().map(read).collect()
}

/// A fresh connection gets all four panels in order, even when the
/// character was already in the game. Read after the following command.
pub(super) fn first_panels(client: &Client, player: &str) -> Value {
    display(&messages(client), player)
}

fn display(heard: &[(String, Value)], player: &str) -> Value {
    let [who, place, points, appearance, ..] = heard else {
        panic!("no complete display for {player}: {heard:?}");
    };
    assert_eq!(who.0, "Char.Name");
    assert_eq!(who.1, json!({"name": player}));
    assert_eq!(place.0, "Room.Info");
    assert_eq!(points.0, "Char.Vitals");
    for key in ["hp", "maxhp", "mana", "maxmana", "move", "maxmove"] {
        assert!(points.1[key].is_i64(), "{player}: {points:?}");
    }
    assert_eq!(appearance.0, "Char.Appearance");
    assert!(appearance.1["equipment"].is_object(), "{appearance:?}");
    place.1.clone()
}

fn room(client: &Client) -> Option<i64> {
    let all = messages(client);
    let last = all.iter().rev().find(|(name, _)| name == "Room.Info")?;
    last.1["num"].as_i64()
}

pub(super) fn wait_for_room(client: &mut Client, number: i64) {
    let start = Instant::now();
    while room(client) != Some(number) {
        assert!(!client.closed, "the server closed the connection");
        assert!(
            start.elapsed() < PATIENCE,
            "still in {:?}, not {number}; the game said {:?}",
            room(client),
            conformance::server::tail(&client.transcript(), 5)
        );
        client.poll();
    }
}

/// Fountain Square, and what changes the player's room and ends there. A sleeper is told of
/// no room, and it costs no movement points. Who wakes is sitting, and cannot walk yet.
pub(super) const SQUARE: i64 = 3005;
const AROUND: [&str; 5] = ["sleep", "wake", "stand", "north", "south"];

fn at_the_square(server: &Server, name: &str) -> Client {
    let mut client = server.connect_gmcp();
    client.create(name, "secret1");
    client.enter_game();
    for _ in 0..2 {
        client.send("down");
    }
    wait_for_room(&mut client, SQUARE);
    client
}

#[test]
fn a_slow_client_gets_every_message_whole_and_the_newest_last() {
    both(Build::Sanitize, in_parts);
}

fn in_parts(build: Build) {
    let seed = Asked::ConformanceSeed.number().unwrap_or(1);
    let world = World::for_client(&format!("gmcp-slow-{build:?}"));
    let server = launch(&world, build, seed);
    // While the client's input waits, only what others do makes the game write to it.
    let mut talker = at_the_square(&server, "Talker");
    let mut client = at_the_square(&server, "Slowly");
    slow_down(&world, &client, "some");
    let before = client.gmcp.len();
    for _ in 0..15 {
        for command in AROUND {
            client.send(command);
            talker.send("say hello there");
        }
        client.send_raw(&encode_gmcp(b"Core.Supports.Set [\"Room 1\"]"));
        client.poll();
        talker.poll();
    }
    // The last step: a room where the client has not been, so no older message can be it.
    client.send("south");
    client.send("south");
    wait_for_room(&mut client, SOUTH);
    assert!(
        client.gmcp.len() > before + 30,
        "too few messages to say anything: {}",
        client.gmcp.len() - before
    );
    drop(server);
    assert_eq!(world.sanitizer_reports(), Vec::<String>::new());
    if build == Build::Port {
        assert!(
            world
                .log()
                .contains("Stopped in the middle of a GMCP message.")
        );
    } else {
        world.shows_commands("gmcp::a_slow_client_gets_every_message_whole_and_the_newest_last");
    }
    world.delete();
}

/// Two south of [`SQUARE`]: Old Tower Square.
const SOUTH: i64 = 3025;

#[test]
fn a_client_that_reads_nothing_is_dropped_and_holds_up_nobody() {
    both(Build::Normal, dropped);
}

fn dropped(build: Build) {
    let world = World::for_client(&format!("gmcp-stuck-{build:?}"));
    let server = launch(&world, build, 1);
    let mut other = server.watching_refusal().unwrap();
    other.create("Quickly", "secret1");
    other.enter_game();
    let mut stuck = at_the_square(&server, "Stuckly");
    // Finish the updates for the walk down to the square before
    // interrupting the next one. Remember the destination it showed.
    stuck.send("save");
    stuck.expect("Saving.");
    let before = messages(&stuck);
    let (_, square) = before
        .iter()
        .rfind(|(kind, _)| kind == "Room.Info")
        .unwrap();
    assert_eq!(square["num"], SQUARE);
    let south = square["exits"]["s"]["to"].as_i64().unwrap();
    assert_ne!(south, SQUARE);
    assert_ne!(south, SOUTH);
    slow_down(&world, &stuck, "cut");
    // Ask for two steps together. The unfinished panel after the first
    // keeps the next one waiting until this connection goes away.
    stuck.send_raw(&tw::telnet::encode_input(b"south\nsouth\n"));
    let start = Instant::now();
    let mut slowest = Duration::ZERO;
    while !stuck.closed {
        assert!(start.elapsed() < PATIENCE, "never dropped");
        stuck.poll();
        let asked = Instant::now();
        other.send("qqend");
        other.expect("Wanna try typing that again?");
        slowest = slowest.max(asked.elapsed());
    }
    let waited = start.elapsed();
    let least = Duration::from_micros(u64::from(PULSE * STUCK_PULSES));
    assert!(waited >= least, "dropped after {waited:?} already");
    assert!(slowest < least / 2, "the other player waited {slowest:?}");
    assert_eq!(room(&stuck), Some(SQUARE), "the cut panel was incomplete");
    if build == Build::Port {
        assert!(
            world
                .log()
                .contains("Stopped in the middle of a GMCP message.")
        );
    }

    // As after any lost line: the character is still there, one step on, and can be taken up.
    fs::remove_file(slow_file(&world)).unwrap();
    let mut back = server.connect_gmcp();
    back.send("Stuckly");
    back.expect("Password: ");
    back.send("secret1");
    back.expect("Reconnecting.");
    back.send("save");
    back.expect("Saving.");
    let here = first_panels(&back, "Stuckly");
    assert_eq!(here["num"], south, "the step south was taken");
    assert_eq!(room(&back), Some(south), "the second step did not follow");
    assert!(other.heard_no_panels());
    server.stop();
    #[cfg(target_os = "linux")]
    crate::stories::browser::after_drop(&stuck, &back, SQUARE, south);
    world.delete();
}

// When the server confirms the change the real parser answers
// once, with three bytes. The next command marks the end of a read.
fn choose(client: &mut Client, choice: u8) {
    client.send_raw(&[255, choice, 201]);
    client.send("save");
    let sent = client.sent;
    client.expect("Saving.");
    assert_eq!(client.sent - sent, 3);
}

/// The player moves from the page to a text client while a panel
/// is on its way. The old connection ends with that change.
fn changes_windows(world: &World, server: &Server, page: &mut Client) {
    let mut next = server.watching_refusal().unwrap();
    next.send("Painter");
    next.expect("Enter Password:");
    // Finish any panels already on their way before cutting the next one.
    choose(page, 254); // DONT

    slow_down(world, page, "cut");
    let protocol = |client: &Client| client.taken - client.received().len() as u64;
    let before = protocol(page);
    let panels = page.gmcp.len();
    page.send_raw(&[255, 253, 201]); // DO
    let sent = page.sent;
    let start = Instant::now();
    // Read past IAC WILL GMCP and IAC SB GMCP into the first panel.
    while protocol(page) <= before + 6 {
        assert!(!page.closed && start.elapsed() < PATIENCE);
        page.poll();
    }
    assert_eq!(page.sent - sent, 3);
    assert_eq!(page.gmcp.len(), panels, "only part of the panel arrived");

    next.send("secret1");
    next.expect("Csocketed.");
    next.expect("Reconnecting.");
    next.send("save");
    next.expect("Saving.");
    assert!(next.heard_no_panels());
    // The new client has already played. Do not wait for the full
    // timeout of a blocked client on the old connection.
    assert!(!page.is_open(Duration::from_secs(1)));
    assert_eq!(page.gmcp.len(), panels);
}

/// Whether the game colours what it tells this player.
fn coloured(client: &mut Client) -> bool {
    client.send("score");
    client.expect("You are ");
    client.expect("bare handed");
    client.send("save");
    let score = client.transcript();
    client.expect("Saving.");
    score[score.rfind("You have:").unwrap()..].contains("\x1b[31m")
}

#[test]
fn a_new_character_has_colour_where_the_client_can_show_it() {
    both(Build::Normal, colours);
}

fn colours(build: Build) {
    let world = World::for_client(&format!("gmcp-colour-{build:?}"));
    let server = launch(&world, build, 1);
    let mut page = server.connect_gmcp();
    assert_eq!(
        page.sent, 3,
        "the only reply before the name is IAC DO GMCP"
    );
    page.create("Painter", "secret1");
    page.enter_game();
    assert!(coloured(&mut page), "no colour in a client that takes GMCP");
    // The message of the day, as a new character gets it: lib/motd says $CMFLoWeR.
    assert!(page.transcript().contains("\x1b[35;1mFLoWeR"));
    assert!(!page.transcript().contains("$C"));
    let mut plain = server.watching_refusal().unwrap();
    assert_eq!(plain.sent, 3, "one IAC DONT GMCP before the name");
    plain.create("Plain", "secret1");
    plain.enter_game();
    assert!(!coloured(&mut plain), "colour nobody asked for");
    assert!(plain.heard_no_panels());
    assert!(plain.transcript().contains("FLoWeR has given us"));
    assert!(!plain.transcript().contains("$C"));

    switches(&mut page);

    // The player's own choice stays, whatever they connect with next.
    page.send("color");
    page.expect("ANSI color mode off.");
    page.leave();
    let mut page = server.connect_gmcp();
    page.log_in("Painter", "secret1");
    page.enter_game();
    assert!(
        !coloured(&mut page),
        "colour is back after it was turned off"
    );
    changes_windows(&world, &server, &mut page);
    drop(server);
    world.delete();
}

/// The same connection plays with panels, then with just text,
/// then with panels again. No password or echo command in this part.
fn switches(page: &mut Client) {
    choose(page, 254); // DONT
    let before = page.gmcp.len();
    let wire = page.taken;
    let text = page.received().len();
    for line in ["down", "down", "save"] {
        page.send(line);
    }
    page.expect("Saving.");
    // Even a panel ignored by the parser would add bytes on the wire.
    assert_eq!(page.taken - wire, (page.received().len() - text) as u64);
    assert_eq!(page.gmcp.len(), before);

    choose(page, 253); // DO
    page.send("save");
    page.expect("Saving.");
    let here = display(&messages(page)[before..], "Painter");
    assert_eq!(here["num"], SQUARE);

    // Asking again brings all four, even when nothing has changed.
    for request in ["Core.Supports.Set", "Core.Supports.Add"] {
        let start = page.gmcp.len();
        page.send_raw(&encode_gmcp(request.as_bytes()));
        // The first reply can precede the panels, the second cannot.
        for _ in 0..2 {
            page.send("save");
            page.expect("Saving.");
        }
        let sent = messages(page);
        let fresh = &sent[start..];
        let at = fresh
            .iter()
            .position(|(kind, _)| kind == "Char.Name")
            .unwrap();
        assert_eq!(display(&fresh[at..], "Painter"), here);
    }
}
