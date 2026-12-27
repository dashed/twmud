//! The gangway and the crew at the pier in weather.c. The calendar decides when they come.

use crate::calendar::hour::{AtPier, Pirates};
use crate::movement::come_into;
use crate::newcomers::{self, Making};
use crate::world::live::World;
use crate::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber};
use crate::world::template::Exit;
use crate::zones::Sweeps;

const PIER: RoomNumber = RoomNumber(Pirates::PIER as i64);

/// Both ends of the gangway have to be there when the ship comes.
pub fn can_land(world: &World, ship: Pirates) -> bool {
    world.find_room(PIER).is_some() && world.find_room(RoomNumber(ship.ship().into())).is_some()
}

/// Look the pier up each time. It can go while the ship is in town.
pub fn happens(game: &mut (impl Making + Sweeps), event: AtPier) {
    match event {
        AtPier::Ship(ship) => {
            let Some(pier) = game.world().find_room(PIER) else {
                return;
            };
            let exit = ship.map(|kind| Exit {
                description: Default::default(),
                keyword: Default::default(),
                flags: Default::default(),
                key: ItemNumber::NONE,
                to: RoomNumber(kind.ship().into()),
            });
            if let Some(room) = game.world_mut().room_mut(pier) {
                room.exits[Direction::East] = exit;
            }
        }
        AtPier::Pirate => {
            let Some(pier) = game.world().find_room_or_void(PIER) else {
                return;
            };
            let kind = MonsterNumber(Pirates::MONSTER);
            if let Some(who) = newcomers::monster_or_log(game, kind) {
                // A monster need not wake a zone.
                let _ = come_into(game, who, pier);
            }
        }
    }
}
