//! The rooms a builder saves and reads again.

use super::{Drawings, Editing, Span, changes, is_a_monster, trust};
use crate::commands::{halves, is_space, scan_number};
use crate::telling::{Act, Telling, To};
use crate::world::code::Sector;
use crate::world::flags::{DoorFlags, RoomFlags, TeleportFlags};
use crate::world::live::CharacterId;
use crate::world::number::{Direction, RoomNumber};
use crate::world::template::{ROOM_TEXT, ReadRoom, River, Room, Teleport, read_rooms};
use crate::world::trust::LORD;

const CANNOT: &str = "Can't write to disk now..try later \n\r";

/// Two signed numbers and, optionally, the first word after them, with its case.
fn request(argument: &[u8]) -> Option<(i64, i64, &[u8])> {
    let (first, rest) = scan_number(argument)?;
    let (last, rest) = scan_number(rest)?;
    let (word, _) = halves(rest);
    Some((first, last, word))
}

pub(super) fn active(tele: &Teleport) -> bool {
    tele.to != RoomNumber::VOID || tele.flags.0 != 0 || tele.time != 0 || tele.count != 0
}

/// A door's closed bit is left to the zone commands. All its other bits stay.
pub(super) fn saved(flags: DoorFlags) -> i16 {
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
    let name = name.to_vec();
    let Some(file) = Leaf::new(&name) else {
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

/// One name within the directory supplied by the server.
#[derive(Clone, Copy, Debug)]
pub struct Leaf<'a>(&'a [u8]);

impl<'a> Leaf<'a> {
    /// Writers may name a file but no folders.
    pub(super) fn new(name: &'a [u8]) -> Option<Self> {
        Self::read(name, |_| None)
    }

    /// Each separator closes a folder. The last part must be a file.
    fn read(name: &'a [u8], mut folder: impl FnMut(Self) -> Option<()>) -> Option<Self> {
        let finish = |part: &'a [u8]| match part {
            [] | [b'.'] | [b'.', b'.'] => None,
            _ => Some(Self(part)),
        };
        let mut start = 0;
        for (end, &byte) in name.iter().enumerate() {
            match byte {
                0 => return None,
                b'/' => {
                    folder(finish(&name[start..end])?)?;
                    start = end + 1;
                }
                _ => {}
            }
        }
        finish(&name[start..])
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.0
    }
}

/// A room file. Only a lord may name a subfolder.
#[derive(Debug)]
pub struct Source<'a> {
    folders: Vec<Leaf<'a>>,
    file: Leaf<'a>,
}

impl<'a> Source<'a> {
    fn new(name: &'a [u8], rank: i32) -> Option<Self> {
        let mut folders = Vec::new();
        let file = Self::read(name, rank, |part| folders.push(part))?;
        Some(Self { folders, file })
    }

    fn read(name: &'a [u8], rank: i32, mut keep: impl FnMut(Leaf<'a>)) -> Option<Leaf<'a>> {
        Leaf::read(name, |folder| {
            if rank < LORD {
                return None;
            }
            keep(folder);
            Some(())
        })
    }

    pub fn parts(&self) -> impl Iterator<Item = Leaf<'a>> {
        self.folders.iter().copied().chain([self.file])
    }
}

pub trait Reading: Editing {
    fn rooms_in(&mut self, source: &Source) -> Option<Vec<u8>>;
}

const LOAD: &str = "Load? Fine!  Load we must, But what?\n\r";

/// `do_rload` asks for two numbers, and otherwise does nothing.
pub fn rload(game: &mut impl Reading, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if is_a_monster(world, who) {
        return;
    }
    if argument.iter().all(|b| *b == b' ') {
        return game.tell(who, LOAD);
    }
    let Some((first, last, name)) = request(argument) else {
        return;
    };
    if first > last || first == -1 || last == -2 {
        return;
    }
    load(game, who, first, last, name, By::Name);
}

/// `load room` accepts a single number too, and defaults to the short description.
pub(in crate::gods) fn from_load(game: &mut impl Reading, who: CharacterId, word: &[u8]) {
    let (first, last, name) = match request(word) {
        Some(three) => three,
        None => {
            let Some((one, _)) = scan_number(word) else {
                return game.tell(who, LOAD);
            };
            (one, one, &b""[..])
        }
    };
    load(game, who, first, last, name, By::Short);
}

enum By {
    Name,
    Short,
}

fn load(
    game: &mut impl Reading,
    who: CharacterId,
    first: i64,
    last: i64,
    given: &[u8],
    default: By,
) {
    let Ok(span) = Span::between(first, last) else {
        game.tell(
            who,
            "I don't know those room #s.  make sure they are all\n\r",
        );
        return game.tell(who, "contiguous.\n\r");
    };
    let world = game.world();
    let name = match (given, default) {
        ([], By::Name) => world.name_of(who).unwrap_or_default(),
        ([], By::Short) => {
            let Some(is) = world.character(who) else {
                return;
            };
            is.about().short_description.as_bytes()
        }
        _ => given,
    };
    let name = name.to_vec();
    let Some(source) = Source::new(&name, trust(world, who)) else {
        let text = [&b"Illegal file name: world/"[..], &name, b"\n"].concat();
        return game.tell(who, text.as_slice());
    };
    let Some(bytes) = game.rooms_in(&source) else {
        return game.tell(who, "You don't appear to have an area...\n\r");
    };
    game.tell(who, "Searching and loading rooms\n\r");
    let range = span.first.number..=span.last.number;
    let Ok(area) = read_rooms(bytes, game.world().zones(), range) else {
        return game.tell(
            who,
            "The room file could not be read. No rooms were changed.\n\r",
        );
    };
    for step in area.steps {
        match step {
            ReadRoom::Message(bytes) => game.tell(who, bytes.as_slice()),
            ReadRoom::Room(room) => {
                let world = game.world();
                let was = world.find_room(room.number());
                if let Some(first) = was.and_then(|id| world.people(id).next()) {
                    // The old call names the first occupant as its other actor.
                    // As with every room act, neither actor hears it.
                    let text = "$n reaches down and scrambles reality.";
                    game.act(&Act::new(text, who).towards(first), To::Room);
                }
                changes::replace(game, *room);
                game.tell(who, if was.is_some() { "-" } else { "+" });
            }
        }
    }
    if area.reached {
        game.tell(who, "\n\rDone.\n\r");
    } else {
        game.tell(
            who,
            "\n\rThe room number(s) that you specified could not all be found.\n\r",
        );
    }
    if area.cut {
        let warning = "A text in that file is too long and was cut off.  Its rest is only in the file:\n\r\
                       rsave would lose it.\n\r";
        game.tell(who, warning);
    }
}

#[cfg(kani)]
mod proofs {
    use super::{DoorFlags, LORD, Leaf, Source, saved};

    #[kani::proof]
    #[kani::should_panic]
    #[kani::unwind(10)]
    fn a_folder_read_on_somebody_elses_authority_is_noticed() {
        let typed = b"a/bc";
        let wrong = Source::new(typed, LORD);
        let own = Source::new(typed, LORD - 1);
        kani::cover!(wrong.is_some(), "a lord");
        assert!(own.is_some() == wrong.is_some());
    }

    #[kani::proof]
    #[kani::unwind(6)]
    fn a_reader_keeps_their_own_authority() {
        let name: [u8; 4] = kani::any();
        let rank: i32 = kani::any();
        // Every offset is possible for each part the reader keeps.
        let at: usize = kani::any();
        let check = |part: Leaf<'_>| {
            let bytes = part.bytes();
            assert!(!bytes.is_empty());
            if let Some(&byte) = bytes.get(at) {
                assert!(byte != b'/' && byte != 0);
            }
            assert!(bytes != b"." && bytes != b"..");
        };
        let read = Source::read(&name, rank, check);
        if let Some(file) = read {
            check(file);
            assert!(rank >= LORD || !name.contains(&b'/'));
        }
        kani::cover!(
            rank == LORD && name == *b"a/bc" && read.is_some(),
            "a folder"
        );
        kani::cover!(
            rank < LORD && name == *b"a/bc" && read.is_none(),
            "not a lord"
        );
        kani::cover!(rank < LORD && name == *b"Plan" && read.is_some(), "a file");
    }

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
