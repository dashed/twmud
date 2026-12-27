//! The rooms a builder saves and reads again.

use super::{Drawings, Leaf, Span, is_a_monster};
use crate::commands::{halves, is_space, scan_number};
use crate::world::code::Sector;
use crate::world::flags::{DoorFlags, RoomFlags, TeleportFlags};
use crate::world::live::CharacterId;
use crate::world::number::{Direction, RoomNumber};
use crate::world::template::{ROOM_TEXT, River, Room, Teleport};

const CANNOT: &str = "Can't write to disk now..try later \n\r";

/// Two signed numbers and, optionally, the first word after them, with its case.
fn request(argument: &[u8]) -> Option<(i64, i64, &[u8])> {
    let (first, rest) = scan_number(argument)?;
    let (last, rest) = scan_number(rest)?;
    let (word, _) = halves(rest);
    Some((first, last, word))
}

fn active(tele: &Teleport) -> bool {
    tele.to != RoomNumber::VOID || tele.flags.0 != 0 || tele.time != 0 || tele.count != 0
}

/// A door's closed bit is left to the zone commands. All its other bits stay.
fn saved(flags: DoorFlags) -> i16 {
    flags.0 & !DoorFlags::CLOSED.0
}

#[derive(Default)]
struct Area(Vec<u8>);

impl Area {
    /// `fread_string` adds a carriage return to each continued line. An earlier
    /// terminator or an overlong text would lose part of the room on reading.
    fn text(&mut self, text: &[u8]) -> Option<()> {
        let mut size = 0;
        let mut tilde = false;
        for &byte in text {
            match byte {
                b'\r' => continue,
                b'\n' if tilde => return None,
                b'\n' => {
                    size += 2;
                    tilde = false;
                }
                _ => {
                    if !is_space(byte) {
                        tilde = byte == b'~';
                    }
                    size += 1;
                }
            }
            if size > ROOM_TEXT {
                return None;
            }
            self.0.push(byte);
        }
        self.0.extend_from_slice(b"~\n");
        Some(())
    }

    fn numbers(&mut self, room: &Room) {
        let mut line = format!("{} {} ", room.zone, room.flags.0);
        if let Some(tele) = room.teleport.filter(active) {
            line += &format!("-1 {} {} {} ", tele.time, tele.to, tele.flags.0);
            if tele.flags.has(TeleportFlags::COUNT) {
                line += &format!("{} ", tele.count);
            }
        }
        line += &room.sector.number().to_string();
        if matches!(
            room.sector.known(),
            Some(Sector::WaterNoSwim | Sector::Underwater)
        ) {
            let river = room.river.unwrap_or(River {
                speed: 0,
                direction: 0,
            });
            line += &format!(" {} {}", river.speed, river.direction);
        }
        if room.flags.has(RoomFlags::TUNNEL) {
            line += &format!(" {} ", room.most_monsters.unwrap_or(0));
        }
        self.0.extend_from_slice(line.as_bytes());
        self.0.push(b'\n');
    }

    fn room(&mut self, room: &Room) -> Option<()> {
        self.0
            .extend_from_slice(format!("#{}\n", room.number()).as_bytes());
        self.text(room.name.as_bytes())?;
        self.text(room.description.as_bytes())?;
        self.numbers(room);
        for way in Direction::ALL {
            if let Some(exit) = &room.exits[way] {
                self.0
                    .extend_from_slice(format!("D{}\n", way.number()).as_bytes());
                self.text(exit.description.as_bytes())?;
                self.text(exit.keyword.as_bytes())?;
                let line = format!("{} {} {}\n", saved(exit.flags), exit.key, exit.to);
                self.0.extend_from_slice(line.as_bytes());
            }
        }
        // The last one in the file is the first one a player finds.
        for extra in room.extras.iter().rev() {
            self.0.extend_from_slice(b"E\n");
            self.text(extra.keywords.as_bytes())?;
            self.text(extra.description.as_bytes())?;
        }
        self.0.extend_from_slice(b"S\n");
        Some(())
    }
}

/// `do_rsave` and `RoomSave`. Check the range and the text before writing any file.
pub fn rsave(game: &mut impl Drawings, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if is_a_monster(world, who) {
        return;
    }
    if argument.iter().all(|b| *b == b' ') {
        return game.tell(who, "Save? Fine!  Save we must, But what?\n\r");
    }
    let Some((first, last, named)) = request(argument) else {
        return;
    };
    let name = match named.is_empty() {
        true => world.name_of(who).unwrap_or_default(),
        false => named,
    };
    if name.contains(&b'/') {
        return game.tell(who, "Sorry, the file name can not have a '/' in it.\n\r");
    }
    if first > last || first == -1 || last == -2 {
        return;
    }
    let Ok(span) = Span::between(first, last) else {
        game.tell(
            who,
            "I don't know those room #s.  make sure they are all\n\r",
        );
        return game.tell(who, "contiguous.\n\r");
    };
    let Some(file) = Leaf::new(name) else {
        return game.tell(who, CANNOT);
    };
    let mut area = Area::default();
    let complete = world
        .rooms()
        .all(|(_, room)| !span.includes(room.number()) || area.room(room).is_some());
    if !complete || !game.writes_rooms(&file, &area.0) {
        return game.tell(who, CANNOT);
    }
    game.tell(who, "Saving\n");
    game.tell(who, "\n\rDone\n\r");
}

#[cfg(kani)]
mod proofs {
    use super::{DoorFlags, saved};

    #[kani::proof]
    #[kani::should_panic]
    fn losing_the_lock_with_the_closed_bit_is_noticed() {
        let flags = DoorFlags(kani::any());
        let wrong = DoorFlags(flags.0 & !DoorFlags::LOCKED.0);
        kani::cover!(flags.has(DoorFlags::LOCKED), "locked");
        assert!(saved(flags) == saved(wrong));
    }

    #[kani::proof]
    fn doors_keep_every_bit_but_closed() {
        let flags = DoorFlags(kani::any());
        let kept = DoorFlags(saved(flags));
        assert!(!kept.has(DoorFlags::CLOSED));
        assert!((kept.0 ^ flags.0) == (flags.0 & DoorFlags::CLOSED.0));
        assert!(saved(kept) == kept.0);
        kani::cover!(
            flags.has(DoorFlags::CLOSED) && kept.has(DoorFlags::LOCKED),
            "locked"
        );
    }
}
