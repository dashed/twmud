//! What stays the same about something, and what may change.

use std::ops::{Deref, DerefMut};

/// Something that is known by its number for good, with all about it that can change. It reads and
/// is written like a `T`.
///
/// Whoever changes something in the world gets the `T` alone:
///
/// ```
/// use game::world::live::{ItemId, World};
/// fn wears_off(world: &mut World, item: ItemId) {
///     if let Some(item) = world.item_mut(item) {
///         item.durability -= 1;
///     }
/// }
/// ```
///
/// So nobody can put something else behind its handle, or under its number:
///
/// ```compile_fail,E0308
/// use game::world::live::{Item, ItemId, World};
/// fn swap(world: &mut World, item: ItemId, other: Item) {
///     *world.item_mut(item).unwrap() = other;
/// }
/// ```
/// ```compile_fail,E0308
/// use game::world::live::{RoomId, World};
/// use game::world::template::Room;
/// fn swap(world: &mut World, room: RoomId, other: Room) {
///     *world.room_mut(room).unwrap() = other;
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Known<N, T> {
    number: N,
    about: T,
}

impl<N: Copy, T> Known<N, T> {
    pub(super) fn by(number: N, about: T) -> Known<N, T> {
        Known { number, about }
    }

    /// Which one it is, or of which kind, for good.
    pub fn number(&self) -> N {
        self.number
    }

    /// All that can change.
    pub(super) fn about_mut(&mut self) -> &mut T {
        &mut self.about
    }
}

impl<N, T> Deref for Known<N, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.about
    }
}

/// For whoever has it, and has not given it to the world.
impl<N, T> DerefMut for Known<N, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.about
    }
}
