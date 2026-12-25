//! Where all things are in a small land, for the commands that move them: what the C++ server says
//! (`drive/things.h`), and the same in the world of `game`.

use game::carrying::{self, Handling};
use game::presence::Saves;
use game::program::Handled;
use game::random::Random;
use game::sight::View;
use game::slot::Slot;
use game::telling::Making;
use game::world::live::money::Purse;
use game::world::live::{CharacterId, ItemId, Place, World};
use game::world::number::RoomNumber;

use crate::telling::{Event, Ours, Server};

/// What lies in each room, what each character carries, what they wear from the first slot to the last,
/// and what is in each item, each from the first to the last. What is new is -1 minus the first of its
/// values, which for a pile are the coins.
pub type Stores = [Vec<Vec<i64>>; 4];

/// Where the bodies of those wait who are in another one. Nobody is saved there.
const STORE: RoomNumber = RoomNumber(3);

impl Server {
    /// Whoever plays can be saved from here on.
    pub fn has_a_disk(&mut self) {
        self.0.tell("disk 1");
    }

    pub fn stores(&mut self) -> Stores {
        serde_json::from_str(&self.0.ask("stores")).expect("four lists of lists")
    }
}

impl Making for Ours<'_> {
    fn parts(&mut self) -> (&mut World, &mut impl Random) {
        (&mut self.land.world, &mut self.random)
    }
}

impl Saves for Ours<'_> {
    fn saves(&mut self, who: CharacterId) {
        let world = self.world();
        let room = world.room_of(who).and_then(|room| world.room(room));
        let waits = room.is_some_and(|room| room.number() == STORE);
        if let Some(own) = world.player_in(who).filter(|_| !waits) {
            let own = self.land.number(own);
            self.events.push(Event::Saved(own, false));
        }
    }
}

/// There are no traps in a land, and no programs of things.
impl carrying::Scene for Ours<'_> {
    fn springs(&mut self, _: CharacterId, _: ItemId) -> bool {
        false
    }
}

impl Handling for Ours<'_> {
    fn handled(&mut self, _: CharacterId, _: ItemId, _: Handled) {}
}

impl Ours<'_> {
    pub fn stores(&self) -> Stores {
        let world = self.world();
        let which = |item: ItemId| {
            let known = self.land.items.iter().position(|one| *one == item);
            let coins = || {
                let first = || world.item(item).expect("it is there").values[0].into();
                -1 - world.gold_in(Purse::Pile(item)).unwrap_or_else(first)
            };
            known.map_or_else(coins, |n| n as i64)
        };
        let all = |place| world.items_in(place).map(which).collect::<Vec<_>>();
        let (rooms, characters) = (self.land.rooms.iter(), self.land.characters.iter());
        let worn = |who: &CharacterId| {
            let worn = Slot::ALL.iter().filter_map(|slot| world.worn(*who, *slot));
            worn.map(which).collect()
        };
        [
            rooms.map(|room| all(Place::Room(*room))).collect(),
            characters
                .clone()
                .map(|who| all(Place::Carried(*who)))
                .collect(),
            characters.map(worn).collect(),
            self.land
                .items
                .iter()
                .map(|item| all(Place::Inside(*item)))
                .collect(),
        ]
    }
}
