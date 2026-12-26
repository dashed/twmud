//! How a room is shown, and where one can go from it.

use super::{Eyes, items, people};
use crate::channels::log::the_file_has;
use crate::color::{GREEN, NORMAL, RED};
use crate::sight::is_immortal;
use crate::telling::{Line, Telling};
use crate::world::code::Sector;
use crate::world::flags::{DoorFlags, PlayerFlags, RoomFlags};
use crate::world::live::{CharacterId, RoomId};
use crate::world::number::RoomNumber;

const ORANGE: &str = "\x1b[33m";

/// `sector_types`
fn sector_name(sector: Sector) -> &'static str {
    match sector {
        Sector::Inside => "Inside",
        Sector::City => "City",
        Sector::Field => "Field",
        Sector::Forest => "Forest",
        Sector::Hills => "Hills",
        Sector::Mountain => "Mountains",
        Sector::WaterSwim => "Water Swim",
        Sector::WaterNoSwim => "Water NoSwim",
        Sector::Air => "Air",
        Sector::Underwater => "Underwater",
        Sector::Desert => "Desert",
        Sector::Sky => "Sky",
    }
}

/// The room around somebody, and who and what is in it. `asked` is for who typed `look room`.
pub(super) fn show(game: &mut impl Eyes, who: CharacterId, room: RoomId, asked: bool) {
    let Some(is) = game.world().room(room) else {
        return;
    };
    let is = is.clone();
    let has = |flag| game.world().has_chosen(who, flag);
    let (is_brief, lists_exits) = (has(PlayerFlags::BRIEF), has(PlayerFlags::AUTOEXIT));
    let is_god = game.world().rank(who).trust.is_god();
    tell_in(game, who, GREEN, is.name.as_bytes());
    if is_god {
        let text = format!(" [{}] {}", is.number(), names_of(is.flags));
        game.tell(who, text.as_bytes());
        if !asked {
            let sector = is.sector.known().map_or("UNDEFINED", sector_name);
            game.tell(who, "\n\rSector Type: ");
            game.tell(who, sector);
        }
    }
    game.tell(who, "\n\r");
    if asked || !is_brief {
        game.tell(who, is.description.as_bytes());
    }
    if !asked && lists_exits {
        let open = is.exits.iter().filter(|(_, exit)| {
            let exit = exit.as_ref().filter(|exit| exit.to != RoomNumber::NOWHERE);
            exit.is_some_and(|exit| is_god || !exit.flags.has(DoorFlags::CLOSED))
        });
        let names: Vec<_> = open.map(|(direction, _)| direction.name()).collect();
        let (color, text) = match names.is_empty() {
            true => (RED, "Exits: none!\n\r".to_string()),
            false => (ORANGE, format!("Exits: {}.\n\r", names.join(", "))),
        };
        tell_in(game, who, color, text.as_bytes());
    }
    game.follow_trail(who);
    items::list_on_the_floor(game, who, room);
    people::list(game, who, room);
}

fn tell_in(game: &mut impl Eyes, who: CharacterId, color: &str, text: &[u8]) {
    let sees_colors = game.world().sees_colors(who);
    if sees_colors {
        game.tell(who, color);
    }
    game.tell(who, text);
    if sees_colors {
        game.tell(who, NORMAL);
    }
}

/// `sprintbit` with `room_bits`: what is set, each with a space behind it.
fn names_of(flags: RoomFlags) -> String {
    let bits = (0..64).filter(|bit| flags.0 >> bit & 1 != 0);
    let names = bits.map(|bit| {
        let known = RoomFlags::NAMES.iter().find(|(_, flag)| flag.0 == 1 << bit);
        known.map_or("UNDEFINED", |(name, _)| *name)
    });
    let names: String = names.map(|name| format!("{name} ")).collect();
    match names.is_empty() {
        true => "NONE".to_string(),
        false => names,
    }
}

/// Where somebody can go, as far as they see it: `do_exits`.
pub fn exits(game: &mut impl Eyes, who: CharacterId) {
    let world = game.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    let (Some(is), Some(room)) = (world.character(who), room) else {
        return;
    };
    let rank = game.world().rank(who);
    let (is_god, immortal) = (rank.trust.is_god(), is_immortal(is, &rank));
    let here = room.number();
    let (mut lines, mut faulty) = (Vec::new(), 0);
    for (direction, exit) in room.exits.iter() {
        let Some(exit) = exit else {
            continue;
        };
        let side = SIDES[usize::from(direction.number())];
        let Some((id, to)) = world
            .find_room(exit.to)
            .and_then(|id| Some((id, world.room(id)?)))
        else {
            faulty += 1;
            if is_god {
                let line = format!("{side} - swirling chaos of #{}\n\r", exit.to);
                lines.extend_from_slice(line.as_bytes());
            }
            continue;
        };
        let closed = exit.flags.has(DoorFlags::CLOSED);
        if closed && !immortal {
            continue;
        }
        lines.extend_from_slice(format!("{side} - ").as_bytes());
        lines.extend_from_slice(match immortal || game.light(id).shows_people() {
            true => to.name.as_bytes(),
            false => b"Too dark to tell",
        });
        if closed {
            lines.extend_from_slice(b" (closed)");
        }
        if is_god {
            lines.extend_from_slice(format!(" [{}]", exit.to).as_bytes());
        }
        lines.extend_from_slice(b"\n\r");
    }
    for _ in 0..faulty {
        let text = format!("Character is in room {here} with FAULTY exits.");
        the_file_has(game, &text);
    }
    game.tell(who, "Obvious exits:\n\r");
    match lines.is_empty() {
        true => game.tell(who, Line::Colored(b"$CrNone.$CN\n\r")),
        false => game.tell(who, &lines),
    }
}

const SIDES: [&str; 6] = ["North", "East ", "South", "West ", "Up   ", "Down "];
