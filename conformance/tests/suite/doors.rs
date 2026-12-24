//! What is read of doors: `drive/movement.c`.

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::doors::Worked;
use conformance::movement::{Character, Land, Leads, Room, Server, Thing, ThingIs, Way};
use game::world::code::ItemKind;
use game::world::flags::DoorFlags;

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("movement", Build::Normal))
}

/// The first one does this.
fn done(server: &mut Server, land: &Land, line: &str) -> Worked {
    let theirs = server.work(land, 0, line);
    theirs.unwrap_or_else(|how| panic!("the server ended with {how}: {land:#?}"))
}

const NORTH: usize = 0;
const SOUTH: usize = 2;
/// The number of the key that fits.
const KEY: i64 = 7;

/// Two rooms with a door between them, and somebody on each side and one who does it.
fn a_door(front: Way, back: Way) -> Land {
    let mut rooms = vec![Room::default(), Room::default()];
    rooms[0].exits[NORTH] = Some(front);
    rooms[1].exits[SOUTH] = Some(back);
    Land {
        rooms,
        characters: [0, 0, 1].map(Character::new).to_vec(),
        ..Land::default()
    }
}

fn thing(is: ThingIs, kind: ItemKind, number: i64, names: &str) -> Thing {
    Thing {
        is,
        number,
        kind,
        flags: 0,
        key: -1,
        names: names.to_string(),
    }
}

fn readers(worked: &Worked, who: usize) -> Vec<&str> {
    let read = worked.read.iter().filter(|(reader, _)| *reader == who);
    read.map(|(_, text)| text.trim_end()).collect()
}

/// Patch 0196: both sides read one name of a door, and nobody reads that a secret one is called so.
#[test]
fn a_door_has_one_name_on_both_sides() {
    let mut server = Server::new(program());
    let names = [
        (None, "door"),
        (Some("gate"), "gate"),
        (Some("gate iron wooden"), "gate"),
        (Some("secret"), "door"),
        (Some("secret door"), "door"),
        (Some("secretary"), "secretary"),
        (Some("2nd door"), "door"),
    ];
    for (keyword, name) in names {
        let way = |to, flags: DoorFlags| Way {
            flags: flags.0.into(),
            key: KEY,
            keyword: keyword.map(str::to_string),
            ..Way::new(to)
        };
        let mut read = |flags: DoorFlags, line: &str| {
            let mut land = a_door(way(Leads::To(1), flags), way(Leads::To(0), flags));
            let held = ThingIs::HeldBy(0);
            land.things = vec![thing(held, ItemKind::Key, KEY, "key")];
            let worked = done(&mut server, &land, line);
            [1, 2].map(|who| readers(&worked, who).join("|"))
        };
        // Nobody finds a door by the word `secret` with its direction.
        let word = keyword.and_then(|names| names.split(' ').rfind(|name| *name != "secret"));
        let Some(word) = word.or(keyword.is_none().then_some("door")) else {
            continue;
        };
        let line = |work| format!("{work} {word} north");
        let open = DoorFlags::ISDOOR;
        let closed = open.with(DoorFlags::CLOSED);
        let locked = closed.with(DoorFlags::LOCKED);
        let behind = format!("The {name} is opened from the other side.");
        assert_eq!(
            read(closed, &line("open")),
            [format!("Body0 opens the {name}."), behind.clone()]
        );
        assert_eq!(
            read(open, &line("close")),
            [
                format!("Body0 closes the {name}."),
                format!("The {name} closes quietly.")
            ]
        );
        assert_eq!(
            read(closed, &line("lock")),
            [format!("Body0 locks the {name}."), String::new()]
        );
        assert_eq!(
            read(locked, &line("unlock")),
            [format!("Body0 unlocks the {name}."), String::new()]
        );
        assert_eq!(
            read(locked, &format!("burst {NORTH}")),
            [String::new(), behind]
        );
    }
}
