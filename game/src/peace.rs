//! Rooms in which nobody begins a fight: `check_peaceful`.

use crate::sight::View;
use crate::world::live::CharacterId;

pub trait Peace: View {
    /// Whether they are in a room in which nobody begins a fight.
    fn is_peaceful_around(&self, who: CharacterId) -> bool {
        self.world().is_peaceful_around(who)
    }
}

impl<T: View> Peace for T {}
