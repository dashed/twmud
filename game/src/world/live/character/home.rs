//! Where somebody is at home, whether or not they have a save.

use super::super::{CharacterId, World};
use super::Who;
use crate::world::number::RoomNumber;

impl World {
    /// A shape shares its player's home. A borrowed monster keeps its own.
    /// Zero means no home, even when room zero exists.
    pub fn home_of(&self, body: CharacterId) -> Option<RoomNumber> {
        let town = match &self.character(self.whose(body))?.who {
            Who::Player(_, player) => player.home.as_saved(),
            Who::Monster(monster) | Who::Shape(monster) => monster.town,
        };
        (town != 0).then(|| RoomNumber(town.into()))
    }

    /// The number in `GET_HOME`, including zero to clear it.
    pub fn has_a_home(&mut self, body: CharacterId, room: i32) {
        let own = self.whose(body);
        let Some(character) = self.characters.get_mut(own) else {
            return;
        };
        match &mut character.who {
            Who::Player(_, player) => player.home.town = room,
            Who::Monster(monster) | Who::Shape(monster) => monster.town = room,
        }
    }

    pub fn is_at_home(&mut self, body: CharacterId, room: RoomNumber) {
        if let Ok(number) = i32::try_from(room.0) {
            self.has_a_home(body, number);
        }
    }

    pub fn is_at_home_here(&mut self, body: CharacterId) {
        let here = self.room_of(body).and_then(|room| self.room(room));
        if let Some(number) = here.map(|room| room.number()) {
            self.is_at_home(body, number);
        }
    }
}
