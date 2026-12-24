//! What somebody typed and ended the server for everybody, in the whole game.

use std::fs;

use conformance::compile::Build;
use conformance::session::Game;

const ROOM: i64 = 373;

/// A god who may do everything, alone in a room.
fn god(game: &mut Game) -> u32 {
    game.start_again(1);
    let god = game.make("zorbane");
    game.types(god, "1");
    game.see(&format!("place zorbane {ROOM}"));
    game.see("set zorbane trust 9");
    god
}

/// The spell takes what it destroys from whoever carries it, and nobody carried this.
#[test]
fn a_clone_that_fails_ends_what_lies_on_the_floor() {
    let mut game = Game::start(Build::Normal);
    let god = god(&mut game);
    fs::create_dir_all(game.lib().join("zone")).unwrap();
    let list = game.lib().join("zone/Zorbane.zon");
    // The biscuits here, each with how many the server counts in the whole game.
    let biscuits = |game: &mut Game| {
        game.types(god, &format!("instazone {ROOM} {ROOM}"));
        let list = fs::read_to_string(&list).unwrap();
        let biscuits = list
            .lines()
            .filter_map(|line| line.strip_prefix("O 0 3013 "));
        let counts = biscuits.map(|rest| rest.split(' ').next().unwrap().parse().unwrap());
        counts.collect::<Vec<u32>>()
    };
    // No zone brings one, and then 95 of 100 spells fail.
    let mut before = None;
    let mut compared = 0;
    for _ in 0..8 {
        for line in ["load obj 3013", "drop biscuit", "restore zorbane"] {
            game.types(god, line);
        }
        let there = biscuits(&mut game);
        assert_eq!(there.len(), 1);
        if let Some(before) = before {
            assert_eq!(there, before);
            compared += 1;
        }
        let read = game.types(god, "cast 'clone' biscuit").text();
        if read.contains("You fail to clone") {
            assert!(biscuits(&mut game).is_empty());
            before = Some(there);
        } else {
            assert!(read.contains("You clone"), "{read:?}");
            game.types(god, "junk biscuit");
            game.types(god, "purge");
            before = None;
        }
    }
    assert!(compared > 0);
    game.end();
}
