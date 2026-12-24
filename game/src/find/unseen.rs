//! Who and what a name means where nobody looks: in programs, in shops, and wherever the game itself
//! wants somebody. Whether anybody sees them does not matter. The order is the same as for those who
//! look.

use super::{Wanted, first_letters, is_named};
use crate::sight::{View, is_player};
use crate::world::live::{Character, CharacterId, ItemId, Place, RoomId, World};

/// The world, and who is in whose body.
pub trait Bodies: View {
    /// The player who has taken this shape, or the god who has switched into it, and for everybody
    /// else themselves: `real_character`.
    fn behind(&self, body: CharacterId) -> CharacterId;

    /// The names of whoever is behind a body: `GET_REAL_NAME`.
    fn real_names(&self, body: CharacterId) -> &[u8] {
        let who = self.world().character(self.behind(body));
        who.map_or(b"", |who| who.about().name.as_bytes())
    }
}

/// Somebody in a room, by the names of whoever is behind the body: `get_char_room`.
pub fn person_in(bodies: &impl Bodies, room: RoomId, wanted: Wanted) -> Option<CharacterId> {
    wanted.among(bodies.world().people(room), |who| {
        is_named(wanted.name(), bodies.real_names(who))
    })
}

/// Somebody in all the world, by the names of the body: `get_char`.
pub fn person(world: &World, wanted: Wanted) -> Option<CharacterId> {
    let names = |who: &Character| is_named(wanted.name(), who.about().name.as_bytes());
    let found = wanted.among(world.characters(), |(_, who)| names(who));
    found.map(|(id, _)| id)
}

/// A player in the game, also in another shape, by their whole name: `find_player_in_world`.
pub fn player(bodies: &impl Bodies, name: &[u8]) -> Option<CharacterId> {
    let players = bodies.world().characters();
    let mut players = players.filter(|(_, who)| is_player(who));
    let found = players.find(|(id, _)| bodies.real_names(*id).eq_ignore_ascii_case(name));
    found.map(|(id, _)| id)
}

/// Something in one place: `get_obj_in_list`.
pub fn item_in(world: &World, place: Place, wanted: Wanted) -> Option<ItemId> {
    wanted.among(world.items_in(place), |item| {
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
pub fn number_of(bodies: &impl Bodies, who: CharacterId) -> Option<u32> {
    let world = bodies.world();
    let name = first_letters(bodies.real_names(who));
    let mut number = 0;
    for (other, _) in world.characters() {
        if world.room_of(other).is_some() && is_named(name, bodies.real_names(other)) {
            number += 1;
            if other == who {
                return Some(number);
            }
        }
    }
    None
}
