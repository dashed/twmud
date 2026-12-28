//! A connection remembers the writer and the particular field they are working on.

use crate::commands::{Group, has};
use crate::world::live::room_text::{Field, same_extra};
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::Direction;
use crate::world::template::ROOM_TEXT;

/// A writer belongs to the field, not to the room number. The same number
/// may later belong to a different room.
#[derive(Debug)]
pub struct RoomText {
    pub(crate) by: CharacterId,
    pub(crate) room: RoomId,
    pub(crate) field: Field,
    /// Asking an editor for help or free space supplies no text.
    pub(crate) written: bool,
}

/// What is no longer there to write on.
pub struct Replaced {
    pub(crate) room: RoomId,
    pub(crate) what: Gone,
}

pub(crate) enum Gone {
    Room,
    Exit(Direction),
    Field(Field),
}

impl Replaced {
    pub(crate) fn ends(&self, on: &RoomText) -> bool {
        self.room == on.room && self.what.includes(&on.field)
    }
}

impl Gone {
    pub(crate) fn includes(&self, field: &Field) -> bool {
        match (self, field) {
            (Self::Room, _) => true,
            (Self::Exit(way), Field::Keyword(dir) | Field::Way(dir)) => way == dir,
            (Self::Exit(_), _) => false,
            (Self::Field(Field::Extra(a)), Field::Extra(b)) => same_extra(a, b),
            (Self::Field(old), _) => old == field,
        }
    }
}

impl RoomText {
    pub(crate) fn most(&self) -> usize {
        match self.field {
            Field::Name => 80,
            Field::Description => 1024,
            Field::Keyword(_) => 50,
            Field::Way(_) => 512,
            Field::Extra(_) => ROOM_TEXT,
        }
    }

    pub(super) fn current_text<'a>(&self, world: &'a World) -> Option<&'a [u8]> {
        self.field.text(world.room(self.room)?)
    }

    /// The room already shows what has been written so far. The field
    /// and the writer's right to it must still be there for each line.
    #[must_use]
    pub(crate) fn put(&self, world: &mut World, by: CharacterId, bytes: &[u8]) -> bool {
        if by != self.by || !has(world, by, Group::Redit) || bytes.len() > self.most() {
            return false;
        }
        world.writes_room_field(self.room, &self.field, self.written.then_some(bytes))
    }
}
