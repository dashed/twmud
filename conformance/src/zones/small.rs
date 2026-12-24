//! A small world: some zones of a few rooms each, with a few kinds of monsters and items that make a
//! difference to a reset.

use std::fs;
use std::path::PathBuf;

use game::world::code::{Code, ItemKind};
use game::world::flags::ItemFlags;
use rules::position::Position;

#[derive(Clone, Debug)]
pub struct Zone {
    pub lifespan: i32,
    /// `reset_mode`
    pub mode: i32,
    pub can_be_swept: bool,
    /// As in the file.
    pub commands: Vec<String>,
}

/// Each zone has so many. The first is `room(0, 0)`, the void.
pub const ROOMS: i32 = 3;

pub fn room(zone: usize, which: i32) -> i32 {
    zone as i32 * 10 + which
}

/// The kinds of monsters: their alignment, their position in the file, their usual position, and
/// whether they make sounds.
const MONSTERS: [(i32, Position, Position, bool); 6] = [
    (0, Position::Standing, Position::Standing, false),
    (500, Position::Standing, Position::Standing, false),
    (-500, Position::Sitting, Position::Standing, true),
    (0, Position::Sleeping, Position::Sleeping, true),
    (349, Position::Sleeping, Position::Standing, true),
    (-349, Position::Resting, Position::Sleeping, true),
];

struct Item {
    kind: ItemKind,
    /// `value[0]`
    value: i32,
    flags: ItemFlags,
    cost: i32,
    level: i32,
}

/// The kinds of items: those of which there is never as many as the limit, those that not
/// everybody can wear, and so on.
const ITEMS: [Item; 12] = {
    const fn item(kind: ItemKind, value: i32, flags: ItemFlags, cost: i32, level: i32) -> Item {
        Item {
            kind,
            value,
            flags,
            cost,
            level,
        }
    }
    const NONE: ItemFlags = ItemFlags(0);
    [
        item(ItemKind::Key, 0, NONE, 0, 1),
        item(ItemKind::Treasure, 0, NONE, 100, 99),
        item(ItemKind::Weapon, 0, NONE, 6000, 99),
        item(ItemKind::Armor, 3, ItemFlags::ANTI_EVIL, 6000, 100),
        item(ItemKind::Armor, 3, ItemFlags::ANTI_GOOD, 10, 119),
        item(ItemKind::Worn, 0, ItemFlags::ANTI_NEUTRAL, 10, 120),
        item(ItemKind::Container, 50, NONE, 10, 1),
        item(ItemKind::Audio, 20, NONE, 10, 1),
        item(ItemKind::Audio, 0, NONE, 10, 1),
        item(ItemKind::Audio, 310, NONE, 10, 1),
        item(ItemKind::Light, 0, NONE, 10, 125),
        item(ItemKind::Trash, 0, NONE, 0, 1),
    ]
};

/// Their numbers, from 1. Any higher one is of nothing.
pub const MONSTER_KINDS: i32 = MONSTERS.len() as i32;
pub const ITEM_KINDS: i32 = ITEMS.len() as i32;

/// The files in `lib`, by name.
pub fn files(zones: &[Zone]) -> Vec<(String, Vec<u8>)> {
    let end = "$~\n";
    let mut zone_file = String::new();
    let mut rooms = String::new();
    for (which, zone) in zones.iter().enumerate() {
        let mode = zone.mode + if zone.can_be_swept { 0 } else { 4 };
        let (last, life) = (room(which, 9), zone.lifespan);
        zone_file += &format!("#{which}\nZone {which}~\n{last} {life} {mode}\n");
        for command in &zone.commands {
            zone_file += command;
            zone_file += "\n";
        }
        zone_file += "S\n";
        for one in 0..ROOMS {
            // Each has a door to the next and one back, over all zones in a ring.
            let all = zones.len() as i32 * ROOMS;
            let place = which as i32 * ROOMS + one;
            let to = |step: i32| {
                let to = (place + step).rem_euclid(all);
                room((to / ROOMS) as usize, to % ROOMS)
            };
            rooms += &format!(
                "#{}\nA room~\n~\n0 0 0\nD1\n~\ndoor~\n1 -1 {}\nD3\n~\ndoor~\n1 -1 {}\nS\n",
                room(which, one),
                to(1),
                to(-1),
            );
        }
    }
    let monster = |(which, one): (usize, &(i32, Position, Position, bool))| {
        let (alignment, now, usual, sounds) = *one;
        let (number, now, usual) = (which + 1, now.number(), usual.number());
        let (letter, hit_points, sounds) = if sounds {
            let sounds = format!("Beast {number} growls.\n~\nSomething {number} growls.\n~\n");
            ("L 2", "50", sounds)
        } else {
            ("S", "1d10+40", String::new())
        };
        format!(
            "#{number}\nbeast{number}~\nbeast {number}~\nBeast {number}.\n~\nGrey.\n~\n\
             0 0 {alignment} {letter}\n{level} 20 10 {hit_points} 1d2+0\n10 50\n{now} {usual} 0\n{sounds}",
            level = number * 10,
        )
    };
    let item = |(which, one): (usize, &Item)| {
        format!(
            "#{number}\nthing{number}~\nthing {number}~\nThing {number}.~\nThing {number} rings.~\n\
             {kind} {flags} 1\n{value} 2 5 0\n1 {cost} 0\n{level} 0 0\nA\n18 1\nA\n19 2\n",
            number = which + 1,
            kind = one.kind.number(),
            flags = one.flags.0,
            value = one.value,
            cost = one.cost,
            level = one.level,
        )
    };
    let monsters: String = MONSTERS.iter().enumerate().map(monster).collect();
    let items: String = ITEMS.iter().enumerate().map(item).collect();
    [
        ("tinyworld.zon", zone_file + end),
        ("tinyworld.wld", rooms + end),
        ("tinyworld.mob", monsters + end),
        ("tinyworld.obj", items + end),
        ("tinyworld.shp", end.to_owned()),
        // The server wants one.
        ("mobprogs/mobprog.ini", "1 none".to_owned()),
        ("progs/mobprog.ini", String::new()),
        ("progs/objprog.ini", String::new()),
        ("progs/roomprog.ini", String::new()),
        ("progs/zoneprog.ini", String::new()),
    ]
    .map(|(name, text)| (name.to_owned(), text.into_bytes()))
    .into()
}

/// Writes them to a new directory, and says where `lib` is.
pub fn write(zones: &[Zone]) -> PathBuf {
    let lib = crate::scratch("small-zones").join("lib");
    for (name, bytes) in files(zones) {
        let path = lib.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    // The server opens programs by way of these.
    for kind in ["mob", "obj", "room", "zone"] {
        fs::create_dir_all(lib.join(format!("progs/{kind}progs"))).unwrap();
    }
    lib
}

/// Five zones for `spec/zones_driven.slow`, one for each way of being reset. Each has a kind of
/// monsters of its own, of which there are two at most, and a key that comes once.
pub fn driven() -> Vec<Zone> {
    let zone = |which: usize, mode, can_be_swept| {
        let (number, room) = (which + 1, room(which, 0));
        let key = format!("O 0 1 1 {room}");
        Zone {
            lifespan: 1,
            mode,
            can_be_swept,
            commands: vec![format!("M 0 {number} 2 {room}"), key],
        }
    };
    let all = [(0, true), (1, false), (1, true), (2, false), (0, false)];
    let all = all.into_iter().enumerate();
    all.map(|(which, (mode, swept))| zone(which, mode, swept))
        .collect()
}
