//! The text is in the game. A connection remembers only which one it is writing.

use crate::save::LongText;
use crate::world::live::{CharacterId, ItemId, World};
use crate::world::text::Text;
use crate::world::trust::Title;

#[derive(Debug)]
pub struct Surface(pub(crate) At);

#[derive(Debug)]
pub(crate) enum At {
    Paper(ItemId),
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

    /// Of these fields only an extra description uses the ordinary string
    /// pointer, the one that IS_WRITING tests.
    pub(super) fn misses_news(&self) -> bool {
        match self.0 {
            At::Paper(_) | At::Long(_) | At::Description(_) | At::Title(_) | At::ItemLong(_) => {
                false
            }
            At::Extra(..) => true,
        }
    }

    pub fn text<'a>(&self, world: &'a World) -> Option<&'a [u8]> {
        Some(match &self.0 {
            At::Paper(id) => world.item(*id)?.action_description.as_bytes(),
            At::Long(id) => world.character(*id)?.about().long_description.as_bytes(),
            At::Description(id) => world.character(*id)?.about().description.as_bytes(),
            At::Title(title) => world.title_of(title.holder(world)?),
            At::ItemLong(id) => world.item(*id)?.description.as_bytes(),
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
    pub fn put(&self, world: &mut World, text: Vec<u8>) -> bool {
        let field = match &self.0 {
            At::Paper(id) => world.item_mut(*id).map(|item| &mut item.action_description),
            At::Long(id) => world
                .about_mut(*id)
                .map(|about| &mut about.long_description),
            At::Description(id) => world.about_mut(*id).map(|about| &mut about.description),
            At::Title(title) => {
                let Some(id) = title.holder(world) else {
                    return false;
                };
                return world.chooses_title(id, LongText::cut(&text).0);
            }
            At::ItemLong(id) => world.item_mut(*id).map(|item| &mut item.description),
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
        *field = text.into();
        true
    }
}
