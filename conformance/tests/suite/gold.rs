//! What becomes of gold, in the whole game.

use conformance::compile::Build;
use conformance::session::{Game, hex};

/// Whoever is given gold has a program for it, and the server made a pile of coins for that. It ended
/// itself when there were none to make it of.
#[test]
fn a_gift_of_nothing_ends_no_server() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let [god, player] = ["zorbane", "mirabel"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} 373"));
        client
    });
    game.see("set zorbane trust 9");
    game.see("set mirabel gold 0");
    // What the player reads of it, and the god who stands beside them.
    let types = |game: &mut Game, line: &str| {
        game.send(player, line);
        let seen = game.see("pulse");
        [player, god].map(|client| seen.clients[&client].text())
    };
    // Monsters of the first city, as they are in the files.
    for (number, name) in [(3065, "beggar"), (3072, "guard"), (3061, "janitor")] {
        let line = hex(format!("load mob {number}").as_bytes());
        game.see(&format!("do zorbane {line}"));
        let [read, seen] = types(&mut game, &format!("give 0 coins {name}"));
        assert!(read.contains("Ok."), "{name}: {read:?}");
        assert!(!seen.contains("gives some gold"), "{name}: {seen:?}");
    }
    // One coin is a gift, and it goes to them.
    game.see("set mirabel gold 1");
    let [read, seen] = types(&mut game, "give 1 coins beggar");
    assert!(read.contains("Ok."), "{read:?}");
    assert!(seen.contains("gives some gold to"), "{seen:?}");
    let [read, _] = types(&mut game, "gold");
    assert!(read.contains("You carry 0 gold"), "{read:?}");
    game.end();
}
