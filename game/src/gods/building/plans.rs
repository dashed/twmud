//! The commands that put back what is here. `write_zone_file` and `Zwrite`.

use super::{Drawings, Leaf, Span, is_a_monster};
use crate::commands::{halves, scan_number};
use crate::world::code::ItemKind;
use crate::world::flags::DoorFlags;
use crate::world::live::{CharacterId, ItemId, Kind, Place, RoomId, Slot, World};
use crate::world::number::Direction;
use crate::world::template::{RECORD_SIZE, Room};

const MARK: &[u8] = b"   ; ";

/// Leave room for the newline and the terminating zero. No part of a comment can become
/// the next command in the file.
pub(super) fn left(prefix: usize) -> usize {
    (RECORD_SIZE - MARK.len() - 2).saturating_sub(prefix)
}

pub(super) fn door(flags: DoorFlags) -> Option<i64> {
    if flags.has(DoorFlags::LOCKED) {
        Some(2)
    } else if flags.has(DoorFlags::CLOSED) {
        Some(1)
    } else {
        (flags.0 != 0).then_some(0)
    }
}

#[derive(Default)]
struct Plan(Vec<u8>);

impl Plan {
    fn line(&mut self, letter: char, after: bool, [a, b, c]: [i64; 3], text: &[u8]) {
        let line = format!("{letter} {} {a} {b} {c}", u8::from(after));
        self.0.extend_from_slice(line.as_bytes());
        if !text.is_empty() {
            self.0.extend_from_slice(MARK);
            let comment = text.iter().take(left(line.len()));
            self.0
                .extend(comment.copied().take_while(|b| !matches!(b, b'\r' | b'\n')));
        }
        self.0.push(b'\n');
    }

    /// The container comes first, then each thing in it, with its own contents.
    fn item(&mut self, world: &World, id: ItemId, letter: char, last: i64) {
        let mut pending = vec![(id, letter, last)];
        while let Some((id, letter, last)) = pending.pop() {
            let Some(item) = world.item(id) else { continue };
            let Some(count) = world.item_count(item.number()) else {
                continue;
            };
            let number = i64::from(item.number().0);
            let args = [number, i64::from(count.all()), last];
            self.line(
                letter,
                letter != 'O',
                args,
                item.short_description.as_bytes(),
            );
            if item.kind.known() == Some(ItemKind::Container) {
                let first = pending.len();
                let contents = world.items_in(Place::Inside(id));
                pending.extend(contents.map(|one| (one, 'P', number)));
                pending[first..].reverse();
            }
        }
    }

    fn room(&mut self, world: &World, here: RoomId, room: &Room) {
        let at = room.number().0;
        for who in world.people(here) {
            let Some(is) = world.character(who) else {
                continue;
            };
            let Kind::Monster(number) = is.kind() else {
                continue;
            };
            let Some(count) = world.monster_count(number) else {
                continue;
            };
            let args = [i64::from(number.0), i64::from(count.all()), at];
            self.line('M', false, args, is.about().short_description.as_bytes());
            for slot in Slot::ALL {
                if let Some(item) = world.worn(who, slot) {
                    self.item(world, item, 'E', slot.number() as i64);
                }
            }
            for item in world.items_in(Place::Carried(who)) {
                self.item(world, item, 'G', 0);
            }
        }
        for item in world.items_in(Place::Room(here)) {
            self.item(world, item, 'O', at);
        }
        for way in Direction::ALL {
            if let Some(exit) = &room.exits[way]
                && let Some(state) = door(exit.flags)
            {
                let args = [at, i64::from(way.number()), state];
                self.line('D', false, args, room.name.as_bytes());
            }
        }
    }
}

/// The two separators of `%ld%c%ld%c%s` can each be any one byte.
fn read(argument: &[u8]) -> Option<(Span, &[u8])> {
    let (first, rest) = scan_number(argument)?;
    let (last, rest) = scan_number(rest.get(1..)?)?;
    let (name, _) = halves(rest.get(1..).unwrap_or_default());
    Some((Span::between(first, last).ok()?, name))
}

/// `instazone FIRST LAST [NAME]`. This has no success message.
pub fn instazone(game: &mut impl Drawings, who: CharacterId, argument: &[u8]) {
    const FAILED: &str = "Couldn't make file.. try again later\n\r";
    let world = game.world();
    if is_a_monster(world, who) {
        return;
    }
    let Some((range, named)) = read(argument) else {
        return game.tell(who, "Instazone <start_room> <end_room>\n\r");
    };
    let name = match (named, world.character(who)) {
        ([], Some(is)) => is.about().short_description.as_bytes(),
        _ => named,
    };
    if name.contains(&b'/') {
        return game.tell(who, "Sorry, the file name can not have a '/' in it.\n\r");
    }
    // MAX_INPUT_LENGTH applies to the base name, before adding the extension.
    if name.is_empty() || name.len() >= 1024 {
        return game.tell(who, FAILED);
    }
    let name = [name, b".zon"].concat();
    let Some(file) = Leaf::new(&name) else {
        return game.tell(who, FAILED);
    };
    let mut plan = Plan::default();
    for (id, room) in world.rooms() {
        if range.includes(room.number()) {
            plan.room(world, id, room);
        }
    }
    if !game.writes_zone(&file, &plan.0) {
        game.tell(who, FAILED);
    }
}

#[cfg(kani)]
mod proofs {
    use super::{DoorFlags, MARK, RECORD_SIZE, door, left};

    #[kani::proof]
    #[kani::should_panic]
    fn one_extra_byte_in_a_comment_is_noticed() {
        let n: usize = kani::any_where(|n: &usize| *n <= 66);
        let wrong = left(n) + 1;
        kani::cover!(n == 12, "one command");
        assert!(n + MARK.len() + wrong + 2 <= RECORD_SIZE);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_lock_hidden_by_a_closed_door_is_noticed() {
        let flags = DoorFlags(DoorFlags::CLOSED.0 | DoorFlags::LOCKED.0);
        let wrong = door(DoorFlags(flags.0 & !DoorFlags::LOCKED.0));
        kani::cover!(wrong == Some(1), "only closed");
        assert!(door(flags) == wrong);
    }

    #[kani::proof]
    fn each_comment_stays_with_its_record() {
        let length: usize = kani::any();
        let wanted: usize = kani::any();
        // One letter, a flag, four spaces, and three signed decimal numbers.
        kani::assume(length <= 6 + 3 * 20);
        let kept = wanted.min(left(length));
        let size = length + MARK.len() + kept + 2;
        assert!(size <= RECORD_SIZE && (kept == wanted || size == RECORD_SIZE));
        kani::cover!(size == RECORD_SIZE && kept < wanted, "a long comment");
    }

    #[kani::proof]
    fn all_flagged_exits_are_written_and_the_lock_comes_first() {
        let flags = DoorFlags(kani::any());
        let state = door(flags);
        assert!(state.is_none() == (flags.0 == 0));
        assert!(matches!(state, None | Some(0..=2)));
        assert!((state == Some(2)) == flags.has(DoorFlags::LOCKED));
        if !flags.has(DoorFlags::LOCKED) {
            assert!((state == Some(1)) == flags.has(DoorFlags::CLOSED));
        }
        kani::cover!(
            state == Some(0) && !flags.has(DoorFlags::ISDOOR),
            "a flag alone"
        );
        kani::cover!(
            state == Some(2) && !flags.has(DoorFlags::CLOSED),
            "only locked"
        );
    }
}
