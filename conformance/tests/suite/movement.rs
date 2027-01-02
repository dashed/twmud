//! How somebody walks: `game::movement`, `game::sight` and `game::map` must do as the server's own
//! act.move.c, CAN_SEE and gmcp.c do (`drive/movement.c`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::movement::flag::*;
use conformance::movement::{
    Character, Event, Fate, Land, Leads, Room, Server, Then, Walked, Way, in_mazes, sights, walked,
    walked_to_a_zone_that_sleeps_on,
};
use conformance::session::{Game, hex};
use conformance::world::{shipped, shipped_items};
use ephyra::Source;
use game::calendar::weather::{Report, Sky};
use game::calendar::{Month, Sunlight};
use game::map::mazes;
use game::world::code::Sector;
use game::world::live::World;
use game::world::number::RoomNumber;
use game::world::template::Definitions;
use rules::position::Position;
use serde_json::{Value, json};

use crate::{cover, not_in_the_model, reaches};

mod retreats;
mod running;

const NORTH: usize = 0;
const SOUTH: usize = 2;
const CITY: usize = Sector::City as usize;

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("movement", Build::Normal))
}

fn way(to: usize) -> Option<Way> {
    Some(Way::new(Leads::To(to)))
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

/// The same in Rust, too.
fn both(server: &mut Server, land: &Land, who: usize, way: usize) -> Walked {
    let theirs = server.walk(land, who, way);
    let theirs = theirs.unwrap_or_else(|how| panic!("the server ended with {how}: {land:#?}"));
    assert_eq!(
        walked(land, who, way),
        theirs,
        "{who} goes {way} in {land:#?}"
    );
    theirs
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
    let walked = both(&mut server, &a_group(), 0, NORTH);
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
    let alive = both(&mut server, &a_group(), 0, NORTH);
    for program in ["entry", "entry2", "greet", "greet2"] {
        let mut land = a_group();
        land.then = vec![(place_of(&alive, program, 0), Then::Gone(0))];
        let walked = both(&mut server, &land, 0, NORTH);
        assert_eq!(walked.after.people, [vec![], vec![1, 3, 2, 4]], "{program}");
        // Nobody greets who is not there, and the other leader is greeted all the same.
        assert!(place_of(&walked, "greet2", 2) > place_of(&walked, program, 0));
    }
    // One leader can be the end of the other.
    let mut land = a_group();
    land.then = vec![(place_of(&alive, "greet", 0), Then::Gone(2))];
    let walked = both(&mut server, &land, 0, NORTH);
    assert_eq!(walked.after.people, [vec![], vec![1, 3, 0, 4]]);
}

// ---- A zone that does not wake -------------------------------------------------------------

/// That is a fault of the game. Whoever wants to go there asks once, pays, and stays where they are.
#[test]
fn nobody_comes_into_a_zone_that_sleeps_on() {
    let mut land = street_and_house();
    land.rooms[1].zone = 1;
    land.swept = vec![1];
    land.characters = vec![Character::new(0); 2];
    land.follow = vec![(1, 0)];
    let asked = |walked: &Walked| {
        let asks = |event: &&Event| matches!(event, Event::Wake(1, _));
        walked.events.iter().filter(asks).count()
    };
    let moves = |walked: &Walked, who: usize| walked.after.characters[who].as_ref().unwrap().moves;

    let came = both(&mut Server::new(program()), &land, 0, NORTH);
    let (stayed, log) = walked_to_a_zone_that_sleeps_on(&land, 0, NORTH);
    assert_eq!(came.after.people, [vec![], vec![1, 0]]);
    assert_eq!(stayed.after.people, [vec![1, 0], vec![]]);
    assert_eq!((asked(&came), asked(&stayed)), (1, 1));
    assert!(moves(&stayed, 0) < 100);
    assert_eq!(moves(&stayed, 0), moves(&came, 0));
    assert_eq!(moves(&stayed, 1), 100);
    assert_eq!(log, ["Zone 1 does not wake, and nobody can come in."]);

    // A god wakes nobody and comes in, but not the player whose shape they ride.
    land.characters[0].trust = 9;
    land.characters[1].body = ACT_ISNPC | ACT_POLYSELF;
    land.characters[1].kind = 1;
    land.follow = Vec::new();
    land.mount = vec![(0, 1)];
    let (parted, log) = walked_to_a_zone_that_sleeps_on(&land, 0, NORTH);
    assert_eq!(parted.after.people, [vec![1], vec![0]]);
    assert_eq!(parted.after.characters[0].as_ref().unwrap().mount, None);
    assert_eq!(log.len(), 1);
}

// ---- What patch 0142 mended ----------------------------------------------------------------

/// A god (0) goes into a room that kills. A mount (1), its rider (2) and one more (3) follow them.
/// Only the god is told to go.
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
    both(&mut Server::new(program), land, 0, NORTH)
}

/// The mount follows by itself, and the server still tells the one after it to go when it is gone. Its
/// rider is not taken there in the saddle. If their turn is after that of the mount, they go on foot. Until
/// patch 0355 the others died with the mount, in the room before.
#[test]
fn no_rider_dies_with_a_mount_that_goes_without_them() {
    // The last one in the list has the first turn.
    for (order, stays) in [
        ([1, 2, 3], vec![2]),
        ([2, 1, 3], vec![]),
        ([3, 2, 1], vec![]),
        ([3, 1, 2], vec![2]),
    ] {
        let walked = walk_sanitized(&into_death(&order.map(|who| (who, 0))));
        assert_eq!(walked.after.people, [stays, vec![0]], "{order:?}");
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

    // Two players in the same shape and an ordinary monster of that kind.
    // The three bodies have the same keywords and three different real names.
    land.then.clear();
    land.characters[3] = land.characters[1].clone();
    for shape in &mut land.characters[1..3] {
        shape.body |= ACT_POLYSELF;
    }
    let shapes = walk_sanitized(&land);
    assert_eq!(told(&shapes), ["Body0", "Body1", "Body2", "Body3"]);
}

/// The whole game, with its own death trap: east of room 373 is one that kills.
#[test]
fn a_god_leads_a_horse_to_its_end_and_not_its_rider() {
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
        // Whoever follows last has the first turn. In the saddle the rider is refused, and stays when the
        // horse goes. If that is gone before their turn, they go there on foot.
        let mut left = vec![("Zorbane".to_string(), 374)];
        if horse_first {
            left.push(("Mirabel".to_string(), 373));
        }
        left.sort_by_key(|(_, room)| *room);
        assert_eq!(bodies, left, "{read:?}");
    }
    assert_eq!(game.sanitizer_reports(), before);
    game.end();
}

/// A god, a mortal and a pony in the whole game.
struct Stable {
    game: Game,
    god: u32,
    rider: u32,
}

impl Stable {
    const PONY: i64 = 29610;

    /// All three are in this room, and nobody else.
    fn new(room: i64) -> Stable {
        let mut game = Game::start(Build::Normal);
        game.start_again(1);
        let [god, rider] = ["zorbane", "mirabel"].map(|name| {
            let client = game.make(name);
            game.types(client, "1");
            game.see(&format!("place {name} {room}"));
            client
        });
        game.see("set zorbane trust 9");
        game.see("set mirabel level 30");
        game.see("set mirabel ride 100");
        // Whoever the zone has there would be asked, too.
        game.types(god, "purge");
        let pony = Stable::PONY;
        game.see(&format!("comes pony {pony} {room}"));
        Stable { game, god, rider }
    }

    fn mounts(&mut self) {
        let read = self.reads(self.rider, "mount pony");
        assert!(read.contains("You hop on"), "{read}");
    }

    fn reads(&mut self, who: u32, line: &str) -> String {
        self.game.types(who, line).text()
    }

    /// Whether the god, who stands beside the pony, sees somebody on it.
    fn is_ridden(&mut self) -> bool {
        self.reads(self.god, "look pony").contains("is ridden by")
    }

    /// The room of the rider.
    fn room(&mut self) -> i64 {
        let bodies = self.game.see("pulse").bodies;
        let mut bodies = bodies.into_iter();
        bodies.find(|body| body.name == "Mirabel").unwrap().room
    }
}

/// Whoever was taken away from their mount, or it from them, was still its rider until they typed
/// something or took a step (patch 0355). When the pony was sent down, its rider went down, who stood
/// somewhere else.
#[test]
fn nobody_rides_from_afar() {
    // The only way out leads down.
    const PORTAL: i64 = 3001;
    const HERE: i64 = 1011;
    let mut stable = Stable::new(HERE);
    let god = stable.god;
    stable.mounts();
    assert!(stable.is_ridden());
    stable.reads(god, &format!("teleport mirabel {PORTAL}"));
    assert_eq!(stable.room(), PORTAL);
    let is_ridden = stable.is_ridden();
    stable.reads(god, "force pony down");
    assert_eq!((is_ridden, stable.room()), (false, PORTAL));
    stable.game.end();

    // The same when the pony is taken away.
    let mut stable = Stable::new(HERE);
    let god = stable.god;
    stable.mounts();
    stable.reads(god, &format!("teleport pony {PORTAL}"));
    let read = stable.reads(god, "look mirabel");
    assert!(!read.contains("is mounted on"), "{read}");
    stable.reads(god, &format!("goto {PORTAL}"));
    assert!(!stable.is_ridden());
    stable.game.end();
}

/// A room that sends everybody on and a river take a rider and the mount along one after the other, and
/// they stay together.
#[test]
fn a_rider_and_the_mount_are_taken_along_together() {
    // It sends everybody on to room 569, and the river flows from here to the next room. It is light in
    // both, or nobody would find the pony.
    const SENDS_ON: i64 = 586;
    const RIVER: i64 = 13648;
    for room in [SENDS_ON, RIVER] {
        let mut stable = Stable::new(room);
        stable.mounts();
        let before = stable.room();
        // It takes both of them 30 pulses.
        stable.game.see("run 34");
        assert_ne!(stable.room(), before);
        let read = stable.reads(stable.rider, "dismount");
        assert!(read.contains("You dismount from"), "{room}: {read}");
        stable.game.end();
    }
}

/// The guardian of Alkian throws out whoever may not pass, so that they sit there. Whoever came on a
/// mount kept it, and could not dismount any more, sitting or standing (patch 0327).
#[test]
fn whoever_is_thrown_out_is_on_no_mount() {
    crate::telling::hero::at_every_post();
    const GUARDIAN: i64 = 32200;
    const BEFORE_THE_GUARDIAN: i64 = 1011;
    let mut stable = Stable::new(BEFORE_THE_GUARDIAN);
    let guard = format!("comes guard {GUARDIAN} {BEFORE_THE_GUARDIAN}");
    stable.game.see(&guard);
    stable.mounts();
    assert!(stable.is_ridden());
    let read = stable.reads(stable.rider, "up");
    assert!(read.contains("tosses you onto the street"), "{read:?}");
    assert!(!stable.is_ridden());
    let read = stable.reads(stable.rider, "stand");
    assert!(read.contains("You stand up"), "{read:?}");
    stable.game.end();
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

// ---- Generated lands -----------------------------------------------------------------------

/// Those of `flags` that come up, each with this chance.
fn some_of(g: &mut Source, flags: &[i64], chance: f64) -> i64 {
    let flags = flags.iter().filter(|_| g.bool_with(chance));
    flags.fold(0, |all, flag| all | flag)
}

fn some_way(g: &mut Source, rooms: usize) -> Option<Way> {
    let to = match g.int(0..=19) {
        0 => Leads::Nowhere,
        1 => Leads::Astray,
        2..=4 => return None,
        _ => Leads::To(g.int(0..=rooms - 1)),
    };
    let keywords = ["door", "secret", "gate iron", "secret door", "2nd door"];
    Some(Way {
        to,
        flags: some_of(g, &[EX_ISDOOR, EX_SECRET], 0.3) + some_of(g, &[EX_CLOSED], 0.25),
        key: -1,
        keyword: g.bool_with(0.6).then(|| g.pick(&keywords).to_string()),
    })
}

fn some_room(g: &mut Source, rooms: usize) -> Room {
    // Each sector is as likely as any other in half of the rooms.
    let sector = if g.bool_with(0.5) {
        CITY
    } else {
        g.int(0..=11)
    };
    Room {
        flags: some_of(g, &ROOM, 0.07),
        sector,
        zone: i64::from(g.bool_with(0.2)),
        limit: g.int(0..=4),
        night: g.bool_with(0.2),
        name: g.int(0..=2),
        exits: std::array::from_fn(|_| some_way(g, rooms)),
    }
}

/// They end each other when they meet.
const GLOWS: [i64; 2] = [AFF_CONTINUAL_DARK, AFF_CONTINUAL_LIGHT];

/// The file of a monster may say that it is made dead or stunned. Nobody takes the shape of one and is:
/// they have hit points in it.
fn possible_position(body: i64, position: i64) -> i64 {
    match body & ACT_ISNPC != 0 && body & ACT_POLYSELF != 0 {
        true => position.max(Position::Sleeping as i64),
        false => position,
    }
}

fn some_character(g: &mut Source, rooms: usize) -> Character {
    let rarely = 0.06;
    // Most stand where the first does.
    let room = if g.bool_with(0.7) {
        0
    } else {
        g.int(0..=rooms - 1)
    };
    let position = if g.bool_with(0.8) { 8 } else { g.int(0..=10) };
    let monster = if g.bool_with(0.4) { ACT_ISNPC } else { 0 };
    let body = monster | some_of(g, &BODY[1..], rarely);
    let level = |g: &mut Source| if g.bool_with(0.85) { 0 } else { g.int(1..=10) };
    Character {
        room,
        position: possible_position(body, position),
        body,
        flags: some_of(g, &PLAYER, rarely) | some_of(g, &[PLR_COLOR], 0.3),
        affected: some_of(g, &AFFECTED, 0.12) | some_of(g, &GLOWS, 0.1),
        trust: level(g),
        sees_everybody: g.bool_with(0.03),
        invisible: level(g),
        sees: level(g),
        classes: *g.pick(&[0, CLASS_THIEF, CLASS_PSI, CLASS_THIEF | CLASS_PSI]),
        level: g.int(1..=60),
        moves: *g.pick(&[100, 1000, 1000, 1000, 10, 5, 3, 1, 0]),
        drunk: if monster != 0 {
            0
        } else {
            *g.pick(&[0, 0, 0, 0, 5, 6, 24])
        },
        attackers: *g.pick(&[0, 0, 0, 0, 0, 0, 1, 2]),
        kind: if monster != 0 { g.int(1..=2) } else { -1 },
        name: g.int(0..=1),
        hunting: g.bool_with(rarely),
        connected: g.bool_with(0.8),
        retreats: 0,
        webbed: g.bool_with(rarely),
        shielded: g.bool_with(rarely),
        camouflaged: g.bool_with(rarely),
        chameleon: g.bool_with(rarely),
        has_boat: g.bool_with(0.2),
        has_lift: g.bool_with(0.2),
        ring: some_of(g, &GLOWS, 0.15),
        fate: Fate {
            special: g.bool_with(0.03),
            trap: g.bool_with(0.03),
            saves: g.bool_with(0.5),
            rides: g.bool_with(0.5),
            stumbles: g.int(0..=3),
        },
    }
    .possible()
}

/// Who walks is the first or the second, who may lead, follow, ride and be ridden.
fn some_land(g: &mut Source) -> (Land, usize, usize) {
    let rooms = g.int(1..=4);
    let mut characters: Vec<_> = (0..g.int(1..=8))
        .map(|_| some_character(g, rooms))
        .collect();
    // Nobody follows or rides somebody who came after them, so there are no circles.
    let mut follow = Vec::new();
    let mut mount: Vec<(usize, usize)> = Vec::new();
    for who in 1..characters.len() {
        let other = g.int(0..=who - 1);
        if g.bool_with(0.6) {
            follow.push((who, if g.bool_with(0.7) { 0 } else { other }));
        }
        if g.bool_with(0.2) && mount.iter().all(|(_, mount)| *mount != other) {
            mount.push(if g.bool_with(0.5) {
                (who, other)
            } else {
                (other, who)
            });
        }
    }
    // Only one of the two is on any mount, and nobody rides somebody who rides them.
    let mut riding = BTreeSet::new();
    mount.retain(|(rider, mount)| riding.insert(*rider) & riding.insert(*mount));
    for (rider, mount) in &mount {
        characters[*rider].room = characters[*mount].room;
    }
    let mut land = Land {
        rooms: (0..rooms).map(|_| some_room(g, rooms)).collect(),
        characters,
        follow,
        mount,
        fights: Vec::new(),
        holds: Vec::new(),
        swept: (0..=1).filter(|_| g.bool_with(0.3)).collect(),
        then: Vec::new(),
        things: Vec::new(),
        mazes: g.bool_with(0.3),
        weather: None,
    };
    let who = usize::from(land.characters.len() > 1 && g.bool_with(0.3));
    let way = g.int(0..=5);
    if g.bool_with(0.95) {
        something_seldom(g, &mut land, who, way);
        for one in &mut land.characters {
            *one = one.clone().possible();
        }
        // Nobody rides from afar.
        let room = |who: &usize| land.characters[*who].room;
        let mut mount = std::mem::take(&mut land.mount);
        mount.retain(|(rider, mount)| room(rider) == room(mount));
        land.mount = mount;
    }
    // Whoever has got on a mount is in a position that they chose, or that a fight has put them in.
    for (rider, _) in &land.mount {
        let is = &mut land.characters[*rider];
        let chosen = Position::Sleeping as i64..=Position::Mounted as i64;
        is.position = is.position.clamp(*chosen.start(), *chosen.end());
    }
    (land, who, way)
}

/// The first or the second of them has charmed the other one, and is there.
fn charm(land: &mut Land, who: usize) {
    let master = usize::from(who == 0);
    land.characters[who].affected |= AFF_CHARM;
    if land.characters.len() > 1 {
        land.characters[master].room = land.characters[who].room;
        land.follow.retain(|(one, _)| *one != master && *one != who);
        land.follow.push((who, master));
    }
}

/// What takes several things at once to come about.
fn something_seldom(g: &mut Source, land: &mut Land, who: usize, way: usize) {
    let to = g.int(0..=land.rooms.len() - 1);
    let walker = &mut land.characters[who];
    let room = walker.room;
    walker.fate.special = false;
    walker.webbed = false;
    walker.attackers = 0;
    walker.drunk = 0;
    walker.body &= !ACT_LIQUID;
    walker.affected &= !AFF_CHARM;
    walker.moves = 1000;
    let kind = *g.pick(&[
        0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 2, 2, 2, 2, 3, 4, 4, 5, 5, 5, 5, 6, 6, 7, 7, 8, 9, 10, 10,
        11, 11, 11, 12, 13, 13, 13, 14, 14, 14, 14, 14, 14, 14, 14, 14, 15, 16, 17, 17, 18, 18, 18,
        19, 19,
    ]);
    let mounted = kind <= 3 && land.characters.len() > 1 && g.bool_with(0.8);
    if mounted {
        let steed = usize::from(who == 0);
        let theirs =
            |pair: &(usize, usize)| [pair.0, pair.1].iter().any(|c| *c == who || *c == steed);
        land.mount.retain(|pair| !theirs(pair));
        land.mount.push((who, steed));
        let steed = &mut land.characters[steed];
        steed.room = room;
        steed.position = if g.bool_with(0.1) {
            Position::Sleeping
        } else {
            Position::Standing
        } as i64;
        steed.moves = if g.bool_with(0.2) { 0 } else { 1000 };
        steed.affected &= !(AFF_WATERBREATH | AFF_FLYING);
        steed.affected |= some_of(g, &[AFF_WATERBREATH], 0.6) | some_of(g, &[AFF_FLYING], 0.2);
        steed.affected |= some_of(g, &[AFF_INVISIBLE], 0.3);
    }
    // Somebody is awake to read how they swim or seep away.
    if [2, 5].contains(&kind) && land.characters.len() > 2 && g.bool_with(0.9) {
        let observer = (0..3).find(|one| *one != who && *one != usize::from(who == 0));
        let observer = observer.unwrap();
        land.follow.retain(|(one, _)| *one != observer);
        land.mount.retain(|(one, _)| *one != observer);
        land.characters[observer] = Character {
            trust: 9,
            ..Character::new(room)
        };
    }
    let walker = &mut land.characters[who];
    let there = &mut land.rooms[to];
    there.flags = 0;
    let mut flags = 0;
    let god = |walker: &mut Character| {
        walker.body = 0;
        walker.trust = 9;
    };
    let water = [Sector::WaterNoSwim, Sector::Air, Sector::Underwater];
    match kind {
        // With a mount or without one.
        0..=2 => {
            there.sector = water[kind] as usize;
            walker.trust = 0;
            walker.affected &= !(AFF_WATERBREATH | AFF_FLYING);
            let breathes = if kind == 2 { 0.8 } else { 0.5 };
            walker.affected |= some_of(g, &[AFF_WATERBREATH], breathes);
            walker.affected |= some_of(g, &[AFF_FLYING], 0.3);
        }
        3 => there.flags = *g.pick(&[INDOORS, DEATH]),
        4 => {
            god(walker);
            walker.trust = *g.pick(&[1, 9]);
            walker.flags |= PLR_STEALTH;
            there.flags = some_of(g, &[GOD_RM, BRUJAH_RM], 0.2);
            flags = EX_CLOSED | some_of(g, &[EX_SECRET], 0.5);
        }
        5 => {
            walker.body |= ACT_LIQUID;
            flags = some_of(g, &[EX_CLOSED], 0.6);
        }
        6 => {
            there.flags = TUNNEL;
            there.limit = g.int(0..=2);
            if g.bool_with(0.3) {
                walker.body |= ACT_LIQUID;
                flags = EX_CLOSED;
            }
        }
        7 => {
            there.flags = INDOORS;
            walker.body |= ACT_HUGE;
        }
        8 => {
            walker.hunting = true;
            walker.connected = true;
        }
        9 => {
            walker.body = ACT_ISNPC;
            there.zone = 2;
        }
        10 => {
            walker.trust = 0;
            there.flags = DEATH;
        }
        11 => {
            walker.trust = 0;
            // Of two rules, the first says why.
            there.flags = *g.pick(&[
                IMMORT_RM,
                IMMORT_RM | BRUJAH_RM,
                BRUJAH_RM,
                BRUJAH_RM | GOD_RM,
                GOD_RM,
                GOD_RM,
            ]);
            if g.bool_with(0.3) {
                walker.body |= ACT_LIQUID;
                flags = EX_CLOSED;
            }
        }
        12 => {
            walker.trust = 0;
            walker.affected &= !AFF_SNEAK;
            there.sector = Sector::Sky as usize;
        }
        // Whoever stays in a web waits, but for gods, and for those whose master does.
        14 => {
            walker.webbed = true;
            walker.fate.saves = g.bool_with(0.3);
            walker.position = Position::Standing as i64;
            // Who rides somebody is asked in their place.
            land.mount.retain(|(_, mount)| *mount != who);
            match *g.weighted(&[(2, 0), (2, 1), (1, 2), (4, 3)]) {
                0 => god(walker),
                1 => {
                    walker.body = 0;
                    charm(land, who);
                    if let Some(master) = land.characters.get_mut(usize::from(who == 0)) {
                        (master.body, master.trust) = (0, 0);
                    }
                }
                2 => (walker.body, walker.trust) = (0, 0),
                _ => walker.body = ACT_ISNPC,
            }
        }
        15 => charm(land, who),
        // The door is secret, which counts for more.
        16 => {
            walker.body |= ACT_LIQUID;
            flags = EX_CLOSED | EX_SECRET;
        }
        // Whoever flies needs no boat, and it does not make their way shorter.
        17 => {
            walker.trust = 0;
            walker.affected |= AFF_FLYING;
            walker.has_boat = true;
            there.sector = Sector::WaterNoSwim as usize;
            there.flags = INDOORS;
        }
        // Nobody plays where they go, and what belongs there comes back before they do.
        18 => {
            walker.trust = 0;
            for other in &mut land.characters {
                other.room = room;
            }
            for other in &mut land.rooms {
                other.zone = 0;
            }
            land.rooms[to].zone = 1;
            land.swept = vec![1];
        }
        // Two fight them, or more.
        19 => {
            land.mount.retain(|(_, mount)| *mount != who);
            walker.attackers = g.int(2..=3);
        }
        // A herd follows, and some of them hide, or have another name than their kind.
        _ => {
            while land.characters.len() < 5 {
                land.characters.push(Character::new(room));
            }
            let herd: Vec<_> = (2..land.characters.len()).collect();
            let theirs = |pair: &(usize, usize)| herd.contains(&pair.0) || herd.contains(&pair.1);
            land.follow.retain(|pair| !theirs(pair));
            land.mount.retain(|pair| !theirs(pair));
            land.follow.extend(herd.iter().map(|one| (*one, who)));
            for one in herd {
                land.characters[one] = Character {
                    body: ACT_ISNPC,
                    kind: g.int(1..=2),
                    name: usize::from(g.bool_with(0.2)),
                    affected: some_of(g, &[AFF_HIDE], 0.3),
                    ..Character::new(room)
                };
            }
        }
    }
    land.rooms[room].exits[way] = Some(Way {
        to: Leads::To(to),
        flags,
        key: -1,
        keyword: Some("gate iron".to_string()),
    });
}

/// What everybody reads who is refused, and more that is seldom.
const OUTCOMES: [&str; 53] = [
    "Alas, you cannot go that way",
    "seems to be closed",
    "an Immortal?",
    "a God?",
    "You do not have the ability",
    "there is no room to get in there",
    "Your mount refuses",
    "much too big",
    "Mobs can't leave",
    "Your mount must be standing",
    "Your mount would have to fly or swim",
    "You would need to swim",
    "You need a boat",
    "Your mount would have to fly to go",
    "You would have to fly",
    "You need assistance",
    "You would need gills",
    "Your mount would need gills",
    "You are too exhausted",
    "Your mount is too exhausted",
    "You are entrapped",
    "You pull free",
    "You move right through",
    "You seep through",
    "at the thought of leaving",
    "the globe around you flares",
    "your camouflage is lost",
    "too many people around",
    "You search for a trail",
    "You follow",
    "Some magic fades away",
    "floats",
    "swims",
    "slithers",
    "seeps between",
    "riding on Body",
    "riding on someone",
    "Your actions reveal you",
    "as its actions reveal it",
    "a fall",
    "a death",
    "two followers told of as one",
    "two of a kind told of by name",
    "a maze",
    "something liquid before a secret door",
    "somebody flies with a boat into a house on the water",
    "a swept zone wakes",
    "a room behind a closed door is for others",
    "light and darkness meet where somebody comes in",
    "a player in a web waits",
    "a monster in a web waits",
    "whoever is in a web is under the charm of somebody, who waits",
    "a god in a web waits for nothing",
];

fn note(land: &Land, who: usize, way: usize, walked: &Walked) {
    let reads = |what: &str| {
        walked.events.iter().any(|event| match event {
            Event::Tell(_, text) => text.contains(what),
            _ => false,
        })
    };
    let part = |what: &str| {
        let is = |event: &Event| matches!(event, Event::Part(part, ..) if part == what);
        walked.events.iter().filter(|event| is(event)).count()
    };
    let (texts, others) = OUTCOMES.split_at(OUTCOMES.len() - 14);
    for text in texts {
        cover(reads(text), *text);
    }
    cover(reads("loses control and falls off of"), others[0]);
    cover(part("death") > 0, others[1]);
    // Everybody who has gone looks around, and then somebody who is awake reads of it.
    let people = || land.characters.iter().enumerate();
    let went: Vec<_> = people()
        .filter(|(who, _)| reads(&format!("Body{who} ")))
        .collect();
    cover(part("look") > went.len() + 1 && went.len() > 1, others[2]);
    let are_of_a_kind = |one: &Character, other: &Character| {
        one.body & ACT_ISNPC != 0
            && (one.kind, one.body, one.level, one.position)
                == (other.kind, other.body, other.level, other.position)
            && one.name != other.name
    };
    let mut named = went.iter().enumerate();
    cover(
        named.any(|(n, (_, one))| went[..n].iter().any(|(_, other)| are_of_a_kind(one, other))),
        others[3],
    );
    cover(land.mazes && !in_mazes(land).is_empty(), others[4]);
    let walker = &land.characters[who];
    let door = land.rooms[walker.room].exits[way].as_ref();
    let door = door.map_or(0, |door| door.flags);
    let secret = EX_CLOSED | EX_SECRET;
    cover(
        walker.body & ACT_LIQUID != 0 && door & secret == secret && reads(OUTCOMES[0]),
        others[5],
    );
    let there = land.rooms.iter().zip(&walked.after.people);
    let mut on_water = there.filter(|(room, people)| {
        room.sector == Sector::WaterNoSwim as usize
            && room.flags & INDOORS != 0
            && people.contains(&who)
    });
    let flies = walker.has_boat && walker.affected & AFF_FLYING != 0 && part("look") > 0;
    cover(flies && on_water.next().is_some(), others[6]);
    let wakes = |event: &Event| matches!(event, Event::Wake(..));
    cover(walked.events.iter().any(wakes), others[7]);
    let for_others = OUTCOMES[2..6].iter().any(|text| reads(text));
    cover(door & EX_CLOSED != 0 && for_others, others[8]);
    let glow = GLOWS[0] | GLOWS[1];
    let meet = people()
        .zip(&walked.after.characters)
        .any(|((_, before), after)| {
            let is_there = after.as_ref();
            is_there.is_some_and(|after| before.affected & !after.affected & glow != 0)
        });
    cover(meet, others[9]);
    let waits = |who: usize| {
        let is = walked.after.characters[who].as_ref();
        is.is_some_and(|is| is.waits > 0)
    };
    let is_monster = walker.body & (ACT_ISNPC | ACT_POLYSELF) == ACT_ISNPC;
    let is_caught = reads("You are entrapped");
    cover(is_caught && !is_monster && waits(who), others[10]);
    cover(is_caught && is_monster && waits(who), others[11]);
    let another = (0..land.characters.len()).any(|one| one != who && waits(one));
    cover(is_caught && another, others[12]);
    let is_a_god = walker.trust > 0 && walker.body & ACT_ISNPC == 0;
    cover(is_caught && is_a_god && !waits(who), others[13]);
}

/// A client can learn the terrain of its own numbered room. The sector and
/// the INDOORS flag vary independently, even in the shipped world.
#[test]
fn terrain_follows_the_room_a_player_can_map() {
    let mut server = Server::new(program());
    let mut land = street_and_house();
    land.characters.push(Character::new(0));
    // There is no exit south. Inspect the same room without entering
    // water or air, which would take a boat or flight.
    let mut panel = |land: &Land| {
        let walk = both(&mut server, land, 0, SOUTH);
        walk.after.characters[0].as_ref().unwrap().map.clone()
    };
    let names = [
        "inside",
        "city",
        "field",
        "forest",
        "hills",
        "mountain",
        "water",
        "river",
        "air",
        "underwater",
        "desert",
        "sky",
    ];
    for (sector, name) in names.into_iter().enumerate() {
        land.rooms[0].sector = sector;
        for flags in [0, INDOORS] {
            land.rooms[0].flags = flags;
            let room = panel(&land);
            assert_eq!(
                room["terrain"],
                json!({"type": name, "outdoors": flags == 0})
            );
            assert!(room["exits"]["n"].get("terrain").is_none());
            assert!(room["exits"]["n"].get("sky").is_none());
            assert_eq!(room.get("sky").is_some(), flags == 0);
        }
    }

    // The light of the sky changes even in a lit room. In winter the
    // same changes in the weather bring snow and blizzards.
    land.rooms[0].flags = 0;
    for (sunlight, light) in [
        (Sunlight::Rise, "dawn"),
        (Sunlight::Light, "day"),
        (Sunlight::Set, "dusk"),
        (Sunlight::Dark, "night"),
    ] {
        for (sky, month, weather) in [
            (Sky::Cloudless, Month::Breen, "clear"),
            (Sky::Cloudy, Month::Eseris, "cloudy"),
            (Sky::Raining, Month::Drellan, "snow"),
            (Sky::Raining, Month::Eseris, "rain"),
            (Sky::Lightning, Month::Escharia, "storm"),
            (Sky::Lightning, Month::Volanr, "blizzard"),
        ] {
            land.weather = Some(Report {
                sunlight,
                sky,
                month,
                warm_wind: false,
            });
            assert_eq!(
                panel(&land)["sky"],
                json!({ "light": light, "weather": weather })
            );
        }
    }

    // A sector outside the table still has a room, with unknown terrain.
    land.rooms[0].sector = names.len();
    let unknown = panel(&land);
    assert!(unknown["num"].is_number() && unknown.get("terrain").is_none());
    assert!(unknown.get("sky").is_none());

    land.rooms[0].sector = Sector::Forest as usize;
    land.rooms[0].flags = DARK;
    assert_eq!(panel(&land), json!({"num": null}));

    // Two otherwise identical rooms with different ground and no return
    // exit. Revealing the terrain here would distinguish the maze rooms.
    land.rooms[0].flags = 0;
    land.rooms[1].name = land.rooms[0].name;
    land.rooms[1].exits[SOUTH] = None;
    land.mazes = true;
    let maze = panel(&land);
    assert!(maze["name"].is_string() && maze["num"].is_null());
    assert!(maze.get("terrain").is_none());
    assert!(maze.get("sky").is_none());
}

/// Whether each sees each and the room around them, with each flag that has to do with it and without.
/// In the light and in the dark: that is asked only of those whom nothing else decides about. That the
/// rules are the same for all flags together, `equal::sight` proves.
#[test]
fn everybody_sees_whom_they_see_in_the_server() {
    const VIEWERS: [i64; 7] = [
        0,
        AFF_BLIND,
        AFF_GREAT_SIGHT,
        AFF_TRUE_SIGHT,
        AFF_INFRAVISION,
        AFF_DETECT_INVISIBLE,
        AFF_HIDE,
    ];
    const OTHERS: [i64; 4] = [0, AFF_HIDE, AFF_INVISIBLE, AFF_BLIND];
    let classes = [0, CLASS_THIEF, CLASS_PSI, CLASS_THIEF | CLASS_PSI];
    let mut server = Server::new(program());
    let mut asked = [0, 0];
    // The two are in the same room, lit or dark, or one of them is in the dark.
    for (dark, apart) in [(false, false), (true, false), (true, true)] {
        let mut land = street_and_house();
        land.rooms[0].flags = if dark { DARK } else { 0 };
        let mut bodies = Vec::new();
        for affected in VIEWERS {
            for class in classes {
                bodies.push(Character {
                    affected,
                    classes: class,
                    level: 40,
                    ..Character::new(0)
                });
            }
        }
        let viewers = bodies.len();
        for affected in OTHERS {
            for (class, level, flags) in [
                (0, 70, 0),
                (0, 71, 0),
                (CLASS_THIEF, 40, 0),
                (CLASS_THIEF | CLASS_PSI, 40, 0),
                (0, 40, PLR_MASK),
            ] {
                let room = usize::from(apart);
                bodies.push(Character {
                    affected,
                    classes: class,
                    level,
                    flags,
                    ..Character::new(room)
                });
            }
        }
        land.characters = bodies;
        let (theirs, ours) = (server.sights(&land), sights(&land));
        for viewer in 0..viewers {
            let looks = &land.characters[viewer];
            assert_eq!(ours.sees[viewer], theirs.sees[viewer], "{looks:?}");
            asked[0] += ours.sees[viewer].len();
        }
        assert_eq!(ours.room, theirs.room);
        assert_eq!(ours.things, theirs.things);
        asked[1] += ours.room.len();
    }
    // Gods, monsters, those whom only some gods see, and every position.
    let mut land = street_and_house();
    land.rooms[0].flags = DARK;
    for trust in 0..=9 {
        for body in [
            0,
            ACT_ISNPC,
            ACT_ISNPC | ACT_IMMORTAL,
            ACT_ISNPC | ACT_POLYSELF,
        ] {
            for (invisible, sees) in [(0, 0), (1, 0), (5, 0), (9, 5), (10, 10), (0, 1)] {
                for sees_everybody in [false, true] {
                    let one = Character {
                        trust,
                        body,
                        invisible,
                        sees,
                        sees_everybody,
                        position: possible_position(body, land.characters.len() as i64 % 11),
                        ..Character::new(0)
                    };
                    land.characters.push(one.possible());
                }
            }
        }
    }
    // A monster's file can give a position outside either end of the list.
    for position in [-1, 10] {
        land.characters.push(Character {
            body: ACT_ISNPC | ACT_IMMORTAL,
            position,
            level: 1,
            ..Character::new(0)
        });
    }
    let (theirs, ours) = (server.sights(&land), sights(&land));
    assert!(theirs.room.ends_with(&[false, true]));
    assert_eq!(ours, theirs);
    println!("{asked:?} and {} more", ours.sees.len().pow(2));
}

/// The rooms whose numbers the map of a player does not tell. With few names, many rooms look like
/// their neighbours, and half of the exits lead back.
#[test]
fn mazes_are_those_of_the_server() {
    let lands = |g: &mut Source| {
        let rooms = g.int(1..=12);
        let mut land = Land::default();
        for _ in 0..rooms {
            land.rooms.push(Room {
                name: g.int(0..=2),
                ..Room::default()
            });
        }
        for _ in 0..g.int(0..=2 * rooms) {
            let (from, to) = (g.int(0..=rooms - 1), g.int(0..=rooms - 1));
            let there = g.int(0..=5);
            land.rooms[from].exits[there] = way(to);
            if g.bool_with(0.8) {
                land.rooms[to].exits[[2, 3, 0, 1, 5, 4][there]] = way(from);
            }
        }
        land
    };
    let mut server = Server::new(program());
    let outcomes = [
        "no maze",
        "a maze",
        "two mazes or a large one",
        "alike, and no maze",
    ];
    reaches(&outcomes, 1_500, lands, |land| {
        let found = in_mazes(&land);
        assert_eq!(found, server.mazes(&land));
        cover(found.is_empty(), outcomes[0]);
        cover(!found.is_empty(), outcomes[1]);
        cover(found.len() > 3, outcomes[2]);
        let alike = land.rooms.iter().enumerate().any(|(n, room)| {
            let to = room.exits.iter().flatten().map(|way| way.to);
            let mut to = to.filter_map(|to| match to {
                Leads::To(to) if to != n => Some(to),
                _ => None,
            });
            to.any(|to| land.rooms[to].name == room.name && !found.contains(&n))
        });
        cover(alike, outcomes[3]);
    });
}

/// The same in the rooms of the game's own world, of which many look alike.
#[test]
fn the_mazes_of_the_world_are_those_of_the_server() {
    let world = World::new(Definitions {
        rooms: shipped().rooms.clone(),
        ..shipped_items(&[])
    });
    let rooms: Vec<_> = world.rooms().collect();
    let places = rooms.iter().enumerate();
    let places: BTreeMap<_, _> = places.map(|(n, (_, room))| (room.number(), n)).collect();
    // The server is told by a number which rooms have the same name and the same description.
    let mut looks = BTreeMap::new();
    let mut land = Land::default();
    for (_, room) in &rooms {
        let next = looks.len();
        let name = *looks
            .entry((room.name.as_bytes(), room.description.as_bytes()))
            .or_insert(next);
        let mut like = Room {
            name,
            ..Room::default()
        };
        for ((_, exit), way) in room.exits.iter().zip(&mut like.exits) {
            *way = exit.as_ref().map(|exit| {
                Way::new(match exit.to {
                    RoomNumber::NOWHERE => Leads::Nowhere,
                    to => places.get(&to).map_or(Leads::Astray, |to| Leads::To(*to)),
                })
            });
        }
        land.rooms.push(like);
    }
    let found = mazes(&world);
    let ours = rooms.iter().enumerate();
    let ours = ours.filter(|(_, (_, room))| found.contains(&room.number()));
    let ours: Vec<_> = ours.map(|(n, _)| n).collect();
    println!("{} of {} rooms are in mazes", ours.len(), rooms.len());
    assert!(!ours.is_empty());
    let mut server = Server::new(program());
    server.compares_unplaced();
    assert_eq!(ours, server.mazes(&land));
}

/// The programs that run for whoever has come into a room.
const ON_ARRIVAL: [&str; 4] = ["entry", "entry2", "greet", "greet2"];

fn is_part(event: &Event, parts: &[&str]) -> bool {
    matches!(event, Event::Part(part, ..) if parts.contains(&part.as_str()))
}

/// Everybody has come before anybody is greeted, and nobody is greeted twice.
fn greets_in_order(walked: &Walked) {
    let events = &walked.events;
    let greeted = events.iter().position(|event| is_part(event, &ON_ARRIVAL));
    let came = events.iter().rposition(|event| is_part(event, &["look"]));
    if let (Some(greeted), Some(came)) = (greeted, came) {
        assert!(came < greeted, "{events:#?}");
    }
    let mut once = BTreeSet::new();
    for event in events.iter().filter(|event| is_part(event, &ON_ARRIVAL)) {
        assert!(once.insert(format!("{event:?}")), "{event:?} twice");
    }
}

/// Everything that happens, in its order, everything that anybody reads, who is where then and what
/// has changed about them, and the map that the client of each would show.
#[test]
fn somebody_walks_as_in_the_server() {
    walks(&mut Server::new(program()), 6_000);
}

fn walks(server: &mut Server, cases: u64) {
    reaches(&OUTCOMES, cases, some_land, |(land, who, way)| {
        let walked = both(server, &land, who, way);
        greets_in_order(&walked);
        note(&land, who, way, &walked);
    });
}

/// A program that runs as somebody arrives moves or ends anybody: them, whoever is to be greeted
/// next, or the one who greets.
#[test]
fn whoever_arrives_may_be_moved_or_ended() {
    arrivals(&mut Server::new(program()), 1_000);
}

/// What patch 0142 mended came up once in 10,000 cases. Here the first use of what is gone ends the
/// server, and so more of them count.
#[test]
#[ignore = "a long run, see README.md"]
fn nobody_who_is_gone_walks_on() {
    let program = driver("movement", Build::Sanitize);
    walks(&mut Server::new(&program), 10_000);
    arrivals(&mut Server::new(&program), 10_000);
}

fn arrivals(server: &mut Server, cases: u64) {
    let lands = |g: &mut Source| {
        let (mut land, who, way) = some_land(g);
        // Somebody arrives more often than not.
        land.characters[who].moves = 1000;
        let one = land.characters[who].clone();
        land.characters[who] = Character { trust: 9, ..one }.possible();
        let then = (g.int(0..=1_000), g.int(0..=1_000), g.bool());
        (land, who, way, then)
    };
    let outcomes = [
        "ended",
        "moved",
        "nobody arrives",
        "somebody is not greeted",
    ];
    reaches(&outcomes, cases, lands, |(mut land, who, way, then)| {
        let (which, whom, ends) = then;
        let walked = both(server, &land, who, way);
        let greeted = |walked: &Walked| {
            let events = walked.events.iter();
            events.filter(|event| is_part(event, &ON_ARRIVAL)).count()
        };
        let programs = walked.events.iter().enumerate();
        let programs = programs.filter(|(_, event)| is_part(event, &ON_ARRIVAL));
        let programs: Vec<_> = programs.map(|(n, _)| n).collect();
        cover(programs.is_empty(), outcomes[2]);
        if programs.is_empty() {
            return;
        }
        // Whoever is gone already cannot be ended.
        let there = (0..land.characters.len()).filter(|n| walked.after.characters[*n].is_some());
        let there: Vec<_> = there.collect();
        let whom = there[whom % there.len()];
        let what = if ends {
            Then::Gone(whom)
        } else {
            Then::Go(whom, which % land.rooms.len())
        };
        land.then = vec![(programs[which % programs.len()], what)];
        let then = both(server, &land, who, way);
        greets_in_order(&then);
        cover(ends, outcomes[0]);
        cover(!ends, outcomes[1]);
        cover(greeted(&then) < greeted(&walked), outcomes[3]);
    });
}

// ---- The model of a group ------------------------------------------------------------------

/// Whoever walks, and the others as they come: the names in spec/group/Recording.cfg.
const PEOPLE: [&str; 4] = ["you", "ann", "bob", "cat"];

/// A land with four characters who follow the one who walks, or one another, on foot.
fn some_group(g: &mut Source) -> (Land, usize) {
    let (mut land, _, way) = some_land(g);
    land.mount.clear();
    land.follow.clear();
    land.mazes = false;
    // Another room, from which the same way leads to the same room.
    let away = land.rooms.len();
    land.rooms.push(Room::default());
    let you = Character {
        fate: Fate::default(),
        trust: *g.pick(&[0, 9]),
        body: 0,
        affected: 0,
        drunk: 0,
        moves: 1000,
        webbed: false,
        attackers: 0,
        ..land.characters[0].clone()
    };
    let here = you.room;
    land.characters.truncate(1);
    land.characters[0] = you;
    for who in 1..PEOPLE.len() {
        let there = if g.bool_with(0.8) { here } else { away };
        let mut one = some_character(g, 1);
        one.room = there;
        one.position = Position::Standing as i64;
        one.moves = 1000;
        land.characters.push(one);
        if g.bool_with(0.9) {
            land.follow.push((who, g.int(0..=who - 1)));
        }
    }
    // The way leads to another room, in which there may be a trap or death for mortals.
    let to = g.int(0..=away - 1);
    let to = if to == here { away } else { to };
    land.rooms[here].exits[way] = self::way(to);
    land.rooms[to].flags = *g.pick(&[0, 0, 0, DEATH]);
    land.rooms[to].sector = CITY;
    land.rooms[away].exits[way] = self::way(to);
    (land, way)
}

/// What happened, in the steps of spec/group/Group.tla.
fn recording(land: &Land, way: usize, walked: &Walked) -> Vec<Value> {
    let here = land.characters[0].room;
    let Some(Leads::To(there)) = land.rooms[here].exits[way].as_ref().map(|way| way.to) else {
        panic!("the way leads nowhere: {land:#?}");
    };
    let place = |room| match room {
        room if room == here => "here",
        room if room == there => "there",
        _ => "elsewhere",
    };
    let of_all = |what: &dyn Fn(usize) -> &'static str| {
        let all = PEOPLE.iter().enumerate();
        Value::Object(
            all.map(|(n, one)| (one.to_string(), json!(what(n))))
                .collect(),
        )
    };
    let leader = |who: usize| {
        let leads = land.follow.iter().find(|(one, _)| *one == who);
        leads.map_or("None", |(_, leader)| PEOPLE[*leader])
    };
    let at = of_all(&|who| place(land.characters[who].room));
    let mut trace = vec![json!({"state": {"at": at, "leader": of_all(&leader)}})];
    let mut now: Vec<_> = land.characters.iter().map(|c| place(c.room)).collect();
    let mut on_the_way = None;
    let mut greeted = BTreeSet::new();
    let line = |action: &str, who: usize| json!({"action": action, "params": [PEOPLE[who]]});
    for (n, event) in walked.events.iter().enumerate() {
        if let Event::Part(part, who, _) = event {
            let who = *who;
            let action = match part.as_str() {
                "special" => "Ask",
                "trap" => "Pay",
                "look" => "Come",
                "death" => "Die",
                part if ON_ARRIVAL.contains(&part) && greeted.insert(who) => "Greet",
                _ => "",
            };
            // Nothing says that somebody stops, but that it goes on with another one.
            if ["Ask", "Die", "Greet"].contains(&action) {
                trace.extend(on_the_way.take().map(|who| line("Stop", who)));
            }
            match action {
                "Ask" => on_the_way = Some(who),
                "Come" => (on_the_way, now[who]) = (None, "there"),
                "Die" => now[who] = "gone",
                _ => {}
            }
            if !action.is_empty() {
                trace.push(line(action, who));
            }
        }
        for (_, then) in land.then.iter().filter(|(after, _)| *after == n) {
            let (who, to) = match *then {
                Then::Go(who, room) => (who, place(room)),
                Then::Gone(who) => (who, "gone"),
            };
            if ![to, "gone"].contains(&now[who]) {
                now[who] = to;
                trace.push(match on_the_way.take() {
                    Some(one) => {
                        json!({"action": "Trap", "params": [PEOPLE[one], PEOPLE[who], to]})
                    }
                    None => json!({"action": "Program", "params": [PEOPLE[who], to]}),
                });
            }
        }
    }
    trace.extend(on_the_way.map(|who| line("Stop", who)));
    let room_of = |who: usize| {
        let there = walked
            .after
            .people
            .iter()
            .position(|all| all.contains(&who));
        there.map_or("gone", place)
    };
    trace.last_mut().unwrap()["state"] = json!({"at": of_all(&room_of)});
    trace
}

fn refused(trace: &[Value]) -> Option<usize> {
    not_in_the_model("group/Group", &[], trace)
}

/// Both servers take a group through an exit as in the model, also where a trap or a greeting moves
/// or ends one of them. A trap can do that to another one than who sets it off.
#[test]
fn groups_conform() {
    let mut server = Server::new(program());
    let lands = |g: &mut Source| {
        let (land, way) = some_group(g);
        let which = (g.int(0..=1_000), g.int(1..=1_000), g.int(0..=2));
        (land, way, which)
    };
    let outcomes = [
        "undisturbed",
        "on arrival",
        "by a trap",
        "three have come",
        "a death",
    ];
    reaches(
        &outcomes,
        60,
        lands,
        |(mut land, way, (which, whom, kind))| {
            let undisturbed = both(&mut server, &land, 0, way);
            let events = undisturbed.events.iter().enumerate();
            let parts: &[&str] = match kind {
                0 => &[],
                1 => &ON_ARRIVAL,
                _ => &["trap"],
            };
            let events: Vec<_> = events.filter(|(_, e)| is_part(e, parts)).collect();
            let mut walked = undisturbed.clone();
            let is_there = |who: usize| undisturbed.after.characters[who].is_some();
            if let Some((n, event)) = events.get(which % events.len().max(1)) {
                let Event::Part(_, walker, _) = event else {
                    unreachable!()
                };
                let mut who = whom % PEOPLE.len();
                if kind == 2 {
                    land.characters[*walker].fate.trap = true;
                    if !is_there(who) {
                        who = *walker;
                    }
                } else if !is_there(who) {
                    return;
                }
                let away = land.rooms.len() - 1;
                let what = match whom % 3 {
                    0 => Then::Gone(who),
                    _ => Then::Go(who, away),
                };
                land.then = vec![(*n, what)];
                walked = both(&mut server, &land, 0, way);
            }
            let trace = recording(&land, way, &walked);
            assert_eq!(refused(&trace), None, "{trace:#?}");
            cover(land.then.is_empty(), outcomes[0]);
            cover(!land.then.is_empty() && kind == 1, outcomes[1]);
            cover(!land.then.is_empty() && kind == 2, outcomes[2]);
            let looks = walked.events.iter().filter(|e| is_part(e, &["look"]));
            cover(looks.count() >= 3, outcomes[3]);
            let death = |event: &Event| is_part(event, &["death"]);
            cover(walked.events.iter().any(death), outcomes[4]);
        },
    );
}

/// The model refuses each of these at the first step that is wrong.
#[test]
fn wrong_groups_are_refused() {
    let mut land = street_and_house();
    land.characters = vec![Character::new(0); PEOPLE.len()];
    land.follow = vec![(1, 0), (2, 1), (3, 1)];
    let walked = both(&mut Server::new(program()), &land, 0, NORTH);
    let recorded = recording(&land, NORTH, &walked);
    assert_eq!(refused(&recorded), None);
    let step = |action: &str, who: usize| {
        let is = |line: &Value| line["action"] == action && line["params"][0] == PEOPLE[who];
        let step = recorded.iter().position(is);
        step.unwrap_or_else(|| panic!("no {action} of {who}: {recorded:#?}"))
    };
    let wrong = |change: &dyn Fn(&mut Vec<Value>)| {
        let mut wrong = recorded.clone();
        change(&mut wrong);
        refused(&wrong).expect("a wrong recording") - 1
    };

    let greeted = step("Greet", 0);
    let too_soon = step("Come", 0) + 1;
    let before_others_come = |all: &mut Vec<Value>| {
        let greets = all.remove(greeted);
        all.insert(too_soon, greets);
    };
    assert_eq!(wrong(&before_others_come), too_soon + 1);

    let from_afar = |all: &mut Vec<Value>| all[0]["state"]["at"]["bob"] = json!("elsewhere");
    assert_eq!(wrong(&from_afar), step("Ask", 2));

    let pays = step("Pay", 1);
    let for_nothing = |all: &mut Vec<Value>| drop(all.remove(pays));
    assert_eq!(wrong(&for_nothing), pays);

    let taken_away = |all: &mut Vec<Value>| {
        all.insert(
            pays + 1,
            json!({"action": "Trap", "params": ["ann", "ann", "elsewhere"]}),
        );
    };
    assert_eq!(wrong(&taken_away), pays + 2);

    let gone = |all: &mut Vec<Value>| {
        all.insert(
            greeted + 1,
            json!({"action": "Program", "params": ["ann", "gone"]}),
        );
    };
    assert_eq!(wrong(&gone), step("Greet", 1) + 1);
}
