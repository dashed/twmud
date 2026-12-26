//! What a god sees with `show`: `do_show` in act.wizard.c.

use std::ops::RangeInclusive;

use crate::commands::{auto_number, begins, first_that_counts, long_number, whole};
use crate::find::is_named;
use crate::telling::padded;
use crate::world::flags::{RoomFlags, Worded};
use crate::world::live::{Count, World};
use crate::world::template::{Room, index_name};
use crate::world::trust::{DEMIGOD, LESSER_GOD, Trust};
use crate::zones::Zones;

/// A text for the pager, or a refusal sent straight to the player. There is no further check of trust
/// for `mobiles` once the player may use the command.
pub fn show(
    world: &World,
    zones: &Zones,
    trust: Trust,
    argument: &[u8],
) -> Result<Vec<u8>, &'static str> {
    let (what, rest) = first_that_counts(argument);
    let which = whole(rest);
    if begins(&what, "zones") {
        if trust < DEMIGOD {
            return Err("You cannot show zones.\n\r");
        }
        return Ok(all_zones(world, zones));
    }
    // top_of_objt and top_of_mobt are the last positions, hence zero for a table of one.
    if begins(&what, "objects") && world.item_kinds().len() > 1 {
        if trust < LESSER_GOD {
            return Err("You cannot show objects (yet).\n\r");
        }
        let items = world
            .item_index()
            .map(|(kind, count)| (kind.number.0, kind.name.as_bytes(), count));
        return Ok(kinds(world, which, items));
    }
    if begins(&what, "mobiles") && world.monster_kinds().len() > 1 {
        let monsters = world
            .monster_index()
            .map(|(kind, count)| (kind.number.0, kind.name.as_bytes(), count));
        return Ok(kinds(world, which, monsters));
    }
    if begins(&what, "rooms") {
        if trust < LESSER_GOD {
            return Err("You cannot show rooms (yet).\n\r");
        }
        return Ok(rooms(world, which));
    }
    Ok(b"Usage:\n\r  show zones\n\r  show (objects|mobiles) (zone#|name)\n\r  show rooms (zone#|death|nomagic)\n\r".to_vec())
}

fn all_zones(world: &World, zones: &Zones) -> Vec<u8> {
    let mut text =
        b"# Zone   name                   lifespan age     rooms     reset    swapped\n\r".to_vec();
    let mut bottom = 0;
    for (zone, (number, state)) in world.zones().iter().zip(zones.show(world)) {
        let mode = match zone.reset_mode {
            0 => "never",
            1 => "ifempty",
            2 => "always",
            _ => "!unknown!",
        };
        let swapped = if state.is_asleep { "swapped" } else { "" };
        let (life, age, top) = (zone.lifespan, state.age.unwrap_or(-1), zone.last_room.0);
        text.extend(format!("{:4} ", number.0).bytes());
        padded(&mut text, zone.name.as_bytes(), 27);
        text.extend(
            format!(" {life:4}m {age:4}m {bottom:6}-{top:<6} {mode:<8} {swapped}\n\r").bytes(),
        );
        bottom = top.saturating_add(1);
    }
    text
}

/// The places in the zone table count, whatever number the file gives the zone.
fn bounds(world: &World, zone: i32) -> Option<RangeInclusive<i64>> {
    let place = usize::try_from(zone).ok()?;
    let top = world.zones().get(place)?.last_room.0;
    let bottom = place.checked_sub(1).map_or(0, |before| {
        world.zones()[before].last_room.0.saturating_add(1)
    });
    Some(bottom..=top)
}

fn kinds<'a>(
    world: &World,
    which: &[u8],
    index: impl Iterator<Item = (i32, &'a [u8], &'a Count)>,
) -> Vec<u8> {
    let range = match auto_number(which) {
        Some(zone) => match bounds(world, zone) {
            Some(range) => Some(range),
            None => return b"That is not a valid zone_number\n\r".to_vec(),
        },
        None => None,
    };
    let mut text = b"VNUM  rnum count limit names\n\r".to_vec();
    for (place, (number, name, count)) in index.enumerate() {
        let name = index_name(number, name);
        let include = match &range {
            Some(range) => range.contains(&i64::from(number)),
            None => is_named(which, name),
        };
        if include {
            let (all, limit) = (count.all(), count.limit);
            text.extend(format!("{number:5} {place:4} {all:4}  {limit:4}  ").bytes());
            text.extend(name);
            text.extend(b"\n\r");
        }
    }
    text
}

fn rooms(world: &World, which: &[u8]) -> Vec<u8> {
    let mut text = b"VNUM  rnum type         name [BITS]\n\r".to_vec();
    let by_flag = if begins(which, "death") {
        Some(RoomFlags::DEATH)
    } else if begins(which, "nomagic") {
        Some(RoomFlags::NO_MAGIC)
    } else {
        None
    };
    let all = world.rooms().map(|(_, room)| room);
    if let Some(flag) = by_flag {
        for room in all.filter(|room| room.flags.has(flag)) {
            print_room(&mut text, room);
        }
    } else if let Some(range) = auto_number(which).and_then(|zone| bounds(world, zone)) {
        let mut in_zone = all
            .filter(|room| range.contains(&room.number().0))
            .peekable();
        while let Some(room) = in_zone.next() {
            if !blank(room) {
                print_room(&mut text, room);
                continue;
            }
            let first = room.number().0;
            let mut last = first;
            while let Some(next) =
                in_zone.next_if(|next| last.checked_add(1) == Some(next.number().0) && blank(next))
            {
                last = next.number().0;
            }
            text.extend(format!("rooms {first}-{last} are blank\n\r").bytes());
        }
    } else {
        text.extend(b"I need a zone number with this command\n\r");
    }
    text
}

/// A room that begins with its own decimal number is blank for `show_room_zone`.
fn blank(room: &Room) -> bool {
    long_number(room.name.as_bytes()) == Some(room.number().0)
}

fn print_room(text: &mut Vec<u8>, room: &Room) {
    let (number, sector) = (room.number().0, room.sector.name());
    text.extend(format!("{number:5} {number:4} {sector:<12} ").bytes());
    text.extend(if room.name.is_empty() {
        b"Empty"
    } else {
        room.name.as_bytes()
    });
    text.extend(format!(" [{}]\n\r", room.flags.names()).bytes());
}
