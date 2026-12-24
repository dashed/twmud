//! Doors and containers: `game::doors` must do as `do_open`, `do_close`, `do_lock`, `do_unlock` and the
//! two halves of `doorbash` do (`drive/movement.c`).

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::doors::{Worked, worked};
use conformance::movement::flag::{AFF_BLIND, AFF_INVISIBLE, DARK, PLR_COLOR};
use conformance::movement::{Character, Land, Leads, Room, Server, Thing, ThingIs, Way};
use ephyra::Source;
use game::world::code::ItemKind;
use game::world::flags::{ContainerFlags, DoorFlags};

use crate::{cover, reaches};

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("movement", Build::Normal))
}

/// The first one does this. The same in Rust, too.
fn both(server: &mut Server, land: &Land, line: &str) -> Worked {
    let theirs = server.work(land, 0, line);
    let theirs = theirs.unwrap_or_else(|how| panic!("the server ended with {how}: {land:#?}"));
    let ours = worked(land, 0, line);
    assert_eq!(ours, theirs, "{line:?} in {land:#?}");
    theirs
}

const WORK: [&str; 4] = ["open", "close", "lock", "unlock"];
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

/// Whatever can be about a door or a container, everything is told and changed that the server
/// tells and changes.
#[test]
fn every_door_and_container_works_as_in_the_server() {
    let mut server = Server::new(program());
    let mut told = std::collections::BTreeSet::new();
    let doors = [
        DoorFlags::ISDOOR,
        DoorFlags::CLOSED,
        DoorFlags::LOCKED,
        DoorFlags::SECRET,
        DoorFlags::PICKPROOF,
    ];
    let commands = WORK.map(|work| format!("{work} gate north"));
    let deeds = commands.into_iter().chain([format!("burst {NORTH}")]);
    let deeds: Vec<_> = deeds.collect();
    let holds = [None, Some(ThingIs::CarriedBy(0)), Some(ThingIs::HeldBy(0))];
    for set in 0..1i64 << doors.len() {
        let flags = doors.iter().enumerate();
        let flags = flags.filter(|(n, _)| set >> n & 1 != 0);
        let flags = flags.map(|(_, flag)| i64::from(flag.0)).sum();
        for (hold, key) in [
            (holds[0], KEY),
            (holds[1], KEY),
            (holds[2], KEY),
            (holds[0], -1),
        ] {
            let named = |to, name: &str| Way {
                flags,
                key,
                keyword: Some(name.to_string()),
                ..Way::new(to)
            };
            let mut land = a_door(
                named(Leads::To(1), "gate iron"),
                named(Leads::To(0), "gate iron"),
            );
            let key = hold.map(|hold| thing(hold, ItemKind::Key, KEY, "key"));
            land.things.extend(key);
            for deed in &deeds {
                told.extend(both(&mut server, &land, deed).read);
            }
        }
    }
    for set in 0..16 {
        for (hold, key) in [
            (holds[0], KEY),
            (holds[1], KEY),
            (holds[2], KEY),
            (holds[0], -1),
        ] {
            let mut land = a_door(Way::new(Leads::To(1)), Way::new(Leads::To(0)));
            land.things.push(Thing {
                flags: set,
                key,
                ..thing(ThingIs::OnTheFloor(0), ItemKind::Container, 1, "chest")
            });
            let key = hold.map(|hold| thing(hold, ItemKind::Key, KEY, "key"));
            land.things.extend(key);
            for work in WORK {
                told.extend(both(&mut server, &land, &format!("{work} chest")).read);
            }
        }
    }
    let told = |text: &str| told.iter().any(|(who, read)| *who == 0 && read == text);
    let refusals = REFUSALS.iter().filter(|text| !told(&format!("{text}\n\r")));
    assert_eq!(refusals.collect::<Vec<_>>(), Vec::<&&str>::new());
}

/// All that somebody reads who finds a door or a container and cannot do with it what they want.
const REFUSALS: [&str; 24] = [
    "That's impossible, I'm afraid.",
    "It's already open!",
    "It seems to be locked.",
    "That's absurd.",
    "It's already closed!",
    "You have to close it first, I'm afraid.",
    "There does not seem to be any keyholes.",
    "You don't have the proper key.",
    "It's already locked!",
    "Heck.. it ain't even closed!",
    "You can't seem to spot any keyholes.",
    "You do not have the proper key for that.",
    "It's already unlocked, it seems.",
    "But it's already open!",
    "You can't do that.",
    "But it's already closed!",
    "That's impossible.",
    "Maybe you should close it first...",
    "That thing can't be locked.",
    "You don't seem to have the proper key.",
    "It is locked already.",
    "Odd - you can't seem to find a keyhole.",
    "Oh.. it wasn't locked, after all.",
    "Ok.",
];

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
            let worked = both(&mut server, &land, line);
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

fn some_of(g: &mut Source, flags: &[i64], chance: f64) -> i64 {
    let flags = flags.iter().filter(|_| g.bool_with(chance));
    flags.sum()
}

const WORDS: [&str; 9] = [
    "gate", "iron", "secret", "door", "chest", "bag", "2.chest", "gat", "key",
];
const WAYS: [&str; 6] = ["north", "east", "south", "west", "up", "down"];
/// For each of the six, the way back.
const BACK: [usize; 6] = [2, 3, 0, 1, 5, 4];

fn some_names(g: &mut Source, of: &[&str]) -> String {
    let names: Vec<_> = (0..g.int(1..=2)).map(|_| *g.pick(of)).collect();
    names.join(" ")
}

fn some_way(g: &mut Source, to: Leads) -> Way {
    let door = |flag: DoorFlags| i64::from(flag.0);
    let more = [DoorFlags::SECRET, DoorFlags::PICKPROOF].map(door);
    let mut flags = some_of(g, &more, 0.15);
    flags |= some_of(g, &[door(DoorFlags::ISDOOR)], 0.9);
    flags |= some_of(g, &[door(DoorFlags::CLOSED)], 0.6);
    flags |= some_of(g, &[door(DoorFlags::LOCKED)], 0.4);
    let named = g.bool_with(0.85);
    Way {
        flags,
        key: *g.pick(&[-1, KEY, KEY, KEY + 1]),
        keyword: named.then(|| some_names(g, &["gate", "iron", "secret", "door", "door"])),
        ..Way::new(to)
    }
}

fn some_thing(g: &mut Source, characters: usize) -> Thing {
    let is = match g.int(0..=5) {
        0..=2 => ThingIs::OnTheFloor(0),
        3 => ThingIs::CarriedBy(g.int(0..=characters - 1)),
        _ => ThingIs::CarriedBy(0),
    };
    if g.bool_with(0.5) {
        let number = *g.pick(&[KEY, KEY, KEY + 1, -1]);
        return thing(is, ItemKind::Key, number, "key");
    }
    let container = |flag: ContainerFlags| i64::from(flag.0);
    let mut flags = some_of(g, &[container(ContainerFlags::CLOSEABLE)], 0.85);
    flags |= some_of(g, &[container(ContainerFlags::CLOSED)], 0.6);
    flags |= some_of(g, &[container(ContainerFlags::LOCKED)], 0.4);
    let kind = *g.pick(&[
        ItemKind::Container,
        ItemKind::Container,
        ItemKind::Container,
        ItemKind::Trash,
    ]);
    Thing {
        flags,
        key: *g.pick(&[-1, KEY, KEY, KEY + 1]),
        ..thing(is, kind, 1, &some_names(g, &["chest", "bag", "door"]))
    }
}

/// Whoever does it is the first, in the first room.
fn some_land(g: &mut Source) -> Land {
    let rooms = g.int(2..=3);
    let mut land = Land {
        rooms: (0..rooms)
            .map(|_| Room {
                flags: some_of(g, &[DARK], 0.1),
                ..Room::default()
            })
            .collect(),
        ..Land::default()
    };
    for (way, back) in BACK.into_iter().enumerate() {
        if !g.bool_with(0.45) {
            continue;
        }
        let to = g.int(0..=rooms - 1);
        let leads = match g.int(0..=11) {
            0 => Leads::Nowhere,
            1 => Leads::Astray,
            _ => Leads::To(to),
        };
        land.rooms[0].exits[way] = Some(some_way(g, leads));
        // The way back is there as a rule, and leads back.
        if to != 0 && g.bool_with(0.85) {
            let leads = Leads::To(if g.bool_with(0.9) { 0 } else { to });
            land.rooms[to].exits[back] = Some(some_way(g, leads));
        }
    }
    land.characters = (0..g.int(2..=7))
        .map(|n| Character {
            affected: some_of(g, &[AFF_INVISIBLE], 0.1)
                | some_of(g, &[AFF_BLIND], if n == 0 { 0.1 } else { 0.3 }),
            flags: some_of(g, &[PLR_COLOR], 0.3),
            position: if n == 0 || g.bool_with(0.9) { 8 } else { 4 },
            level: 1,
            // As a rule, there is somebody on both sides of a door.
            ..Character::new(match n {
                0 | 1 | 3 => 0,
                2 => 1,
                _ => g.int(0..=rooms - 1),
            })
        })
        .collect();
    let characters = land.characters.len();
    land.things = (0..g.int(0..=4))
        .map(|_| some_thing(g, characters))
        .collect();
    if g.bool_with(0.2) {
        let number = *g.pick(&[KEY, KEY + 1, -1]);
        land.things
            .push(thing(ThingIs::HeldBy(0), ItemKind::Key, number, "key"));
    }
    land
}

/// What is typed for a door that is there, by one of its names as a rule.
fn some_argument(g: &mut Source, land: &Land, way: usize) -> String {
    let exit = land.rooms[0].exits[way].as_ref();
    let names = exit
        .and_then(|exit| exit.keyword.as_deref())
        .unwrap_or("door");
    let names: Vec<_> = names.split(' ').collect();
    let mut what = match g.bool_with(0.85) {
        true => g.pick(&names).to_string(),
        false => g.pick(&WORDS).to_string(),
    };
    if g.bool_with(0.1) {
        what = what.to_uppercase();
    }
    let direction = match g.int(0..=13) {
        0..=2 => return format!("{what}{}", g.pick(&["", "", " ", "  "])),
        3..=10 => WAYS[way].to_string(),
        11 => WAYS[way][..1].to_uppercase(),
        12 => WAYS[way][..g.int(1..=WAYS[way].len())].to_string(),
        _ => g.pick(&["x", "northward", "gate", "n.", "2"]).to_string(),
    };
    let between = *g.pick(&[" ", " ", " ", "  ", " the ", " to the "]);
    let before = *g.pick(&["", "", "", " ", "the "]);
    format!("{before}{what}{between}{direction}")
}

/// A key that fits, for whoever does it, and as a rule nothing at hand that is called as what they
/// want.
fn some_key(g: &mut Source, land: &mut Land) {
    if g.bool_with(0.8) {
        land.things.retain(|thing| thing.kind == ItemKind::Key);
    }
    let holds = land
        .things
        .iter()
        .any(|thing| thing.is == ThingIs::HeldBy(0));
    let is = match holds || g.bool_with(0.5) {
        true => ThingIs::CarriedBy(0),
        false => ThingIs::HeldBy(0),
    };
    land.things.push(thing(is, ItemKind::Key, KEY, "key"));
}

/// A door on this way with which it can be done.
fn fit_door(g: &mut Source, land: &mut Land, way: usize, closed: bool, locked: bool) {
    let to = g.int(1..=land.rooms.len() - 1);
    let door = |flag: DoorFlags, is: bool| if is { i64::from(flag.0) } else { 0 };
    let flags = door(DoorFlags::ISDOOR, true)
        | door(DoorFlags::CLOSED, closed)
        | door(DoorFlags::LOCKED, locked)
        | door(DoorFlags::SECRET, g.bool_with(0.6));
    let [front, back] = [to, 0].map(|to| Way {
        flags,
        key: KEY,
        ..some_way(g, Leads::To(to))
    });
    land.rooms[0].exits[way] = Some(front);
    land.rooms[to].exits[BACK[way]] = Some(back);
    some_key(g, land);
}

/// A chest that is there, with which it can be done.
fn fit_chest(g: &mut Source, land: &mut Land, closed: bool, locked: bool) {
    let container = |flag: ContainerFlags, is: bool| if is { i64::from(flag.0) } else { 0 };
    let chest = Thing {
        flags: container(ContainerFlags::CLOSEABLE, true)
            | container(ContainerFlags::CLOSED, closed)
            | container(ContainerFlags::LOCKED, locked),
        key: KEY,
        ..thing(ThingIs::OnTheFloor(0), ItemKind::Container, 1, "chest")
    };
    some_key(g, land);
    // The last to come is the first that is found.
    land.things.push(chest);
}

/// Most can be read when something opens.
const MOSTLY_OPEN: [&str; 9] = [
    "open", "open", "open", "close", "close", "lock", "lock", "unlock", "unlock",
];

/// The line is as [`Server::work`] has it.
fn some_scene(g: &mut Source) -> (Land, String) {
    let mut land = some_land(g);
    let work = *g.pick(&MOSTLY_OPEN);
    // As a rule, something comes of it.
    let fits = g.bool_with(0.8);
    let closed = work != "close";
    let locked = work == "unlock";
    match g.int(0..=99) {
        0..=10 => {
            let nothing = g.pick(&["", " ", "the", "at the"]);
            return (land, format!("{work} {nothing}"));
        }
        11..=52 => {
            if fits {
                fit_chest(g, &mut land, closed, locked);
            }
            let name = match g.bool_with(0.8) {
                true => "chest",
                false => *g.pick(&["bag", "key", "ches"]),
            };
            return (land, format!("{work} {name}"));
        }
        53..=95 => {
            let way = g.int(0..=5);
            if fits {
                fit_door(g, &mut land, way, closed, locked);
            }
            let argument = some_argument(g, &land, way);
            return (land, format!("{work} {argument}"));
        }
        _ => {}
    }
    let way = g.int(0..=5);
    if fits || land.rooms[0].exits[way].is_none() {
        fit_door(g, &mut land, way, true, true);
    }
    (land, format!("burst {way}"))
}

/// What is read that is not in [`every_door_and_container_works_as_in_the_server`], by its beginning
/// and its end.
const OUTCOMES: [(&str, &str); 24] = [
    ("Open what?", ""),
    ("Close what?", ""),
    ("Lock what?", ""),
    ("Unlock what?", ""),
    ("That's not a container.", ""),
    ("That's not a direction.", ""),
    ("I see no ", " there."),
    ("I see no ", " here."),
    ("Body0 opens the ", ""),
    ("Someone opens something.", ""),
    ("Body0 opens ", "chest."),
    ("Body0 closes the ", ""),
    ("Body0 closes ", "chest."),
    ("Body0 locks the ", ""),
    ("Body0 locks ", " - 'cluck', it says."),
    ("Body0 unlocks the ", ""),
    ("Body0 unlocks ", "chest."),
    ("Body0 reveals a hidden passage!", ""),
    ("The ", " is opened from the other side."),
    ("The door is opened from the other side.", ""),
    ("The ", " closes quietly."),
    ("The door closes quietly.", ""),
    ("*Click*", ""),
    ("*Cluck*", ""),
];

/// Who reads what, in its order, and what is open, closed and locked then: in rooms with several
/// doors, with things of the same names, people who see and who do not, and words that name nothing.
#[test]
fn somebody_works_doors_as_in_the_server() {
    let mut server = Server::new(program());
    let names = OUTCOMES.map(|(begins, ends)| format!("{begins}{ends}"));
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    reaches(&names, 4_000, some_scene, |(land, line)| {
        let worked = both(&mut server, &land, &line);
        for ((begins, ends), name) in OUTCOMES.iter().zip(&names) {
            let is = |text: &str| {
                let text = text.trim_end();
                text.starts_with(begins) && text.ends_with(ends)
            };
            cover(worked.read.iter().any(|(_, text)| is(text)), *name);
        }
    });
}
