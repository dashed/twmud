//! What goes through all that is in a room, in the whole game: a breath, an aura, a river.

use conformance::compile::Build;
use conformance::session::{Game, hex};

use crate::sweep::KNOWN_UNDEFINED;

/// A bend in a hallway, where nobody lives, and the hallway west of it.
const ROOM: u32 = 1531;
const NEXT_DOOR: u32 = 1530;

/// A game with this god and these players. Their clients are 1 and the next ones.
fn game(names: &[&str]) -> Game {
    let mut game = Game::start(Build::Sanitize);
    game.start_again(1);
    for name in names {
        let client = game.make(name);
        game.types(client, "1");
    }
    game.see(&format!("set {} trust 9", names[0]));
    game
}

/// This god does it, wherever they are.
fn does(game: &mut Game, god: &str, line: &str) {
    game.see(&format!("do {god} {}", hex(line.as_bytes())));
}

fn end(game: Game) {
    let mut reports = game.sanitizer_reports();
    reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
    assert_eq!(reports, Vec::<String>::new());
    game.end();
}

/// Everybody before a dragon can run from its breath, and nobody next door does. Only the first who
/// got away had the chance, and then the server went on with those next door.
#[test]
fn a_breath_scares_those_who_are_there() {
    let mut game = game(&["zorbane", "mirabel", "corvin", "tamsin"]);
    does(&mut game, "zorbane", "@set race zorbane 24");
    // At this level it breathes fire, which stuns nobody.
    game.see("set zorbane aura 40");
    let tried = |text: &str| text.contains("You flee head over heels") || text.contains("PANIC!");
    let mut gone = 0;
    for round in 0..20 {
        for (name, room) in [
            ("tamsin", NEXT_DOOR),
            ("zorbane", ROOM),
            ("mirabel", ROOM),
            ("corvin", ROOM),
        ] {
            game.see(&format!("place {name} {room}"));
            game.see(&format!("set {name} hit 1000"));
            does(&mut game, name, "stand");
        }
        game.see("set zorbane mana 100");
        does(&mut game, "zorbane", "breath");
        let seen = game.see("pulse");
        let read = [2, 3, 4].map(|client| seen.clients[&client].text());
        assert!(tried(&read[0]) && tried(&read[1]), "{round}: {read:?}");
        assert!(!tried(&read[2]), "{round}: {read:?}");
        // Corvin came last, and is the first to try.
        gone += usize::from(read[1].contains("You flee head over heels"));
        if gone == 3 {
            break;
        }
    }
    assert_eq!(gone, 3);
    end(game);
}

/// An aura burns who is in the room of its owner, also when a rider there flees from it. The next
/// one to be burnt was their mount, and with it the aura went on in the room where the two had come.
#[test]
fn an_aura_burns_nobody_next_door() {
    // Outdoors, where a horse goes any way.
    const HILLSIDE: u32 = 1907;
    const HORSE: u32 = 3667;
    let mut game = game(&["zorbane", "mirabel"]);
    for name in ["zorbane", "mirabel"] {
        game.see(&format!("set {name} aura 40"));
    }
    // She flees as soon as she is hurt.
    game.see("set mirabel ride 100");
    game.types(2, "wimpy 900");
    let mut fled = 0;
    for round in 0..40 {
        // Whoever fought in the last round no longer does, as they are apart.
        game.see(&format!("place mirabel {ROOM}"));
        game.see("run 30");
        game.see(&format!("place zorbane {HILLSIDE}"));
        does(&mut game, "zorbane", "purge");
        does(&mut game, "zorbane", &format!("load mob {HORSE}"));
        // The aura goes from the last who came to the first: the rider, the horse, its owner.
        game.see(&format!("place mirabel {HILLSIDE}"));
        game.see("set mirabel hit 800");
        game.see("set zorbane mana 100");
        game.types(2, "stand");
        game.types(2, "mount horse");
        does(&mut game, "zorbane", "aura fire");
        let read = game.see("run 24").clients[&1].text();
        does(&mut game, "zorbane", "aura fire");
        let flees = "Mirabel is enveloped in your fire aura!\n\r\
                     Mirabel panics, and attempts to flee.\n\r";
        let rides_on = read.split_once(flees).map(|(_, after)| after);
        let rides_on = rides_on.and_then(|after| after.split_once(", riding on a horse.\n\r"));
        if let Some((_, after)) = rides_on {
            assert!(!after.contains("your fire aura"), "{round}: {read:?}");
            fled += 1;
        }
        if fled == 3 {
            break;
        }
    }
    assert_eq!(fled, 3);
    end(game);
}

/// A builder can let a river flow into its own room. The server never came to an end with what lay
/// in the water.
#[test]
fn a_river_into_its_own_room_stands_still() {
    let mut game = game(&["zorbane", "mirabel"]);
    game.see(&format!("place zorbane {ROOM}"));
    for line in [
        "edit fs 7 none",
        &format!("edit exit east {ROOM} 0 -1"),
        "edit river east 1",
        "load obj 3001",
        "drop bottle",
    ] {
        does(&mut game, "zorbane", line);
    }
    let read = game.types(1, "look").text();
    assert!(read.contains("bottle"), "{read:?}");
    game.see(&format!("place mirabel {ROOM}"));
    let read = game.see("run 10").clients[&2].text();
    assert!(!read.contains("You drift"), "{read:?}");
    assert!(
        game.log()
            .contains(&format!("ILLEGAL RIVER ({ROOM}): it flows into itself"))
    );
    end(game);
}
