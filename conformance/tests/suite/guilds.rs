//! The guilds, in the whole C++ server.

use std::fs;

use conformance::compile::Build;
use conformance::save::Save;
use conformance::session::Game;

use crate::ends::{god, mortal};

/// Whoever was asked for their guild while it is closed had the number 0 from then on, also in their
/// save. All guilds are closed when the server starts, and no god can found one.
#[test]
fn a_closed_guild_keeps_its_members() {
    let mut game = Game::start(Build::Normal);
    let god = god(&mut game);
    let mira = mortal(&mut game);
    let read = game.types(god, "guild add NEW").text();
    assert!(read.contains("there are no empty guild slots"), "{read:?}");
    // They are asked, and saved. Who may be attacked has to be in a guild.
    let has_number = |game: &mut Game, is_open: bool| {
        let read = game.types(god, "who").text();
        assert!(read.contains("Mira"), "{read:?}");
        let read = game.types(mira, "pkill on").text();
        let is_in_one = !read.contains("You must be in a clan");
        assert_eq!(is_in_one, is_open, "{read:?}");
        game.types(mira, "save");
        let file = fs::read(game.lib().join("players.d/m/mira")).unwrap();
        Save::decode(&file).unwrap().guild_info[0]
    };
    game.types(god, "@set gnumber mira 7");
    assert_eq!(has_number(&mut game, false), 7);
    // This one is open from now on.
    game.ask("guild 0");
    game.types(god, "@set gnumber mira 2");
    assert_eq!(has_number(&mut game, true), 2);
    for (line, is_open) in [("guild delete 2", false), ("guild undelete 2", true)] {
        game.types(god, line);
        assert_eq!(has_number(&mut game, is_open), 2, "after {line}");
    }
    game.end();
}
