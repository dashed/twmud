//! Whoever mends armor (`RepairGuy` in spec_mobs.c), in the whole game.

use std::fs;

use conformance::compile::Build;
use conformance::session::Game;

/// In the files a leather cap has as many points of armor as it can have, and costs five coins.
const CAP: &str = "\n#3076\n";
const AS_NEW: &str = "\n1 1 0 0\n2 5 1\n";
/// This one lacks its only point, and has no price.
const WORN_OUT: &str = "\n0 1 0 0\n2 -1 1\n";
const REPAIRER: u32 = 3070;
/// A bend in a hallway, where nobody lives.
const ROOM: u32 = 1531;

/// A price is never below nothing.
#[test]
fn nobody_is_paid_for_a_repair() {
    let mut game = Game::start(Build::Normal);
    let file = game.lib().join("tinyworld.obj");
    let mut items = fs::read_to_string(&file).unwrap();
    let cap = items.find(CAP).unwrap();
    let numbers = cap + items[cap..].find(AS_NEW).unwrap();
    items.replace_range(numbers..numbers + AS_NEW.len(), WORN_OUT);
    fs::write(&file, items).unwrap();
    // It reads the files when it starts.
    game.crash();
    game.start_again(1);
    let client = game.make("mirabel");
    game.types(client, "1");
    game.see("set mirabel gold 1000");
    game.see("give mirabel 3076");
    game.see(&format!("place mirabel {ROOM}"));
    game.see(&format!("comes mender {REPAIRER} {ROOM}"));
    let read = game.types(client, "give cap mender").text();
    assert!(read.contains("All fixed."), "{read}");
    assert!(read.contains(" 0 coins."), "{read}");
    let has = game.ask("fields mirabel");
    assert!(has.contains(&"gold 1000".to_owned()), "{has:?}");
    game.end();
    crate::telling::counters::mending();
}
