//! Rooms that sell what waits in the room behind them, which no exit leads to: the morgue and the pet shops.

use crate::commands::CommandNumber;
use crate::newcomers::Making;
use crate::shops::{BUY, LIST};
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::RoomNumber;
use crate::zones::Sweeps;
use crate::{morgue, pets};

/// What such a room sells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sells {
    Corpses,
    Pets,
}

/// Somebody has typed a command in such a room, and this behind it. Whether that was for whoever sells.
pub fn command(
    scene: &mut (impl Making + Sweeps),
    sells: Sells,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    match (command, sells) {
        (LIST, Sells::Corpses) => morgue::lists(scene, who),
        (LIST, Sells::Pets) => pets::lists(scene, who),
        (BUY, Sells::Corpses) => morgue::sells(scene, who, argument),
        (BUY, Sells::Pets) => pets::sells(scene, who, argument),
        _ => return false,
    }
    true
}

/// The next room by number.
pub(crate) fn room_behind(world: &World, who: CharacterId) -> Option<RoomId> {
    let here = world.room(world.room_of(who)?)?.number();
    world.find_room(RoomNumber(here.0 + 1))
}
