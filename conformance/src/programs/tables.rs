//! What `drive/programs.c` says of the shipped files, and scripts made of what it says of a file
//! that a history brings.

use std::collections::BTreeMap;

use game::world::template::{self, Place};
use game::world::text::Text;

use super::play::{Owner, from_hex};

pub struct Tables {
    pub rooms: BTreeMap<i64, Room>,
    /// The number of each kind of monster and the words that mean it, by its place in the server's
    /// table.
    pub monsters: Vec<(i64, Vec<u8>)>,
    /// The same of each kind of item.
    pub items: Vec<(i64, Vec<u8>)>,
    /// The last room of each zone, and its name.
    pub zones: Vec<(i64, Vec<u8>)>,
}

pub struct Room {
    pub zone: u16,
    pub flags: i64,
    pub name: Vec<u8>,
    pub exits: BTreeMap<usize, i64>,
}

impl Tables {
    pub fn read(lines: &[String]) -> Tables {
        let mut tables = Tables {
            rooms: BTreeMap::new(),
            monsters: Vec::new(),
            items: Vec::new(),
            zones: Vec::new(),
        };
        for line in lines {
            let words: Vec<&str> = line.split('\t').collect();
            match words[..] {
                ["room", number, zone, flags, name, exits] => {
                    let exits = exits.split_terminator(',').map(|exit| {
                        let (direction, to) = exit.split_once(':').unwrap();
                        (direction.parse().unwrap(), to.parse().unwrap())
                    });
                    let room = Room {
                        zone: zone.parse().unwrap(),
                        flags: flags.parse().unwrap(),
                        name: from_hex(name),
                        exits: exits.collect(),
                    };
                    tables.rooms.insert(number.parse().unwrap(), room);
                }
                ["mob", _, number, names] => {
                    tables
                        .monsters
                        .push((number.parse().unwrap(), from_hex(names)));
                }
                ["object", _, number, names] => {
                    tables
                        .items
                        .push((number.parse().unwrap(), from_hex(names)));
                }
                ["zone", _, top, name] => {
                    tables.zones.push((top.parse().unwrap(), from_hex(name)));
                }
                ["room" | "mob" | "object" | "zone", ..] => panic!("{line:?}?"),
                _ => {}
            }
        }
        tables
    }
}

pub fn somewhere() -> Place {
    Place {
        file: "a history".into(),
        line: 0,
        record: None,
    }
}

/// The scripts in lines of the driver, one for each owner that is in them. Only their texts
/// count here: where a line stands in its file is compared elsewhere.
pub fn scripts(lines: &[String]) -> Vec<(Owner, i64, template::Script)> {
    let mut all: Vec<(Owner, i64, template::Script)> = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split('\t').collect();
        let (owner, number) = match words[..] {
            ["program" | "constant", owner, number, ..] => {
                (Owner::named(owner), number.parse().unwrap())
            }
            _ => continue,
        };
        if all
            .last()
            .is_none_or(|(last, n, _)| (*last, *n) != (owner, number))
        {
            all.push((owner, number, template::Script::default()));
        }
        let script = &mut all.last_mut().unwrap().2;
        let text = |hex: &str| Text::from(from_hex(hex));
        match words[..] {
            ["program", _, _, name, head, code] => script.functions.push(template::Function {
                name: Text::from(name.as_bytes().to_vec()),
                parameters: text(head),
                code: text(code),
                at: somewhere(),
                code_line: 1,
            }),
            ["constant", _, _, name, value] => script.constants.push(template::Constant {
                name: Text::from(name.as_bytes().to_vec()),
                expression: Text::from(value.as_bytes().to_vec()),
                at: somewhere(),
            }),
            _ => panic!("{line}?"),
        }
    }
    all
}
