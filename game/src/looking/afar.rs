//! A look into another room, and what is done there from here.

use super::{Eyes, rooms, sees_a_room};
use crate::calendar::{Clock, UnixTime};
use crate::channels::entry::LogLine;
use crate::random::{Chances, Random};
use crate::sight::View;
use crate::telling::{Act, Attention, Connections, Noticed, Pages, Telling, To};
use crate::world::live::{CharacterId, Light, RoomId, World};
use crate::world::number::ZoneNumber;
use crate::zones::{Sweeps, wake_for};

/// Somebody looks around in another room as if they stood there: through a door, by scrying, or in a
/// mirror. A light that they carry shows it. `look_from_afar` in `act.info.c`.
pub fn look_from_afar(game: &mut impl Eyes, who: CharacterId, room: RoomId) {
    wake_for(game, who, room);
    let mut afar = Afar { game, who, room };
    if afar.attention(who) == Attention::Away {
        return;
    }
    if sees_a_room(&mut afar, who, room) {
        rooms::show(&mut afar, who, room, false);
    }
}

/// Those in another room read of this as if whoever does it stood there. `Visit` in the C++ server.
pub fn act_from_afar(game: &mut impl Eyes, room: RoomId, act: &Act) {
    let who = act.actor;
    wake_for(game, who, room);
    Afar { game, who, room }.act(act, To::Room);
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

    fn keep(&mut self, line: LogLine<'_>) {
        self.game.keep(line);
    }
}

impl<G: Eyes> Pages for Afar<'_, G> {
    fn page(&mut self, who: CharacterId, text: &[u8]) {
        self.game.page(who, text);
    }
}

impl<G: Eyes> Clock for Afar<'_, G> {
    fn now(&self) -> UnixTime {
        self.game.now()
    }
}

impl<G: Eyes> Eyes for Afar<'_, G> {
    /// One reads a trail where one stands, and it does not end there.
    fn follow_trail(&mut self, _: CharacterId) {}
}

impl<G: Eyes> Sweeps for Afar<'_, G> {
    fn wake(&mut self, zone: ZoneNumber) {
        self.game.wake(zone);
    }
}
