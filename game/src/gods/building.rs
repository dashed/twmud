//! The rooms and zones that a god builds.

use std::ops::RangeInclusive;

use super::places::is_a_monster;
use super::whom::trust;
use crate::commands::{first_that_counts, long_number, only_a_number, scan_number, whole};
use crate::telling::{Stage, Telling, padded};
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::{Direction, RoomNumber, ZoneNumber};
use crate::world::template::LAST_ROOM;

mod changes;
mod edit;
mod plans;
mod rooms;
pub use crate::session::rooms::{Replaced, RoomText};
pub(in crate::gods) use changes::remove;
pub use changes::{Editing, edit, flags_of_room, leads_to, name_room, replace_exit};
pub use plans::instazone;
pub(super) use rooms::from_load;
pub use rooms::{Leaf, Reading, Source, rload, rsave};

/// A file is in place only after all of it was written and the folder flushed.
pub trait Drawings: Telling {
    #[must_use]
    fn writes_zone(&mut self, file: &Leaf, bytes: &[u8]) -> bool;
    #[must_use]
    fn writes_rooms(&mut self, file: &Leaf, bytes: &[u8]) -> bool;
}

/// A number where a room can be made. Both `goto` and `create` go through this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Site {
    number: RoomNumber,
}

impl Site {
    pub(super) fn new(number: i64) -> Option<Site> {
        (0..=LAST_ROOM.0).contains(&number).then_some(Site {
            number: RoomNumber(number),
        })
    }
}

/// `CREATE_MAX_ROOMS`, enough for the largest zone.
const MOST: i64 = 13_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refused {
    Usage,
    Outside,
    TooMany,
}

#[derive(Clone, Copy, Debug)]
struct Span {
    first: Site,
    last: Site,
}

impl Span {
    fn between(first: i64, last: i64) -> Result<Span, Refused> {
        if first > last {
            return Err(Refused::Usage);
        }
        let first = Site::new(first).ok_or(Refused::Outside)?;
        let last = Site::new(last).ok_or(Refused::Outside)?;
        Ok(Span { first, last })
    }

    fn includes(self, number: RoomNumber) -> bool {
        (self.first.number..=self.last.number).contains(&number)
    }
}

/// Only a limited span may create new rooms.
#[derive(Clone, Copy, Debug)]
struct Sites(Span);

impl Sites {
    fn between(first: i64, last: i64) -> Result<Sites, Refused> {
        let span = Span::between(first, last)?;
        if last - first >= MOST {
            return Err(Refused::TooMany);
        }
        Ok(Sites(span))
    }

    fn each(self) -> impl Iterator<Item = Site> {
        (self.0.first.number.0..=self.0.last.number.0).map(|n| Site {
            number: RoomNumber(n),
        })
    }
}

fn wanted(argument: &[u8]) -> Result<Sites, Refused> {
    let (first, rest) = scan_number(argument).ok_or(Refused::Usage)?;
    let last = long_number(rest).ok_or(Refused::Usage)?;
    Sites::between(first, last)
}

/// `create FIRST LAST`. Check the whole range before making the first room.
pub fn create(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    if is_a_monster(game.world(), who) || trust(game.world(), who) == 0 {
        return;
    }
    let sites = match wanted(argument) {
        Ok(sites) => sites,
        Err(Refused::Usage) => return game.tell(who, " create <start> <end>\n\r"),
        Err(Refused::Outside) => {
            let text = format!("Room numbers go from 0 to {LAST_ROOM}.\n\r");
            return game.tell(who, &text);
        }
        Err(Refused::TooMany) => {
            let text = format!("You can create at most {MOST} rooms at a time.\n\r");
            return game.tell(who, &text);
        }
    };
    game.tell(who, "You form much order out of Chaos\n\r");
    for site in sites.each() {
        site.create(game.world_mut());
    }
}

/// The number of the zone in the list. Its label in the file plays no part.
fn last_zone(world: &World) -> Option<ZoneNumber> {
    let index = world.zones().len().checked_sub(1)?;
    u16::try_from(index).ok().map(ZoneNumber)
}

fn zone(last: ZoneNumber, number: i64) -> Option<ZoneNumber> {
    let n = u16::try_from(number).ok()?;
    (n <= last.0).then_some(ZoneNumber(n))
}

/// One zone, all of them in order, or no such number.
fn resets(last: ZoneNumber, typed: i64) -> Option<RangeInclusive<u16>> {
    if typed == -1 {
        return Some(0..=last.0);
    }
    let one = zone(last, typed)?;
    Some(one.0..=one.0)
}

fn to_reset(world: &World, who: CharacterId, argument: &[u8]) -> Option<RangeInclusive<u16>> {
    let last = last_zone(world)?;
    let number = if whole(argument).is_empty() {
        let room = world.room(world.room_of(who)?)?;
        i64::from(room.zone.0)
    } else {
        long_number(argument)?
    };
    resets(last, number)
}

/// Whoever brings each zone to the end of its work, including what the rest of the game hears.
pub trait Zoning: Telling {
    fn reset_zone(&mut self, zone: ZoneNumber);
    /// False if the zone cannot be cleared now, even for this god.
    fn sweep_zone(&mut self, zone: ZoneNumber) -> bool;
}

/// `do_zreset`. With no number the god means the room they are in.
pub fn zreset(game: &mut impl Zoning, who: CharacterId, argument: &[u8]) {
    let Some(zones) = to_reset(game.world(), who, argument) else {
        return game.tell(who, "That's not a real zone.\n\r");
    };
    for n in zones {
        game.reset_zone(ZoneNumber(n));
    }
    game.tell(who, "The zone is now loaded and reset.\n\r");
}

/// `do_swapzone`. `is_number` allows a dot. The number before it counts.
pub fn swapzone(game: &mut impl Zoning, who: CharacterId, argument: &[u8]) {
    let (word, _) = first_that_counts(argument);
    let read = only_a_number(&word).and_then(|_| long_number(&word));
    let Some(number) = read else {
        return game.tell(who, "Systax: swap [zone_num]\n\r");
    };
    let Some(which) = last_zone(game.world()).and_then(|last| zone(last, number)) else {
        return game.tell(who, "Zone nubmer out of range\n\r");
    };
    if !game.sweep_zone(which) {
        let why = "For one reason or another, I cannot swap that zone right now.\n\r";
        game.tell(who, why);
    }
}

/// A zone begins after the last room of the previous one, or at zero.
fn room_numbers(before: Option<RoomNumber>, last: RoomNumber) -> RangeInclusive<i64> {
    let bottom = before.map_or(0, |room| room.0.saturating_add(1));
    bottom..=last.0
}

/// Show also uses these numbers for things and monsters, which may have other limits.
pub(super) fn bounds(world: &World, zone: i32) -> Option<RangeInclusive<i64>> {
    let place = usize::try_from(zone).ok()?;
    let top = world.zones().get(place)?.last_room;
    let before = world.zones()[..place].last().map(|one| one.last_room);
    Some(room_numbers(before, top))
}

fn includes(before: Option<RoomNumber>, last: RoomNumber, number: RoomNumber) -> bool {
    (RoomNumber::VOID..=LAST_ROOM).contains(&number)
        && room_numbers(before, last).contains(&number.0)
}

/// One way into a different zone. Even a hidden or closed door counts.
fn way_out(world: &World, from: RoomId, way: Direction, here: ZoneNumber) -> Option<Vec<u8>> {
    let room = world.room(from)?;
    let to = room.exits[way].as_ref()?.to;
    let there = world.room(world.find_room(to)?)?.zone;
    if here == there {
        return None;
    }
    let name = world.zones().get(usize::from(there.0))?.name.as_bytes();
    let mut line = format!("{:15} {:15} ", room.number().0, to.0).into_bytes();
    padded(&mut line, &name[..name.len().min(26)], 26);
    line.extend(b"\n\r");
    Some(line)
}

/// `zexit NUMBER` in act.wizard.c, in room order and then direction order.
pub fn zexit(game: &mut impl Telling, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let which = long_number(argument);
    let Some(here) = which.and_then(|n| zone(last_zone(world)?, n)) else {
        return game.tell(who, "That is not a valid zone number\n\r");
    };
    let index = usize::from(here.0);
    let last = world.zones()[index].last_room;
    let before = world.zones()[..index].last().map(|one| one.last_room);
    let rooms = world
        .rooms()
        .filter(|(_, room)| includes(before, last, room.number()));
    let rooms: Vec<_> = rooms.map(|(id, _)| id).collect();
    game.tell(
        who,
        "          From  |         To    | Zone Connected To\n\r",
    );
    for from in rooms {
        for way in Direction::ALL {
            if let Some(line) = way_out(game.world(), from, way, here) {
                game.tell(who, &line);
            }
        }
    }
}

/// The three selections after the commands have read their numbers.
#[cfg(kani)]
pub mod asked {
    use super::{Refused, RoomNumber, Sites, ZoneNumber, includes, resets};
    use std::ops::RangeInclusive;

    use crate::world::flags::DoorFlags;

    pub fn clock(time: i64, target: i64, mask: i64, count: Option<i64>) -> i32 {
        super::edit::clock(time, target, mask, count)
    }

    pub fn area(first: i64, last: i64) -> bool {
        super::Span::between(first, last).is_ok()
    }

    pub fn comment(prefix: usize) -> usize {
        super::plans::left(prefix)
    }

    pub fn planned(flags: i16) -> i64 {
        super::plans::door(DoorFlags(flags)).unwrap_or(-1)
    }

    pub fn written(flags: i16) -> i16 {
        super::rooms::saved(DoorFlags(flags))
    }

    pub fn exit(before: Option<i64>, last: i64, here: i64) -> bool {
        includes(before.map(RoomNumber), RoomNumber(last), RoomNumber(here))
    }

    pub fn range(first: i64, last: i64) -> i32 {
        match Sites::between(first, last) {
            Ok(_) => 0,
            Err(Refused::Usage) => 1,
            Err(Refused::Outside) => 2,
            Err(Refused::TooMany) => 3,
        }
    }

    pub fn resets_of(last: u16, number: i64) -> Option<RangeInclusive<u16>> {
        resets(ZoneNumber(last), number)
    }
}

#[cfg(kani)]
mod proofs {
    use super::{LAST_ROOM, MOST, Refused, RoomNumber, Sites, ZoneNumber, includes, resets};

    #[kani::proof]
    #[kani::should_panic]
    fn narrowing_a_positive_number_to_all_is_noticed() {
        let typed = i64::from(u32::MAX);
        let last = ZoneNumber(kani::any());
        let narrowed = i64::from(typed as i32);
        let right = resets(last, typed);
        let wrong = resets(last, narrowed);
        kani::cover!(right.is_none() && wrong.is_some(), "all instead of none");
        assert!(right.is_some() == wrong.is_some());
    }

    #[kani::proof]
    fn only_a_minus_one_asks_for_every_zone() {
        let last = ZoneNumber(kani::any());
        let typed: i64 = kani::any();
        let any: u16 = kani::any();
        let wanted = resets(last, typed);
        let one = (0..=i64::from(last.0)).contains(&typed);
        let all = typed == -1;
        assert!(wanted.is_some() == (one || all));
        let includes = wanted.is_some_and(|range| range.contains(&any));
        assert!(includes == (any <= last.0 && (all || i64::from(any) == typed)));
        kani::cover!(
            last.0 > 0 && one && any == last.0 && includes,
            "the last zone"
        );
        kani::cover!(
            last.0 > 0 && all && any == 0 && includes,
            "all begin with zero"
        );
        kani::cover!(
            typed == 4_294_967_295 && !includes,
            "no short cut to all zones"
        );
    }

    #[kani::proof]
    #[kani::should_panic]
    fn using_only_the_low_half_makes_a_different_room() {
        let typed = (1_i64 << 32) + 1;
        let narrowed = i64::from(typed as i32);
        let full = Sites::between(typed, typed);
        let changed = Sites::between(narrowed, narrowed);
        kani::cover!(
            full.is_err() && changed.is_ok(),
            "an entirely different room"
        );
        assert!(full.is_ok() == changed.is_ok());
    }

    #[kani::proof]
    fn only_a_whole_range_of_possible_sites_can_begin() {
        let first: i64 = kani::any();
        let last: i64 = kani::any();
        let count = i128::from(last) - i128::from(first) + 1;
        let wanted = Sites::between(first, last);
        let fits = 0 <= first && last <= LAST_ROOM.0 && (1..=i128::from(MOST)).contains(&count);
        assert!(fits == wanted.is_ok());
        match wanted {
            Ok(sites) => assert!(sites.0.first.number.0 == first && sites.0.last.number.0 == last),
            Err(Refused::Usage) => assert!(last < first),
            Err(Refused::Outside) => assert!(first < 0 || last > LAST_ROOM.0),
            Err(Refused::TooMany) => assert!(count > i128::from(MOST)),
        }
        kani::cover!(fits && count == i128::from(MOST), "exactly the most");
        kani::cover!(fits && first == LAST_ROOM.0, "the last room alone");
        kani::cover!(
            first >= 0 && last <= LAST_ROOM.0 && count == i128::from(MOST) + 1,
            "one too many"
        );
        kani::cover!(first == i64::MIN && last == i64::MAX, "both ends outside");
        kani::cover!(last < first, "out of order");
    }

    #[kani::proof]
    fn neighbouring_zones_share_no_room_and_leave_no_gap() {
        let middle = RoomNumber(kani::any());
        let last = RoomNumber(kani::any());
        let room = RoomNumber(kani::any());
        let first = includes(None, middle, room);
        let second = includes(Some(middle), last, room);
        let possible = (RoomNumber::VOID..=LAST_ROOM).contains(&room);
        assert!(!(first && second));
        assert!((first || second) == (possible && room <= middle.max(last)));
        if possible && room == middle {
            assert!(first);
        }
        if possible && room == last && middle < last {
            assert!(second);
        }
        kani::cover!(room == RoomNumber::VOID && first, "the first room of all");
        kani::cover!(room == last && second, "the last room of the second zone");
        kani::cover!(room == LAST_ROOM && second, "the last possible room");
        kani::cover!(middle.0 == i64::MAX && first, "a boundary beyond the world");
        kani::cover!(middle > last && !second, "a zone with no rooms");
    }

    #[kani::proof]
    #[kani::should_panic]
    fn stopping_before_the_last_room_loses_its_exits() {
        let top = RoomNumber(399);
        let shown = includes(Some(RoomNumber(180)), top, top);
        kani::cover!(shown, "a way out in the last room");
        assert!(!shown);
    }
}
