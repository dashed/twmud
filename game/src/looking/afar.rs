//! A look into another room.

use super::{Eyes, Face, Habits, rooms, sees_a_room};
use crate::random::{Chances, Random};
use crate::sight::{Rank, View};
use crate::telling::{Attention, Connections, Noticed, Pages};
use crate::world::live::{CharacterId, Light, RoomId, World};
use crate::world::number::ZoneNumber;
use crate::zones::{Sweeps, wake_for};

/// Somebody looks around in another room as if they stood there: through a door, by scrying, or in a
/// mirror. A light that they carry shows it. `look_from_afar` in `act.info.c`.
pub fn look_from_afar(game: &mut impl Eyes, who: CharacterId, room: RoomId) {
    wake_for(game, who, room);
    let mut afar = Afar { game, who, room };
    if sees_a_room(&mut afar, who, room) {
        rooms::show(&mut afar, who, room, false);
    }
}

/// The game for the time of such a look. It gives nobody the world to change it, as it is no
/// [`Stage`](crate::telling::Stage): whoever only looks loses no light, comes to no place, and
/// starts nothing.
struct Afar<'a, G> {
    game: &'a mut G,
    who: CharacterId,
    room: RoomId,
}

impl<G: Eyes> View for Afar<'_, G> {
    fn world(&self) -> &World {
        self.game.world()
    }

    fn rank(&self, who: CharacterId) -> Rank {
        self.game.rank(who)
    }

    fn night(&self, room: RoomId) -> bool {
        self.game.night(room)
    }

    fn light(&self, room: RoomId) -> Light {
        let light = self.game.light(room);
        match room == self.room {
            true => self.world().light_by(self.who, light),
            false => light,
        }
    }

    fn stands(&self, who: CharacterId) -> Option<RoomId> {
        match who == self.who {
            true => Some(self.room),
            false => self.game.stands(who),
        }
    }
}

impl<G: Eyes> Chances for Afar<'_, G> {
    fn random(&mut self) -> &mut impl Random {
        self.game.random()
    }
}

impl<G: Eyes> Connections for Afar<'_, G> {
    fn attention(&self, who: CharacterId) -> Attention {
        self.game.attention(who)
    }

    fn sees_colors(&self, who: CharacterId) -> bool {
        self.game.sees_colors(who)
    }

    fn playing(&self) -> Vec<CharacterId> {
        self.game.playing()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        self.game.send(who, text);
    }

    fn watches(&self, who: CharacterId) -> bool {
        self.game.watches(who)
    }

    fn noticed(&mut self, who: CharacterId, what: Noticed) {
        self.game.noticed(who, what);
    }

    fn log(&mut self, text: &[u8]) {
        self.game.log(text);
    }
}

impl<G: Eyes> Pages for Afar<'_, G> {
    fn page(&mut self, who: CharacterId, text: &[u8]) {
        self.game.page(who, text);
    }
}

impl<G: Eyes> Eyes for Afar<'_, G> {
    fn face(&self, who: CharacterId) -> Face {
        self.game.face(who)
    }

    fn habits(&self, who: CharacterId) -> Habits {
        self.game.habits(who)
    }

    /// One reads a trail where one stands, and it does not end there.
    fn follow_trail(&mut self, _: CharacterId) {}
}

impl<G: Eyes> Sweeps for Afar<'_, G> {
    fn wake(&mut self, zone: ZoneNumber) {
        self.game.wake(zone);
    }
}
