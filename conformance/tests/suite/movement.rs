//! How somebody walks, in the server's own act.move.c (`drive/movement.c`).

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::movement::flag::{ACT_ISNPC, DEATH};
use conformance::movement::{Character, Event, Land, Leads, Room, Server, Then, Walked, Way};
use conformance::session::{Game, hex};

const NORTH: usize = 0;
const SOUTH: usize = 2;
const CITY: usize = 1;

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("movement", Build::Normal))
}

fn way(to: usize) -> Option<Way> {
    Some(Way {
        to: Leads::To(to),
        flags: 0,
        keyword: None,
    })
}

/// A street, and a house in the north of it.
fn street_and_house() -> Land {
    let mut street = Room {
        sector: CITY,
        ..Room::default()
    };
    let mut house = Room {
        name: 1,
        ..street.clone()
    };
    street.exits[NORTH] = way(1);
    house.exits[SOUTH] = way(0);
    Land {
        rooms: vec![street, house],
        ..Land::default()
    }
}

fn walk(server: &mut Server, land: &Land, who: usize, way: usize) -> Walked {
    let walked = server.walk(land, who, way);
    walked.unwrap_or_else(|how| panic!("the server ended with {how}: {land:#?}"))
}

fn place_of(walked: &Walked, part: &str, who: usize) -> usize {
    let is = |event: &Event| matches!(event, Event::Part(p, w, _) if p == part && *w == who);
    let place = walked.events.iter().position(is);
    place.unwrap_or_else(|| panic!("no {part} of {who}: {:?}", walked.events))
}

// ---- What patch 0107 mended ----------------------------------------------------------------

/// A leader with two followers, one of whom leads another.
fn a_group() -> Land {
    let mut land = street_and_house();
    land.characters = vec![Character::new(0); 4];
    land.characters.push(Character::new(1));
    land.follow = vec![(1, 0), (2, 0), (3, 2)];
    land
}

/// Whoever goes alone is greeted where they arrive. The original greeted somebody with followers in
/// the room that they were about to leave.
#[test]
fn a_group_is_greeted_where_it_arrives() {
    let mut server = Server::new(program());
    let walked = walk(&mut server, &a_group(), 0, NORTH);
    assert_eq!(walked.after.people, [vec![], vec![1, 3, 2, 0, 4]]);
    for leader in [0, 2] {
        // The last of them has come by then.
        let arrived = (0..4).map(|who| place_of(&walked, "look", who)).max();
        for program in ["entry", "entry2", "greet", "greet2"] {
            assert!(
                Some(place_of(&walked, program, leader)) > arrived,
                "{program}"
            );
        }
    }
}

/// The program of whoever greets can kill the leader, as those do that cast a fireball. The original
/// then crashed, as the group had yet to leave.
#[test]
fn a_leader_who_dies_of_a_greeting_ends_no_server() {
    let mut server = Server::new(program());
    let alive = walk(&mut server, &a_group(), 0, NORTH);
    for program in ["entry", "entry2", "greet", "greet2"] {
        let mut land = a_group();
        land.then = vec![(place_of(&alive, program, 0), Then::Gone(0))];
        let walked = walk(&mut server, &land, 0, NORTH);
        assert_eq!(walked.after.people, [vec![], vec![1, 3, 2, 4]], "{program}");
        // Nobody greets who is not there, and the other leader is greeted all the same.
        assert!(place_of(&walked, "greet2", 2) > place_of(&walked, program, 0));
    }
    // One leader can be the end of the other.
    let mut land = a_group();
    land.then = vec![(place_of(&alive, "greet", 0), Then::Gone(2))];
    let walked = walk(&mut server, &land, 0, NORTH);
    assert_eq!(walked.after.people, [vec![], vec![1, 3, 0, 4]]);
}

// ---- What patch 0142 mended ----------------------------------------------------------------

/// A god (0) goes into a room that kills. With them go a mount (1) and its rider (2), who end
/// together there, and one more (3). Only the god is told to go.
fn into_death(follow: &[(usize, usize)]) -> Land {
    let mut land = street_and_house();
    land.rooms[1].flags = DEATH;
    land.characters = vec![Character::new(0); 4];
    land.characters[0].trust = 9;
    land.characters[1].body = ACT_ISNPC;
    land.characters[1].kind = 1;
    land.mount = vec![(2, 1)];
    land.follow = follow.to_vec();
    land
}

/// The server with the sanitizers, which stops at the first use of what is gone. Without them the
/// original crashed in some of these cases and went on with the wrong ones in others.
fn walk_sanitized(land: &Land) -> Walked {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    let program = PROGRAM.get_or_init(|| driver("movement", Build::Sanitize));
    walk(&mut Server::new(program), land, 0, NORTH)
}

/// Whichever of the two has the first turn to follow, the other is gone when theirs comes.
#[test]
fn a_mount_and_its_rider_who_die_together_follow_no_more() {
    for order in [[1, 2, 3], [2, 1, 3], [3, 2, 1], [3, 1, 2]] {
        let walked = walk_sanitized(&into_death(&order.map(|who| (who, 0))));
        assert_eq!(walked.after.people, [vec![], vec![0]], "{order:?}");
    }
}

/// A trap that one of them springs can be the end of somebody who is there already, and about to be
/// told of.
#[test]
fn whoever_has_come_can_still_end() {
    let mut land = street_and_house();
    land.characters = vec![Character::new(0); 4];
    land.follow = vec![(1, 0), (2, 0), (3, 0)];
    let all_live = walk_sanitized(&land);
    assert_eq!(all_live.after.people, [vec![], vec![1, 2, 3, 0]]);
    land.then = vec![(place_of(&all_live, "trap", 2), Then::Gone(3))];
    let walked = walk_sanitized(&land);
    assert_eq!(walked.after.people, [vec![], vec![1, 2, 0]]);
}

/// It can be the end of the one whom they all follow. Whoever has yet to go then stays.
#[test]
fn whoever_leads_can_end_before_all_have_come() {
    let mut land = street_and_house();
    land.characters = vec![Character::new(0); 4];
    land.follow = vec![(1, 0), (2, 1), (3, 1)];
    let all_live = walk_sanitized(&land);
    assert_eq!(all_live.after.people, [vec![], vec![2, 3, 1, 0]]);
    land.then = vec![(place_of(&all_live, "trap", 3), Then::Gone(1))];
    let walked = walk_sanitized(&land);
    assert_eq!(walked.after.people, [vec![2], vec![3, 0]]);
}

/// Of the monsters of one kind only one is told of. If that one ends on the way, it is another.
#[test]
fn monsters_are_told_of_by_one_who_lives() {
    let mut land = street_and_house();
    land.characters = vec![Character::new(0); 4];
    for monster in &mut land.characters[1..3] {
        (monster.body, monster.kind, monster.name) = (ACT_ISNPC, 1, 1);
    }
    land.characters.push(Character::new(1));
    land.follow = vec![(3, 0), (2, 0), (1, 0)];
    let told = |walked: &Walked| -> Vec<String> {
        let texts = walked.events.iter().filter_map(|event| match event {
            Event::Tell(4, text) => text.strip_suffix(" walks in from the south.\n\r"),
            _ => None,
        });
        texts.map(str::to_owned).collect()
    };
    let all_live = walk_sanitized(&land);
    assert_eq!(told(&all_live), ["Body0", "Body1", "Body3"]);
    land.then = vec![(place_of(&all_live, "trap", 3), Then::Gone(1))];
    let walked = walk_sanitized(&land);
    assert_eq!(walked.after.people, [vec![], vec![3, 2, 0, 4]]);
    assert_eq!(told(&walked), ["Body0", "Body2", "Body3"]);
}

/// The whole game, with its own death trap: east of room 373 is one that kills.
#[test]
fn a_god_leads_a_horse_and_its_rider_to_their_end() {
    let mut game = Game::start(Build::Sanitize);
    let before = game.sanitizer_reports();
    for horse_first in [true, false] {
        game.start_again(1);
        let clients = ["zorbane", "mirabel"].map(|name| {
            let client = game.make(name);
            game.types(client, "1");
            game.see(&format!("place {name} 373"));
            client
        });
        game.see("set zorbane trust 9");
        game.see("set mirabel level 30");
        let mut does = |who: &str, line: &str| {
            game.see(&format!("do {who} {}", hex(line.as_bytes())));
            // Now they read what came of it.
            let mut seen = game.see("pulse");
            let read = clients.map(|client| seen.clients.remove(&client).unwrap().text());
            let bodies = seen.bodies.into_iter().map(|body| (body.name, body.room));
            (read, bodies.collect::<Vec<_>>())
        };
        does("zorbane", "load mob 13715");
        let mut follow = [
            ("zorbane", "force horse follow zorbane"),
            ("mirabel", "follow zorbane"),
        ];
        if !horse_first {
            follow.reverse();
        }
        for (who, line) in follow {
            let (read, _) = does(who, line);
            assert!(read[0].contains("starts following you"), "{line}: {read:?}");
        }
        // Whoever has never learned it falls off as often as not.
        let rides = (0..40).any(|_| {
            does("mirabel", "stand");
            does("mirabel", "mount horse").0[1].contains("You hop on")
        });
        assert!(rides);
        let (read, bodies) = does("zorbane", "east");
        assert_eq!(bodies, [("Zorbane".to_string(), 374)], "{read:?}");
    }
    assert_eq!(game.sanitizer_reports(), before);
    game.end();
}

/// The whole game, with two doors of its own world: under a tombstone is the house of the brotherhood,
/// and over a cellar a tunnel for three. A mortal melts into a pool, which is liquid.
#[test]
fn a_pool_seeps_only_into_rooms_that_are_for_it() {
    const GRAVEYARD: i64 = 3410;
    const CELLAR: i64 = 21870;
    const TUNNEL: i64 = 21869;
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let [god, mortal] = ["zorbane", "mirabel"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        client
    });
    game.see("set zorbane trust 9");
    game.see("set mirabel melt 90");
    // What the mortal reads who goes this way, first on their feet and then as a pool.
    let mut both_go = |from: i64, way: &str, in_the_tunnel: usize| {
        game.see(&format!("place zorbane {TUNNEL}"));
        game.types(god, "purge");
        for _ in 0..in_the_tunnel {
            game.types(god, "load mob 29901");
        }
        game.see("place zorbane 373");
        game.see(&format!("place mirabel {from}"));
        let closed = game.types(mortal, way).text();
        assert!(closed.contains("seems to be closed"), "{from}: {closed:?}");
        // One try in ten fails, and whoever has melted does nothing for a while.
        let melts = (0..100).any(|_| {
            game.types(god, "restore mirabel");
            let read = game.types(mortal, "melt").text();
            read.contains("melts into a formless pool")
        });
        assert!(melts);
        game.send(mortal, way);
        let read = (0..100).map(|_| game.see("pulse").clients.remove(&mortal).unwrap().text());
        let read = read.into_iter().find(|read| !read.trim().is_empty());
        game.types(mortal, "return");
        read.expect("they can go again")
    };

    let read = both_go(CELLAR, "up", 2);
    let goes = |read: &str| read.contains("You seep through the cracks");
    assert!(goes(&read) && read.contains("The Den"), "{read:?}");
    let read = both_go(CELLAR, "up", 3);
    let full = read.contains("there is no room to get in there");
    assert!(full && !goes(&read), "{read:?}");
    let read = both_go(GRAVEYARD, "down", 0);
    let refused = read.contains("You do not have the ability to go here");
    assert!(refused && !goes(&read), "{read:?}");
    game.end();
}
