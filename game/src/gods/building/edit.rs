//! What the builder asks for. Nothing is made before the whole request has been read.

use super::{Sites, Span};
use crate::commands::{
    begins, first_that_counts, halves, long_number, only_a_number, scan_number, whole, without_sign,
};
use crate::world::code::{Coded, Sector};
use crate::world::flags::{DoorFlags, RoomFlags, TeleportFlags};
use crate::world::live::World;
use crate::world::live::room_text::Field;
use crate::world::number::{Direction, ItemNumber, RoomNumber};
use crate::world::template::{LAST_ROOM, River, Room, Teleport};
use crate::world::text::Text;

const RANGE: &str = "Format for a range is: redit <min> <max> <command>";
const TWO: &str = "Must be in the format: edit <min> <max> <command>\n\r";
const FLAGS: &str = "Flags must be 0 or positive, sectors must be from 0 to 11\n\r\
                    Usage: edit fs <flags> <sector_type>\n\r\
                    \x20 or   edit fs <sector> <+-flag word>\n\r";
const EXIT: &str = "Usage: edit exit <dir> <to_room> <doorflags> <key>\n\r\
                   Where dir is one of these: n e s w u d\n\r";
const ABOUT: &str = "Usage: edit exdsc <dir>\n\r\
                    Where dir is one of these: n e s w u d\n\r\
                    You will be prompted for text.\n\r";
const RIVER: &str = "Usage: edit river <dir> <speed>\n\r\
                    Where dir is one of these: n e s w u d\n\r";
const TELE: &str = "Usage: edit tele <time> <room_nr> <tele-flags>\n\r";
const COUNT: &str = "Usage: edit tele <time> <room_nr> <tele-flags> [tele-count]\n\r";
const TUNNEL: &str = "Usage: edit tunnel <mob_limit>\n\r";

/// In the order of `room_fields`. `ex` is an exit and `t` a teleport.
const FIELDS: [&str; 9] = [
    "name",
    "description",
    "fs",
    "exit",
    "exdsc",
    "extra",
    "river",
    "teleport",
    "tunnel",
];

/// What changes about a way out. What somebody wrote on it stays.
pub(super) struct Passage {
    pub to: RoomNumber,
    pub flags: DoorFlags,
    pub key: ItemNumber,
}

pub(super) enum Change<'a> {
    Text(Field, &'a [u8]),
    Terrain(Sector, RoomFlags),
    Exit(Direction, Option<Passage>),
    River(River),
    Teleport(Teleport),
    Tunnel(u8),
}

pub(super) struct Request<'a> {
    pub sites: Sites,
    pub change: Change<'a>,
}

/// Only a leading digit introduces a range. As in `one_argument`, the word
/// with that digit has been used up even if the number ended sooner.
pub(super) fn read<'a>(
    world: &World,
    here: &Room,
    argument: &'a [u8],
) -> Result<Request<'a>, &'static str> {
    let (word, rest) = first_that_counts(argument);
    let (first, last, field, rest) = match without_sign(&word) {
        Some(first) => {
            let (last, rest) = first_that_counts(rest);
            let last = without_sign(&last).ok_or(TWO)?;
            let (field, rest) = first_that_counts(rest);
            (first, last, field, rest)
        }
        None => (here.number().0, here.number().0, word, rest),
    };
    if field.is_empty() {
        return Err("No field by that name. Try 'help redit'.\n\r");
    }
    let field = FIELDS.into_iter().find(|name| begins(&field, *name));
    let text = whole(rest);
    let sites = Sites::between(first, last).map_err(|_| RANGE)?;
    let change = match field {
        Some("name") => Change::Text(Field::Name, text),
        Some("description") => Change::Text(Field::Description, text),
        Some("fs") => terrain(here.flags, text).ok_or(FLAGS)?,
        Some("exit") => exit(world, here, sites.0, text)?,
        Some("exdsc") => {
            let way = Direction::typed(halves(text).0).ok_or(ABOUT)?;
            if here.exits[way].is_none() {
                return Err("That exit doesn't seem to exist.\n\r");
            }
            Change::Text(Field::Way(way), b"")
        }
        Some("extra") if text.is_empty() => return Err("Usage: edit extra <keyword>\n\r"),
        Some("extra") => Change::Text(Field::Extra(Text::from(text)), b""),
        Some("river") => {
            let (word, rest) = halves(text);
            let direction = Direction::typed(word).ok_or(RIVER)?.number() as i8;
            let speed = long_number(rest).and_then(ticks).ok_or(RIVER)?;
            Change::River(River { speed, direction })
        }
        Some("teleport") => {
            let (time, rest) = scan_number(text).ok_or(TELE)?;
            let (to, rest) = scan_number(rest).ok_or(TELE)?;
            let (mask, rest) = scan_number(rest).ok_or(TELE)?;
            Change::Teleport(
                teleport(time, to, mask, long_number(rest)).map_err(ClockError::message)?,
            )
        }
        Some("tunnel") => {
            let limit = long_number(text).and_then(|n| u8::try_from(n).ok());
            Change::Tunnel(limit.ok_or(TUNNEL)?)
        }
        _ => return Err("I'm so confused :-)\n\r"),
    };
    Ok(Request { sites, change })
}

fn exit(
    world: &World,
    here: &Room,
    made: Span,
    text: &[u8],
) -> Result<Change<'static>, &'static str> {
    let (word, rest) = halves(text);
    let way = Direction::typed(word).ok_or(EXIT)?;
    let (to, rest) = if rest.is_empty() {
        (-1, rest)
    } else {
        scan_number(rest).ok_or(EXIT)?
    };
    let (flags, rest) = scan_number(rest).unwrap_or((0, &[]));
    let passage = Passage {
        to: RoomNumber(to),
        flags: DoorFlags(i16::try_from(flags).map_err(|_| EXIT)?),
        key: ItemNumber(i32::try_from(long_number(rest).unwrap_or(0)).map_err(|_| EXIT)?),
    };
    if !(RoomNumber::NOWHERE..=LAST_ROOM).contains(&passage.to) {
        return Err(EXIT);
    }
    if made.includes(passage.to) || world.find_room(passage.to).is_some() {
        Ok(Change::Exit(way, Some(passage)))
    } else if here.exits[way].is_some() {
        Ok(Change::Exit(way, None))
    } else {
        Err("That target room doesn't seem to exist.\n\r")
    }
}

fn ticks(n: i64) -> Option<i8> {
    i8::try_from(n).ok().filter(|v| *v >= 0)
}

enum ClockError {
    Setting,
    Count,
}

impl ClockError {
    fn message(self) -> &'static str {
        match self {
            Self::Setting => TELE,
            Self::Count => COUNT,
        }
    }
}

fn teleport(time: i64, to: i64, mask: i64, count: Option<i64>) -> Result<Teleport, ClockError> {
    let time = ticks(time).ok_or(ClockError::Setting)?;
    let to = RoomNumber(to);
    if !(RoomNumber::VOID..=LAST_ROOM).contains(&to) {
        return Err(ClockError::Setting);
    }
    let flags = TeleportFlags(ticks(mask).ok_or(ClockError::Setting)?);
    let count = if flags.has(TeleportFlags::COUNT) {
        count.and_then(ticks).ok_or(ClockError::Count)?
    } else {
        0
    };
    Ok(Teleport {
        time,
        to,
        flags,
        count,
    })
}

#[cfg(kani)]
pub fn clock(time: i64, target: i64, mask: i64, count: Option<i64>) -> i32 {
    match teleport(time, target, mask, count) {
        Ok(clock) => i32::from(clock.count),
        Err(ClockError::Count) => -2,
        Err(ClockError::Setting) => -1,
    }
}

/// A fresh unsigned accumulator for one room. Even when the room has
/// more than 32 bits, the editor sees only the low 32 through "current".
struct Flags {
    current: RoomFlags,
    written: RoomFlags,
}

impl Flags {
    fn new(current: RoomFlags) -> Self {
        Self {
            current: RoomFlags(i64::from(current.0 as u32)),
            written: RoomFlags::default(),
        }
    }

    fn change(&mut self, bits: RoomFlags, remove: bool) {
        self.written = if remove {
            self.written.without(bits)
        } else {
            self.written.with(bits)
        };
    }

    fn finish(self, sector: Sector) -> Option<Change<'static>> {
        // parse_edit_flags returns ~1U when it cannot read the flags.
        (self.written.0 != i64::from(!1u32)).then_some(Change::Terrain(sector, self.written))
    }
}

/// `parse_edit_flags`. The first matching name wins.
fn terrain(current: RoomFlags, text: &[u8]) -> Option<Change<'static>> {
    let sector = Coded::<Sector>::from_number(i8::try_from(long_number(text)?).ok()?).known()?;
    let (word, mut rest) = first_that_counts(text);
    only_a_number(&word)?;
    if rest.iter().all(|b| *b == b' ') {
        return None;
    }
    let mut flags = Flags::new(current);
    loop {
        let (word, behind) = first_that_counts(rest);
        rest = behind;
        if word.is_empty() {
            break;
        }
        if only_a_number(&word).is_some() {
            let written = u32::try_from(long_number(&word).unwrap_or(0)).ok()?;
            flags.written = RoomFlags(i64::from(written));
            break;
        }
        if begins(&word, "none") {
            flags.written = RoomFlags::default();
            break;
        }
        let mut names = RoomFlags::NAMES
            .iter()
            .copied()
            .chain([("current", flags.current)]);
        if let Some((_, bits)) =
            names.find(|(name, _)| begins(&word, *name) || begins(&word[1..], *name))
        {
            flags.change(bits, word[0] == b'-');
        }
    }
    flags.finish(sector)
}

#[cfg(kani)]
mod proofs {
    use super::{Change, Flags, RoomFlags, RoomNumber, Sector, teleport};

    #[kani::proof]
    #[kani::should_panic]
    fn forgetting_a_required_count_is_noticed() {
        let missing: Option<i64> = None;
        let wrong = teleport(1, 2, 2, Some(missing.unwrap_or_default()));
        kani::cover!(wrong.is_ok(), "an old count");
        assert!(wrong.is_ok() == teleport(1, 2, 2, missing).is_ok());
    }

    #[kani::proof]
    #[kani::should_panic]
    fn reusing_the_old_rooms_flags_is_noticed() {
        let previous = Flags::new(RoomFlags::DARK);
        let mut next = Flags::new(RoomFlags::default());
        next.change(previous.current, false);
        let wrong = next.finish(Sector::Inside);
        kani::cover!(wrong.is_some(), "a sector with a flag");
        assert!(matches!(
            wrong,
            Some(Change::Terrain(Sector::Inside, RoomFlags(0)))
        ));
    }

    #[kani::proof]
    fn a_clock_keeps_its_numbers_or_is_refused() {
        let time: i64 = kani::any();
        let target: i64 = kani::any();
        let mask: i64 = kani::any();
        let count: Option<i64> = kani::any();
        let clock = teleport(time, target, mask, count);
        let counts = mask & 2 != 0;
        let fits = (0..128).contains(&time)
            && (0..50_000).contains(&target)
            && (0..128).contains(&mask)
            && (!counts || count.is_some_and(|n| (0..128).contains(&n)));
        assert_eq!(fits, clock.is_ok());
        if let Ok(tele) = clock {
            assert_eq!(i64::from(tele.time), time);
            assert_eq!(tele.to, RoomNumber(target));
            assert_eq!(i64::from(tele.flags.0), mask);
            if counts {
                assert_eq!(Some(i64::from(tele.count)), count);
            } else {
                assert_eq!(tele.count, 0);
            }
        }
        kani::cover!(
            fits && time == 0 && target == 0 && mask == 0 && count.is_none(),
            "a cleared teleport"
        );
        kani::cover!(
            fits && counts && target == 0 && count == Some(127),
            "to the void"
        );
        kani::cover!(
            time == 1 && target == 9 && mask == 2 && count.is_none(),
            "missing count"
        );
        kani::cover!(!fits && time == 256 && !counts, "too many ticks");
    }

    #[kani::proof]
    fn one_edit_never_takes_the_next_builders_flags() {
        let current: i64 = kani::any();
        let other: i64 = kani::any();
        let mut first = Flags::new(RoomFlags(other));
        first.change(first.current, false);
        let mut next = Flags::new(RoomFlags(current));
        assert_eq!(next.written.0, 0);
        next.change(next.current, false);
        let mask: u32 = kani::any();
        let remove: bool = kani::any();
        next.change(RoomFlags(i64::from(mask)), remove);
        let old = current as u32;
        let expected = if remove { old & !mask } else { old | mask };
        assert_eq!(first.written.0, i64::from(other as u32));
        let edited = next.finish(Sector::Forest);
        if expected == !1u32 {
            assert!(edited.is_none());
        } else {
            assert!(
                matches!(edited, Some(Change::Terrain(Sector::Forest, flags)) if flags.0 == i64::from(expected))
            );
        }
        kani::cover!(
            current == 0 && other != 0 && mask == 262144 && !remove && edited.is_some(),
            "last flag in a clear room"
        );
        kani::cover!(
            current == 3 && remove && mask == 1 && edited.is_some(),
            "one flag goes and another stays"
        );
        kani::cover!(
            current == -1 && remove && mask == 1 && edited.is_none(),
            "the reserved value is refused"
        );
    }
}
