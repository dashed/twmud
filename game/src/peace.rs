//! Rooms in which nobody begins a fight: `check_peaceful`.

use crate::sight::View;
use crate::world::flags::RoomFlags;
use crate::world::live::CharacterId;

pub trait Peace: View {
    /// Whether there are peaceful rooms at all: `PeacefulFlag`, which a god may take down.
    fn has_peace(&self) -> bool;

    /// Whether they are in one.
    fn is_peaceful_around(&self, who: CharacterId) -> bool {
        let world = self.world();
        let room = world.room_of(who).and_then(|room| world.room(room));
        self.has_peace() && room.is_some_and(|room| room.flags.has(RoomFlags::PEACEFUL))
    }
}
