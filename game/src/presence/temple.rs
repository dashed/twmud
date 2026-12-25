//! Somebody chooses the temple where they begin after they have died: `do_temple` in act.other.c.

use super::Saves;
use crate::telling::{Stage, Telling};
use crate::world::live::CharacterId;
use crate::world::number::RoomNumber;

/// `TEMPLE_ROOMS`
const TEMPLES: [RoomNumber; 9] = [
    RoomNumber(7),      // the portal of creation
    RoomNumber(3001),   // the other portal
    RoomNumber(13_505), // the altar in NT
    RoomNumber(16_127), // the priest of the gypsies
    RoomNumber(8026),   // the village square of Orun
    RoomNumber(3857),   // where the elders of the aucans gather
    RoomNumber(2913),   // the hut opposite the healer of the vikings
    RoomNumber(6235),   // the town square of the souk
    RoomNumber(3577),   // the shaman of the cloud giants
];

/// Somebody types `temple`.
pub fn temple(game: &mut (impl Stage + Saves), who: CharacterId) {
    let world = game.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    if !room.is_some_and(|room| TEMPLES.contains(&room.number())) {
        let text = "This is not a temple approved by the gods...\n\r";
        return game.tell(who, text);
    }
    game.world_mut().is_at_home_here(who);
    game.tell(who, "You have chosen this room as your new temple.\n\r");
    game.saves(who);
}
