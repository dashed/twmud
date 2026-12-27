//! The text is in the game. A connection remembers only which one it is writing.

use crate::world::live::{ItemId, World};

#[derive(Debug)]
pub struct Surface(pub(crate) At);

#[derive(Debug)]
pub(crate) enum At {
    Paper(ItemId),
}

impl Surface {
    pub fn paper(id: ItemId) -> Self {
        Self(At::Paper(id))
    }

    /// IS_WRITING checks the ordinary string pointer. Paper uses a
    /// shared string, so messages still reach whoever writes on it.
    pub(super) fn misses_news(&self) -> bool {
        match self.0 {
            At::Paper(_) => false,
        }
    }

    pub fn text<'a>(&self, world: &'a World) -> Option<&'a [u8]> {
        Some(match &self.0 {
            At::Paper(id) => world.item(*id)?.action_description.as_bytes(),
        })
    }

    /// The very same field, if it is still there.
    #[must_use]
    pub fn put(&self, world: &mut World, text: Vec<u8>) -> bool {
        let field = match &self.0 {
            At::Paper(id) => world.item_mut(*id).map(|item| &mut item.action_description),
        };
        let Some(field) = field else {
            return false;
        };
        *field = text.into();
        true
    }
}
