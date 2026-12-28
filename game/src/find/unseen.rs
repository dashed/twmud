//! Who and what a name means where nobody looks: in programs, in shops, and wherever the game itself
//! wants somebody. Whether anybody sees them does not matter. The order is the same as for those who
//! look.

use super::{Wanted, first_letters, is_named};
use crate::sight::is_player;
use crate::world::live::{Character, CharacterId, ItemId, Place, RoomId, World};

/// The names of whoever is in a body: `GET_REAL_NAME`.
pub fn real_names(world: &World, body: CharacterId) -> &[u8] {
    world.name_of(world.who_is(body)).unwrap_or_default()
}

/// Somebody in a room, by the names of whoever is behind the body: `get_char_room`.
pub fn person_in(world: &World, room: RoomId, wanted: Wanted) -> Option<CharacterId> {
    wanted.among(world.people(room), |who| {
        is_named(wanted.name(), real_names(world, who))
    })
}

/// Somebody in all the world, by the names of the body: `get_char`.
pub fn person(world: &World, wanted: Wanted) -> Option<CharacterId> {
    let names = |who: &Character| is_named(wanted.name(), who.name());
    let found = wanted.among(world.characters(), |(_, who)| names(who));
    found.map(|(id, _)| id)
}

/// A player in the game, also in another shape, by their whole name: `find_player_in_world`.
pub fn player(world: &World, name: &[u8]) -> Option<CharacterId> {
    let mut players = world.characters().filter(|(_, who)| is_player(who));
    let found = players.find(|(id, _)| real_names(world, *id).eq_ignore_ascii_case(name));
    found.map(|(id, _)| id)
}

/// Something in one place: `get_obj_in_list`.
pub fn item_in(world: &World, place: Place, wanted: Wanted) -> Option<ItemId> {
    item_among(world, world.items_in(place), wanted)
}

/// The same search in the given order, among just these things.
pub(crate) fn item_among(
    world: &World,
    items: impl Iterator<Item = ItemId>,
    wanted: Wanted,
) -> Option<ItemId> {
    wanted.among(items, |item| {
        let names = world.item(item).map(|item| item.name.as_bytes());
        names.is_some_and(|names| is_named(wanted.name(), names))
    })
}

/// Something in all the world: `get_obj`. A number is part of the name here: `2.sword` is not the
/// second sword, but something with that name.
pub fn item(world: &World, wanted: Wanted) -> Option<ItemId> {
    if wanted.nth() == 0 {
        return None;
    }
    let mut items = world.items();
    let found = items.find(|(_, item)| is_named(wanted.typed(), item.name.as_bytes()));
    found.map(|(id, _)| id)
}

/// Which one of all with the first name of this one it is, for a god who wants to type it:
/// `which_number_mobile`. Nothing for whoever is nowhere.
///
/// All count who are somewhere, whether the god sees them or not. So the number is too high for
/// [`person`](super::person) where the god does not see one that is newer.
pub fn number_of(world: &World, who: CharacterId) -> Option<u32> {
    let name = first_letters(real_names(world, who));
    let mut number = 0;
    for (other, _) in world.characters() {
        if world.room_of(other).is_some() && is_named(name, real_names(world, other)) {
            number += 1;
            if other == who {
                return Some(number);
            }
        }
    }
    None
}

/// Which one it is of all items with the first name of one of them: `GetUName`. None if it is gone.
pub fn number_of_item(world: &World, item: ItemId) -> Option<u32> {
    let names = world.item(item)?.name.as_bytes();
    let items = world.items().map(|(id, is)| (id, is.name.as_bytes()));
    Some(number_among_items(item, names, items))
}

/// `GetUName` tries the first word of each item against all the names of the one
/// being numbered. The items come newest first, including the item itself.
pub fn number_among_items<'a, I: Eq>(
    item: I,
    names: &[u8],
    items: impl Iterator<Item = (I, &'a [u8])>,
) -> u32 {
    let mut number = 0;
    for (other, named) in items {
        number += u32::from(is_named(first_letters(named), names));
        if other == item {
            break;
        }
    }
    number
}
