//! Zones and the commands of their resets, as the file has them: `boot_zones` in db.world.c. What a
//! reset does with them is not here.

use super::super::flags::MonsterFlags;
use super::super::number::{Direction, ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use super::super::text::Text;
use super::Files;
use super::reader::{Findings, LINE, Reader};
use super::report::{LoadError, Oddity, Problem, Record, Reference, Target};

/// Some rooms with numbers that follow each other, and what is put there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    /// The number in front of it in the file. A zone is known by its place there instead,
    /// [`ZoneNumber`].
    pub label: i32,
    pub name: Text,
    /// Its rooms begin behind the last one of the zone before.
    pub last_room: RoomNumber,
    /// The next three are numbers of the file, for whoever resets the zone.
    pub lifespan: i32,
    pub reset_mode: i32,
    pub can_swap: bool,
    pub commands: Vec<Command>,
}

/// One step of a reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// The number behind the letter: how far before it the command stands that it depends on, if
    /// it is above 0.
    pub only_after: i8,
    pub action: Action,
}

/// The letter of a step and its numbers, with what each of them is the number of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// `M`
    Monster {
        monster: MonsterNumber,
        limit: i32,
        room: RoomNumber,
    },
    /// `C`: a monster under the charm of the last one.
    Follower {
        monster: MonsterNumber,
        limit: i32,
        /// Those that it has besides its own.
        flags: MonsterFlags,
    },
    /// `O`
    Item {
        item: ItemNumber,
        limit: i32,
        room: RoomNumber,
    },
    /// `P`
    Put {
        item: ItemNumber,
        limit: i32,
        into: ItemNumber,
    },
    /// `G`
    Give { item: ItemNumber, limit: i32 },
    /// `E`
    Equip {
        item: ItemNumber,
        limit: i32,
        at: i32,
    },
    /// `D`
    Door {
        room: RoomNumber,
        /// Which exit, if it is one: [`Direction::from_number`].
        exit: i32,
        state: i32,
    },
    /// `X`
    TakeAway { item: ItemNumber, room: RoomNumber },
    /// `R`
    Chance { percent: i32 },
    /// `L`
    Limit { item: ItemNumber, limit: i32 },
    /// `H`
    Hate { what: i32, which: i32 },
    /// `F`
    Fear { what: i32, which: i32 },
    /// Any other letter.
    Unknown { letter: u8, first: i32, second: i32 },
}

impl Action {
    /// The letter in the file.
    pub fn letter(self) -> u8 {
        match self {
            Action::Monster { .. } => b'M',
            Action::Follower { .. } => b'C',
            Action::Item { .. } => b'O',
            Action::Put { .. } => b'P',
            Action::Give { .. } => b'G',
            Action::Equip { .. } => b'E',
            Action::Door { .. } => b'D',
            Action::TakeAway { .. } => b'X',
            Action::Chance { .. } => b'R',
            Action::Limit { .. } => b'L',
            Action::Hate { .. } => b'H',
            Action::Fear { .. } => b'F',
            Action::Unknown { letter, .. } => letter,
        }
    }

    /// What it is about, by number.
    fn targets(self) -> [Option<Target>; 2] {
        let room = |number| Some(Target::Room(number));
        let item = |number| Some(Target::Item(number));
        match self {
            Action::Monster {
                monster, room: r, ..
            } => [Some(Target::Monster(monster)), room(r)],
            Action::Follower { monster, .. } => [Some(Target::Monster(monster)), None],
            Action::Item {
                item: i, room: r, ..
            } => [item(i), room(r)],
            Action::Put { item: i, into, .. } => [item(i), item(into)],
            Action::Give { item: i, .. }
            | Action::Equip { item: i, .. }
            | Action::Limit { item: i, .. } => [item(i), None],
            Action::TakeAway { item: i, room: r } => [item(i), room(r)],
            Action::Door { room: r, .. } => [room(r), None],
            Action::Chance { .. }
            | Action::Hate { .. }
            | Action::Fear { .. }
            | Action::Unknown { .. } => [None, None],
        }
    }

    /// The kind that it limits, and to how many.
    pub(super) fn limits(self) -> Option<(Target, i32)> {
        match self {
            Action::Monster { limit, .. }
            | Action::Follower { limit, .. }
            | Action::Item { limit, .. }
            | Action::Put { limit, .. }
            | Action::Give { limit, .. }
            | Action::Equip { limit, .. }
            | Action::Limit { limit, .. } => self.targets()[0].map(|kind| (kind, limit)),
            _ => None,
        }
    }
}

/// The last room of a zone to be read, which no number of a room is above.
pub(super) fn load<'a>(
    files: &'a Files,
    name: &str,
    findings: &mut Findings<'a>,
) -> Result<Vec<Zone>, LoadError> {
    let mut file = Reader::open(files, name, findings)?;
    let mut zones: Vec<Zone> = Vec::new();
    while let Some(line) = file.next_line(LINE) {
        match line {
            [b'$', ..] => break,
            [b'#', ..] => {
                let which = u16::try_from(zones.len())
                    .ok()
                    .filter(|n| *n <= i16::MAX as u16);
                let Some(which) = which else {
                    let problem = Problem::Impossible("the number of zones", zones.len() as i64);
                    return Err(file.error(problem));
                };
                file.record = Some(Record::Zone(ZoneNumber(which)));
                let zone = zone(&mut file)?;
                let before = zones.last().map(|before| before.last_room);
                if before.is_some_and(|before| before >= zone.last_room) {
                    file.note(Oddity::NoRooms);
                }
                zones.push(zone);
                file.record = None;
            }
            _ => file.skipped(line),
        }
    }
    if zones.is_empty() {
        return Err(file.error(Problem::Expected("a zone")));
    }
    Ok(zones)
}

fn zone(file: &mut Reader) -> Result<Zone, LoadError> {
    file.letter();
    let label = file.number("the zone")?;
    let name = file.text()?;
    file.line("the numbers of a zone")?;
    let last_room = RoomNumber(file.number("the last room")?);
    let lifespan = file.number("the lifespan")?;
    // ZO_CANT_SWAP in db.h.
    const CANNOT_SWAP: i32 = 4;
    let reset_mode: i32 = file.number("the reset mode")?;
    let can_swap = reset_mode < CANNOT_SWAP;
    let mut commands = Vec::new();
    while let Some(command) = command(file)? {
        for target in command.action.targets().into_iter().flatten() {
            let letter = command.action.letter();
            file.want(Reference::Command(letter), target);
        }
        commands.push(command);
    }
    Ok(Zone {
        label,
        name,
        last_room,
        lifespan,
        reset_mode: if can_swap {
            reset_mode
        } else {
            reset_mode - CANNOT_SWAP
        },
        can_swap,
        commands,
    })
}

/// The next command, or None behind the last.
fn command(file: &mut Reader) -> Result<Option<Command>, LoadError> {
    let letter = loop {
        file.line("the commands of a zone")?;
        file.skip_space();
        match file.letter() {
            Some(b'*') => {}
            Some(letter) => break letter,
            // The server takes what is left in its buffer from the line before for a command.
            None => return Err(file.error(Problem::Expected("a command"))),
        }
    };
    if letter == b'S' {
        return Ok(None);
    }
    let only_after = file.number("the condition of a command")?;
    let first: i32 = file.number("what a command is about")?;
    if letter == b'R' {
        let action = Action::Chance { percent: first };
        return Ok(Some(Command { only_after, action }));
    }
    let second: i32 = file.number("the second number of a command")?;
    let mut third = || file.number::<i32>("the third number of a command");
    let room = |number: i32| RoomNumber(number.into());
    let action = match letter {
        b'M' => Action::Monster {
            monster: MonsterNumber(first),
            limit: second,
            room: room(third()?),
        },
        b'C' => Action::Follower {
            monster: MonsterNumber(first),
            limit: second,
            // The flags are 64 bits, to which the server extends the sign.
            flags: MonsterFlags(third()? as u64),
        },
        b'O' => Action::Item {
            item: ItemNumber(first),
            limit: second,
            room: room(third()?),
        },
        b'P' => Action::Put {
            item: ItemNumber(first),
            limit: second,
            into: ItemNumber(third()?),
        },
        b'E' => Action::Equip {
            item: ItemNumber(first),
            limit: second,
            at: third()?,
        },
        b'D' => Action::Door {
            room: room(first),
            exit: second,
            state: third()?,
        },
        b'G' => Action::Give {
            item: ItemNumber(first),
            limit: second,
        },
        b'X' => Action::TakeAway {
            item: ItemNumber(first),
            room: room(second),
        },
        b'L' => Action::Limit {
            item: ItemNumber(first),
            limit: second,
        },
        b'H' => Action::Hate {
            what: first,
            which: second,
        },
        b'F' => Action::Fear {
            what: first,
            which: second,
        },
        letter => Action::Unknown {
            letter,
            first,
            second,
        },
    };
    Ok(Some(Command { only_after, action }))
}

impl Action {
    /// The door that it sets, if there is such a direction.
    pub fn door(self) -> Option<(RoomNumber, Direction)> {
        match self {
            Action::Door { room, exit, .. } => Some((room, Direction::from_number(exit.into())?)),
            _ => None,
        }
    }
}
