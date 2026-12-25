//! What becomes of a container that somebody drinks from, empties and fills, in the whole game.

use std::fs;

use conformance::compile::Build;
use conformance::save::{Object, Save};
use conformance::session::Game;

const NAME: &str = "propmira";
/// The temple square, with its fountain.
const FOUNTAIN: i32 = 3005;
/// A "beer bottle scorpion fiery".
const BOTTLE: i32 = 3675;
/// A "horn drinking".
const HORN: i32 = 9459;

/// Somebody at the fountain, with one of these and nothing else.
fn starts(game: &mut Game, kind: i32) -> u32 {
    game.start_again(1);
    let who = game.make(NAME);
    game.types(who, "1");
    game.see(&format!("place {NAME} {FOUNTAIN}"));
    game.see(&format!("empties {NAME}"));
    game.see(&format!("give {NAME} {kind}"));
    who
}

/// What they have in their save.
fn saved(game: &mut Game, who: u32, kind: i32) -> Object {
    game.types(who, "save");
    let path = game.lib().join(format!("players.d/{}/{NAME}", &NAME[..1]));
    let save = Save::decode(&fs::read(path).unwrap()).unwrap();
    let mut all = save.objects.into_iter();
    let it = all.find(|it| i32::from(it.vnum) == kind);
    it.expect("they have it")
}

#[test]
fn a_bottle_is_still_a_bottle() {
    let mut game = Game::start(Build::Normal);
    for (kind, name, filled) in [
        (BOTTLE, "bottle", "water bottle scorpion fiery"),
        (HORN, "horn", "water horn drinking"),
    ] {
        let who = starts(&mut game, kind);
        for line in ["pour NAME out", "fill NAME", "pour NAME out", "fill NAME"] {
            let line = line.replace("NAME", name);
            let read = game.types(who, &line).text();
            assert!(!read.contains("You can't find it!"), "{line}: {read}");
        }
        let has = saved(&mut game, who, kind).name;
        assert_eq!(String::from_utf8_lossy(&has), filled);
    }
    game.end();
}
