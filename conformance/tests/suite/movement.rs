//! How somebody walks, in the server's own act.move.c (`drive/movement.c`).

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::movement::{Character, Event, Land, Leads, Room, Server, Then, Walked, Way};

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
