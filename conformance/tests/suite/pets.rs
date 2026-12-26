//! Whoever buys a pet (`pet_shops` in spec_rooms.c), in the whole game.

use conformance::compile::Build;
use conformance::session::Game;

use crate::sweep::KNOWN_UNDEFINED;

/// The pet shop of the old tower, and behind it the room where the animals wait. No exit leads there.
const SHOP: i64 = 2631;
const BEHIND: i64 = 2632;

/// Whoever plays is no pet, whatever they do behind the shop.
#[test]
fn nobody_buys_somebody_who_plays() {
    let mut game = Game::start(Build::Sanitize);
    game.start_again(1);
    let [god, buyer] = [("zorbane", BEHIND), ("mirabel", SHOP)].map(|(name, room)| {
        let who = game.make(name);
        game.types(who, "1");
        game.see(&format!("place {name} {room}"));
        game.see(&format!("set {name} gold 1000000"));
        who
    });
    game.see("set zorbane trust 9");
    let listed = game.types(buyer, "list").text();
    assert!(!listed.contains("Zorbane"), "{listed}");
    let read = game.types(buyer, "buy zorbane").text();
    let around = game.types(buyer, "look").text();
    assert!(read.contains("There is no such pet!"), "{read}\n{around}");
    let has = game.ask("fields mirabel");
    assert!(has.contains(&"gold 1000000".to_owned()), "{has:?}");
    // The next one has what they ask for, and pays for it.
    game.types(god, "load mob 3092");
    let read = game.types(buyer, "buy beagle Rex").text();
    assert!(read.contains("May you enjoy your pet."), "{read}");
    let seen = game.types(buyer, "look rex").text();
    assert!(seen.contains("'My Name is Rex'"), "{seen}");
    let mut reports = game.sanitizer_reports();
    reports.retain(|report| !KNOWN_UNDEFINED.iter().any(|file| report.starts_with(file)));
    assert_eq!(reports, Vec::<String>::new());
    game.end();
}
