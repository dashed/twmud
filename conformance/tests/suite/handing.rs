//! What one player lets go and another one takes is in one save, however soon the server ends.

use std::fs;

use conformance::compile::Build;
use conformance::save::Save;
use conformance::session::Game;

const GIVER: &str = "propmira";
const TAKER: &str = "propanna";
/// Nothing special is here.
const ROOM: i32 = 373;
/// The armorer, who does not have one of the helms and buys them.
const ARMORER: i32 = 3020;
/// Where the chests are for what somebody donates.
const DONATIONS: i32 = 2625;
/// Where a guild gets what somebody donates to it. What somebody without a guild does goes to the Void.
const GUILD: i32 = 10422;
const VOID: i32 = 0;
/// A chain helm. It costs 100 coins.
const HELM: i32 = 3078;
const BAG: i32 = 3032;
const STICKS: &str = "fiddle helm restrictions 128";

/// How something goes from one to the other: what the first one types, and then the other one, in
/// this room.
struct Way {
    helms: usize,
    gives: &'static [&'static str],
    room: i32,
    takes: &'static str,
}

const WAYS: [Way; 8] = [
    Way {
        helms: 3,
        gives: &["give all.helm propanna"],
        room: ROOM,
        takes: "look",
    },
    Way {
        helms: 3,
        gives: &["give 5*helm propanna"],
        room: ROOM,
        takes: "look",
    },
    Way {
        helms: 1,
        gives: &["drop 1000 coins"],
        room: ROOM,
        takes: "get coins",
    },
    Way {
        helms: 1,
        gives: &["donate helm"],
        room: DONATIONS,
        takes: "get helm armor",
    },
    Way {
        helms: 1,
        gives: &["sell helm"],
        room: ARMORER,
        takes: "buy helm",
    },
    Way {
        helms: 1,
        gives: &["donate helm"],
        room: VOID,
        takes: "get helm",
    },
    // The other one sticks to them. A god is not able to put that away.
    Way {
        helms: 2,
        gives: &["drop bag", "put all.helm bag"],
        room: ROOM,
        takes: "get helm bag",
    },
    // It is saved in any case.
    Way {
        helms: 2,
        gives: &["drop all.helm"],
        room: ROOM,
        takes: "get all.helm",
    },
];

/// How many helms and how much gold somebody has in their save.
fn saved(game: &Game, name: &str) -> (usize, i32) {
    let path = game.lib().join(format!("players.d/{}/{name}", &name[..1]));
    let save = Save::decode(&fs::read(path).unwrap()).unwrap();
    let helms = save.objects.iter().filter(|it| i32::from(it.vnum) == HELM);
    (helms.count(), save.points.gold)
}

#[test]
fn what_is_handed_on_is_in_one_save() {
    let mut game = Game::start(Build::Normal);
    let mut doubled = Vec::new();
    for way in &WAYS {
        game.start_again(1);
        let room = match way.room {
            ARMORER => ARMORER,
            VOID => GUILD,
            _ => ROOM,
        };
        let [giver, taker] = [GIVER, TAKER].map(|name| {
            let who = game.make(name);
            game.types(who, "1");
            for line in ["level 20", "gold 5000"] {
                game.see(&format!("set {name} {line}"));
            }
            game.see(&format!("place {name} {room}"));
            who
        });
        // Newcomers have a bag.
        for name in [GIVER, TAKER] {
            game.see(&format!("empties {name}"));
        }
        for number in 0..way.helms {
            game.see(&format!("give {GIVER} {HELM}"));
            if number == 0 && way.gives.contains(&"drop bag") {
                game.see(&format!("set {GIVER} trust 10"));
                game.see(&format!("give {GIVER} {BAG}"));
                game.types(giver, STICKS);
            }
        }
        for who in [giver, taker] {
            game.types(who, "save");
        }
        let before = [saved(&game, GIVER), saved(&game, TAKER)];
        assert_eq!(before, [(way.helms, 5000), (0, 5000)], "{:?}", way.gives);
        let mut read = String::new();
        for line in way.gives {
            read += &game.types(giver, line).text();
        }
        game.see(&format!("place {TAKER} {}", way.room));
        read += &game.types(taker, way.takes).text();
        game.types(taker, "save");
        let has = saved(&game, TAKER);
        assert!(
            has.0 > 0 || has.1 > 5000,
            "{:?}: they have it not: {read}",
            way.gives
        );
        game.crash();
        let [left, has] = [saved(&game, GIVER), saved(&game, TAKER)];
        // What sticks to them stays with them.
        if left.0 + has.0 > way.helms || left.1 + has.1 > 10_000 {
            doubled.push(way.gives.last().unwrap());
        }
    }
    assert_eq!(doubled, Vec::<&&str>::new());
    game.end();
}
