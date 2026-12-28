//! Rooms: `boot_world`, `load_one_room` and `setup_dir` in db.world.c.

use std::collections::BTreeMap;

use super::super::code::{Coded, Sector};
use super::super::flags::{DoorFlags, RoomFlags, TeleportFlags};
use super::super::known::Known;
use super::super::number::{Direction, ItemNumber, PerDirection, RoomNumber, ZoneNumber};
use super::super::text::Text;
use super::reader::{Findings, LINE, Reader};
use super::report::{LoadError, Oddity, Problem, Record, Reference, Target};
use super::zone::Zone;
use super::{Extra, Files};

/// Rooms have the numbers from 0 to this one: `WORLD_SIZE` in db.h.
pub const LAST_ROOM: RoomNumber = RoomNumber(49_999);

/// A room as its file has it. There is only one of each, so it is not a template: it comes into
/// the world as it is, and doors, gods and programs change it there. Its number stays.
pub type Room = Known<RoomNumber, RoomTraits>;

/// All about a room that can change.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomTraits {
    /// The first zone that ends at or behind this room. The number of a zone that the file has
    /// for each room is not it, and the server throws it away.
    pub zone: ZoneNumber,
    pub name: Text,
    pub description: RoomDescription,
    pub flags: RoomFlags,
    pub sector: Coded<Sector>,
    pub teleport: Option<Teleport>,
    /// Only water saves this, but a builder can set a current before picking the sector.
    pub river: Option<River>,
    /// The limit stays while the tunnel flag is off. Only a tunnel record supplies it.
    pub most_monsters: Option<u8>,
    pub exits: PerDirection<Option<Exit>>,
    /// The last in the file is the first here, as in the server.
    pub extras: Vec<Extra>,
}

/// Opening the editor removes the old description. Before any line arrives
/// the room looks blank, but Rsave still supplies its old default. Ending
/// with @ alone gives an explicitly empty description instead.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomDescription(Option<Text>);

impl RoomDescription {
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_ref().map(Text::as_bytes).unwrap_or_default()
    }

    pub(crate) fn saved(&self) -> &[u8] {
        self.0.as_ref().map_or(&b"Empty"[..], Text::as_bytes)
    }

    pub(in crate::world) fn write(&mut self, text: Option<&[u8]>) {
        self.0 = text.map(Text::from);
    }
}

impl From<Text> for RoomDescription {
    fn from(text: Text) -> Self {
        Self(Some(text))
    }
}

/// Where a room sends on who and what is there, and the numbers that say when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Teleport {
    pub time: i8,
    pub to: RoomNumber,
    pub flags: TeleportFlags,
    /// The files have this only with [`TeleportFlags::COUNT`], and it is 0 otherwise.
    pub count: i8,
}

/// The current of the water.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct River {
    pub speed: i8,
    /// By the number of a [`Direction`].
    pub direction: i8,
}

impl River {
    fn can_flow(sector: Coded<Sector>) -> bool {
        matches!(
            sector.known(),
            Some(Sector::WaterNoSwim | Sector::Underwater)
        )
    }

    pub(crate) fn in_sector(self, sector: Coded<Sector>) -> Option<River> {
        Self::can_flow(sector).then_some(self)
    }
}

impl RoomTraits {
    /// A builder can have set a current before picking a sector, or the reverse.
    pub(crate) fn current(&self) -> Option<River> {
        self.river.unwrap_or_default().in_sector(self.sector)
    }
}

/// The room reader treats an empty keyword or exit description as absent.
/// In the game the editor can finish with @ alone. Until the room is read
/// back, Look, Stat and a direction given to Open can tell the difference.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExitText(Option<Text>);

impl ExitText {
    pub fn present(&self) -> Option<&[u8]> {
        self.0.as_ref().map(Text::as_bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.present().unwrap_or_default()
    }

    pub(in crate::world) fn write(&mut self, text: Option<&[u8]>) {
        self.0 = text.map(Text::from);
    }
}

/// `fread_string_or_null` in db.utility.c.
impl<T: Into<Text>> From<T> for ExitText {
    fn from(text: T) -> Self {
        let text = text.into();
        Self((!text.is_empty()).then_some(text))
    }
}

/// A way out of a room, to one side: the way back is another exit, or there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exit {
    pub description: ExitText,
    /// What the door is called.
    pub keyword: ExitText,
    pub flags: DoorFlags,
    /// Below 0 it is no item.
    pub key: ItemNumber,
    /// Many lead to a room that does not exist, or to [`RoomNumber::NOWHERE`].
    pub to: RoomNumber,
}

/// The first zone that does not end in front of this room. They need not be in order.
fn zone_of(number: RoomNumber, zones: &[Zone]) -> Option<ZoneNumber> {
    let zone = zones.iter().position(|zone| zone.last_room >= number)?;
    u16::try_from(zone).ok().map(ZoneNumber)
}

/// A room with nothing in it and no way out, as a god makes it: `CreateOneRoom`. Behind the last zone it
/// is part of that one.
pub(in crate::world) fn empty(number: RoomNumber, zones: &[Zone]) -> Room {
    let last = u16::try_from(zones.len().saturating_sub(1)).unwrap_or(u16::MAX);
    let about = RoomTraits {
        zone: zone_of(number, zones).unwrap_or(ZoneNumber(last)),
        name: Text::from(number.0.to_string().as_bytes()),
        description: Text::from(&b"Empty\n"[..]).into(),
        flags: RoomFlags::default(),
        sector: Coded::from_number(0),
        teleport: None,
        river: None,
        most_monsters: None,
        exits: PerDirection::default(),
        extras: Vec::new(),
    };
    Room::by(number, about)
}

pub(super) fn load<'a>(
    files: &'a Files,
    name: &'a str,
    zones: &[Zone],
    findings: &mut Findings<'a>,
) -> Result<BTreeMap<RoomNumber, Room>, LoadError> {
    let mut file = Reader::open(files, name, findings)?;
    let mut rooms = BTreeMap::new();
    while let Some(line) = file.next_line(LINE) {
        match line {
            [b'$', b'~', ..] => break,
            [b'#', ..] => {
                let number = header(&mut file)?;
                if rooms.contains_key(&number) {
                    file.note(Oddity::Again);
                }
                let room = room(&mut file, number, zones, Source::Boot)?;
                rooms.insert(number, room);
                file.record = None;
            }
            _ => file.skipped(line),
        }
    }
    Ok(rooms)
}

fn header(file: &mut Reader) -> Result<RoomNumber, LoadError> {
    file.letter();
    let number = RoomNumber(file.number("the room")?);
    file.record = Some(Record::Room(number));
    if !(RoomNumber::VOID..=LAST_ROOM).contains(&number) {
        return Err(file.error(Problem::Impossible("the number of a room", number.0)));
    }
    Ok(number)
}

/// The order of the file, including the lines a builder reads when a room is skipped.
pub(crate) enum ReadRoom {
    Message(Vec<u8>),
    Room(Box<Room>),
}

pub(crate) struct ReadRooms {
    pub steps: Vec<ReadRoom>,
    pub reached: bool,
    pub cut: bool,
}

/// A room file being read in the game. It uses the same reader as the start of the world.
/// A broken record yields no rooms. The first occurrence of the last number ends the search.
pub(crate) fn read_rooms(
    bytes: Vec<u8>,
    zones: &[Zone],
    wanted: std::ops::RangeInclusive<RoomNumber>,
) -> Result<ReadRooms, LoadError> {
    let mut files = Files::default();
    let mut findings = Findings::default();
    files.insert("area", bytes);
    let mut file = Reader::open(&files, "area", &mut findings)?;
    let mut steps = Vec::new();
    let mut reached = false;
    let mut before = RoomNumber::NOWHERE;
    while let Some(line) = file.next_line(LINE) {
        match line {
            [b'$', b'~', ..] => break,
            [b'#', ..] => {
                let number = header(&mut file)?;
                before = number;
                let read = room(&mut file, number, zones, Source::Builder)?;
                file.record = None;
                if wanted.contains(&number) {
                    steps.push(ReadRoom::Room(Box::new(read)));
                } else {
                    steps.push(ReadRoom::Message(b".".to_vec()));
                }
                if number == *wanted.end() {
                    reached = true;
                    break;
                }
            }
            _ => {
                let text = line.strip_suffix(b"\n").unwrap_or(line);
                let mut note = format!("after #{before}, skipping: \"").into_bytes();
                note.extend_from_slice(text);
                note.extend_from_slice(b"\"\n\r");
                steps.push(ReadRoom::Message(note));
            }
        }
    }
    let cut = findings
        .notes
        .iter()
        .any(|note| matches!(note.oddity, Oddity::TextCutOff));
    Ok(ReadRooms {
        steps,
        reached,
        cut,
    })
}

enum Source {
    Boot,
    Builder,
}

fn room(
    file: &mut Reader,
    number: RoomNumber,
    zones: &[Zone],
    source: Source,
) -> Result<Room, LoadError> {
    let Some(zone) = zone_of(number, zones) else {
        return Err(file.error(Problem::OutsideOfAnyZone));
    };
    let name = file.text()?;
    let description = file.text()?;
    file.line("the numbers of a room")?;
    file.number::<i32>("the zone of a room")?;
    let flags = RoomFlags(file.number("the flags of a room")?);
    let mut sector: i8 = file.number("the sector")?;
    let mut teleport = None;
    if sector == -1 {
        let time = file.number("the time of a teleport")?;
        let to = file.number::<i32>("the target of a teleport")?;
        let to = RoomNumber(to.into());
        let flags = TeleportFlags(file.number("the flags of a teleport")?);
        let count = if flags.has(TeleportFlags::COUNT) {
            file.number("the count of a teleport")?
        } else {
            0
        };
        file.want(Reference::Teleport, Target::Room(to));
        teleport = Some(Teleport {
            time,
            to,
            flags,
            count,
        });
        sector = file.number("the sector")?;
    }
    let sector = Coded::from_number(sector);
    let river = if River::can_flow(sector) {
        Some(River {
            speed: file.number("the speed of a river")?,
            direction: file.number("the direction of a river")?,
        })
    } else {
        None
    };
    let most_monsters = if flags.has(RoomFlags::TUNNEL) {
        Some(file.number("how many monsters may be here")?)
    } else {
        None
    };

    let mut exits = PerDirection::<Option<Exit>>::default();
    let mut extras = Vec::new();
    loop {
        let line = file.line("a room")?;
        match file.letter() {
            Some(b'D') => {
                let direction = file.number("the direction of an exit")?;
                let Some(direction) = Direction::from_number(direction) else {
                    return Err(file.error(Problem::Impossible("a direction", direction)));
                };
                if exits[direction].is_some() {
                    file.note(Oddity::ExitAgain(direction));
                }
                exits[direction] = Some(exit(file, direction)?);
            }
            Some(b'E') => extras.push(Extra::read(file)?),
            Some(b'S') => break,
            // A builder may replace a room only after reading its own end.
            Some(b'#' | b'$') if matches!(source, Source::Builder) => {
                return Err(file.error(Problem::RunsIntoTheNext));
            }
            _ => file.skipped(line),
        }
    }
    extras.reverse();
    let about = RoomTraits {
        zone,
        name,
        description: description.into(),
        flags,
        sector,
        teleport,
        river,
        most_monsters,
        exits,
        extras,
    };
    Ok(Known::by(number, about))
}

fn exit(file: &mut Reader, direction: Direction) -> Result<Exit, LoadError> {
    let description = file.text()?;
    let keyword = file.text()?;
    file.line("the numbers of an exit")?;
    let exit = Exit {
        description: description.into(),
        keyword: keyword.into(),
        flags: DoorFlags(file.number("the state of a door")?),
        key: ItemNumber(file.number("the key of a door")?),
        to: RoomNumber(file.number("where an exit leads")?),
    };
    if exit.to != RoomNumber::NOWHERE {
        file.want(Reference::Exit(direction), Target::Room(exit.to));
    }
    // Many exits without a door have a key 0.
    if exit.key.0 >= 0 && exit.flags.has(DoorFlags::ISDOOR) {
        file.want(Reference::Key(direction), Target::Item(exit.key));
    }
    Ok(exit)
}
