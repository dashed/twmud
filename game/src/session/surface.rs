//! The text is in the game. A connection remembers only which one it is writing.

use super::rooms::{Replaced, RoomText};
use crate::save::LongText;
use crate::world::live::{CharacterId, ItemId, World};
use crate::world::text::Text;
use crate::world::trust::Title;

#[derive(Debug)]
pub struct Surface(pub(crate) At);

#[derive(Debug)]
pub(crate) enum At {
    Paper(ItemId),
    Room(RoomText),
    Long(CharacterId),
    Description(CharacterId),
    Title(Title),
    ItemLong(ItemId),
    /// A deleted field cannot come back under the same name.
    Extra(ItemId, Text),
}

impl Surface {
    pub fn paper(id: ItemId) -> Self {
        Self(At::Paper(id))
    }

    pub(super) fn room(on: RoomText) -> Self {
        Self(At::Room(on))
    }

    /// Reading an unwritten description or title must not create an empty one.
    /// The title holder is checked by text even when nothing changes.
    /// A room always calls put to check the writer and the current permission.
    pub(super) fn keeps_line(&mut self, writes: bool) -> bool {
        if let At::Room(on) = &mut self.0 {
            on.written |= writes;
        }
        writes
            || !matches!(
                self.0,
                At::Long(_) | At::Description(_) | At::Title(_) | At::ItemLong(_)
            )
    }

    pub(super) fn ends_with(&self, gone: &Replaced) -> bool {
        matches!(&self.0, At::Room(on) if gone.ends(on))
    }

    /// The ordinary string pointer is in use for a room field or an extra
    /// description. Other fields use a shared string.
    pub(super) fn misses_news(&self) -> bool {
        match self.0 {
            At::Paper(_) | At::Long(_) | At::Description(_) | At::Title(_) | At::ItemLong(_) => {
                false
            }
            At::Room(_) | At::Extra(..) => true,
        }
    }

    pub fn text<'a>(&self, world: &'a World) -> Option<&'a [u8]> {
        Some(match &self.0 {
            At::Paper(id) => world.item(*id)?.action_description.as_bytes(),
            At::Room(on) => on.current_text(world)?,
            At::Long(id) => world.character(*id)?.about().long_description(),
            At::Description(id) => world.character(*id)?.about().description(),
            At::Title(title) => world.title_of(title.holder(world)?),
            At::ItemLong(id) => world.item(*id)?.description(),
            At::Extra(id, key) => world
                .item(*id)?
                .extras
                .iter()
                .find(|extra| extra.keywords.same_allocation(key))?
                .description
                .as_bytes(),
        })
    }

    /// The very same field, if it is still there.
    #[must_use]
    pub fn put(&self, world: &mut World, by: Option<CharacterId>, text: Vec<u8>) -> bool {
        self.set(world, by, Some(text))
    }

    /// None opens a fresh field. Look and Stat distinguish this from a blank line.
    #[must_use]
    pub(crate) fn set(
        &self,
        world: &mut World,
        by: Option<CharacterId>,
        text: Option<Vec<u8>>,
    ) -> bool {
        let field = match &self.0 {
            At::Paper(id) => world.item_mut(*id).map(|item| &mut item.action_description),
            At::Room(on) => {
                let bytes = text.as_deref().unwrap_or_default();
                return by.is_some_and(|who| on.put(world, who, bytes));
            }
            At::Long(id) | At::Description(id) => {
                let Some(about) = world.about_mut(*id) else {
                    return false;
                };
                let field = if matches!(self.0, At::Long(_)) {
                    &mut about.long_description
                } else {
                    &mut about.description
                };
                *field = text.map(Text::from);
                return true;
            }
            At::Title(title) => {
                let Some(id) = title.for_writer(world, by) else {
                    return false;
                };
                let words = text.map(|bytes| LongText::cut(&bytes).0);
                return world.chooses_title(id, words);
            }
            At::ItemLong(id) => {
                let Some(item) = world.item_mut(*id) else {
                    return false;
                };
                item.description = text.map(Text::from);
                return true;
            }
            At::Extra(id, key) => world
                .item_mut(*id)
                .and_then(|item| {
                    item.extras
                        .iter_mut()
                        .find(|extra| extra.keywords.same_allocation(key))
                })
                .map(|extra| &mut extra.description),
        };
        let Some(field) = field else {
            return false;
        };
        *field = text.unwrap_or_default().into();
        true
    }
}
