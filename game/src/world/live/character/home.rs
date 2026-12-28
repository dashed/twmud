//! Where somebody is at home, whether or not they have a save.

use super::super::{CharacterId, World};
use super::{Character, Who};
use crate::world::number::RoomNumber;

impl Character {
    /// The number each body has, including zero.
    pub(in super::super) fn town(&self) -> i32 {
        match &self.who {
            Who::Player(_, player) => player.home.as_saved(),
            Who::Monster(monster) | Who::Shape(monster) => monster.town,
        }
    }
}

impl World {
    /// A shape starts with its player's home. A borrowed monster keeps its own.
    /// Zero means no home, even when room zero exists.
    pub fn home_of(&self, body: CharacterId) -> Option<RoomNumber> {
        let town = self.character(body)?.town();
        (town != 0).then(|| RoomNumber(town.into()))
    }

    /// The number in `GET_HOME`, including zero to clear it.
    pub fn has_a_home(&mut self, body: CharacterId, room: i32) {
        let Some(character) = self.characters.get_mut(body) else {
            return;
        };
        match &mut character.who {
            Who::Player(_, player) => player.home.town = room,
            Who::Monster(monster) | Who::Shape(monster) => monster.town = room,
        }
    }

    /// SwitchStuff copies the number on entering, returning and saving.
    /// In between, a program can see either body in its own room.
    pub(in super::super) fn home_goes_along(&mut self, from: CharacterId, to: CharacterId) {
        if let Some(town) = self.character(from).map(Character::town) {
            self.has_a_home(to, town);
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
