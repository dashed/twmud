//! What becomes of a container that somebody drinks from, empties and fills, in the whole game.

use std::fs;

use conformance::compile::Build;
use conformance::save::{Object, Save};
use conformance::session::Game;

const NAME: &str = "propmira";
/// The temple square, with its fountain.
const FOUNTAIN: i32 = 3005;
/// It weighs 1 pound and holds 16 units of water.
const CUP: i32 = 3102;
/// A "beer bottle scorpion fiery".
const BOTTLE: i32 = 3675;
/// It weighs 65 pounds and holds 50 units of water.
const BARREL: i32 = 505;
/// The same, as `create water` makes it.
const MADE: i32 = 6013;
/// What both barrels weigh with nothing in them.
const EMPTY: i32 = 15;
/// A "horn drinking".
const HORN: i32 = 9459;
/// `SPELL_CREATE_WATER`
const CREATE_WATER: i32 = 13;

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
fn a_cup_weighs_what_is_in_it() {
    let mut game = Game::start(Build::Normal);
    let who = starts(&mut game, CUP);
    let new = saved(&mut game, who, CUP).weight;
    for _ in 0..5 {
        for condition in ["thirst", "hunger", "drunk"] {
            game.see(&format!("set {NAME} {condition} 0"));
        }
        for (line, reads) in [("drink cup", "You drink the "), ("fill cup", "is filled.")] {
            let read = game.types(who, line).text();
            assert!(read.contains(reads), "{line}: {read}");
        }
    }
    let used = saved(&mut game, who, CUP).weight;
    assert_eq!(used, new, "it is as full as it was");
    game.end();
}

/// The cup of the other test weighs a pound, whatever is in it. A barrel gets lighter with all that goes.
#[test]
fn a_barrel_weighs_what_is_left_in_it() {
    let mut game = Game::start(Build::Normal);
    let who = starts(&mut game, BARREL);
    game.see(&format!("give {NAME} {CUP}"));
    game.types(who, "pour cup out");
    let mut had = 50;
    for line in [
        "drink barrel",
        "sip barrel",
        "pour barrel cup",
        "pour barrel out",
    ] {
        for condition in ["thirst", "hunger", "drunk"] {
            game.see(&format!("set {NAME} {condition} 0"));
        }
        let read = game.types(who, line).text();
        let barrel = saved(&mut game, who, BARREL);
        assert!(barrel.value[1] < had, "{line}: {read}");
        had = barrel.value[1];
        assert_eq!(barrel.weight, EMPTY + had, "{line}: {read}");
    }
    assert_eq!(had, 0);

    game.see(&format!("set {NAME} healing 20"));
    game.see(&format!("learns {NAME} {CREATE_WATER} 101"));
    game.see(&format!("set {NAME} mana 100"));
    let read = game.types(who, "cast 'create water'").text();
    game.see("run 50");
    let made = saved(&mut game, who, MADE);
    assert_eq!((made.value[1], made.weight), (20, EMPTY + 20), "{read}");
    game.end();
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

#[test]
fn pouring_makes_no_more_than_there_was() {
    let mut game = Game::start(Build::Normal);
    let who = starts(&mut game, CUP);
    game.see(&format!("give {NAME} {BARREL}"));
    game.types(who, "pour cup out");
    game.types(who, "pour barrel cup");
    let [barrel, cup] = [BARREL, CUP].map(|kind| saved(&mut game, who, kind).value);
    assert_eq!(
        (barrel[1], cup[1]),
        (34, 16),
        "the cup is full, and the rest stays"
    );
    game.end();
}
