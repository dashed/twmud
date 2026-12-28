//! The fields of a room that hold text. Door and extra descriptions can disappear.

use super::{RoomId, World};
use crate::world::number::Direction;
use crate::world::template::RoomTraits;
use crate::world::text::Text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Name,
    Description,
    Keyword(Direction),
    Way(Direction),
    Extra(Text),
}

pub(crate) fn same_extra(a: &Text, b: &Text) -> bool {
    a.as_bytes().eq_ignore_ascii_case(b.as_bytes())
}

impl Field {
    pub(crate) fn text<'a>(&self, room: &'a RoomTraits) -> Option<&'a [u8]> {
        Some(match self {
            Self::Name => room.name.as_bytes(),
            Self::Description => room.description.as_bytes(),
            Self::Keyword(way) => room.exits[*way].as_ref()?.keyword.as_bytes(),
            Self::Way(way) => room.exits[*way].as_ref()?.description.as_bytes(),
            Self::Extra(words) => {
                let found = room
                    .extras
                    .iter()
                    .find(|extra| same_extra(words, &extra.keywords));
                found?.description.as_bytes()
            }
        })
    }

    fn put(&self, room: &mut RoomTraits, bytes: Option<&[u8]>) -> Option<()> {
        match self {
            Self::Name => room.name = Text::from(bytes.unwrap_or_default()),
            Self::Description => room.description.write(bytes),
            Self::Keyword(way) => room.exits[*way].as_mut()?.keyword.write(bytes),
            Self::Way(way) => room.exits[*way].as_mut()?.description.write(bytes),
            Self::Extra(words) => {
                let found = room
                    .extras
                    .iter_mut()
                    .find(|extra| same_extra(words, &extra.keywords));
                found?.description = Text::from(bytes.unwrap_or_default());
            }
        }
        Some(())
    }
}

impl World {
    /// Set just the selected text if the room and this field are still there.
    #[must_use]
    pub(crate) fn writes_room_field(
        &mut self,
        id: RoomId,
        field: &Field,
        bytes: Option<&[u8]>,
    ) -> bool {
        let Some(room) = self.room_mut(id) else {
            return false;
        };
        field.put(room, bytes).is_some()
    }
}
