//! Plants for spells grow wild, twice a day: `GrowPlants` in utility.c.

use crate::channels::log::{all_gods_read, the_file_has};
use crate::newcomers::{self, CannotMake, Making, Parts};
use crate::random::Random;
use crate::telling::Telling;
use crate::world::code::Sector;
use crate::world::flags::RoomFlags;
use crate::world::live::{ItemId, Missing, Place, RoomId, World};
use crate::world::number::{ItemNumber, RoomNumber};
use crate::world::template::Room;
use crate::world::text::Text;

/// What grows, and that one in so many does each time: herbs, and behind them the wood of four trees.
const PLANTS: [(i32, i32); 32] = [
    (8716, 28),
    (8717, 12),
    (8718, 12),
    (8719, 10),
    (8720, 20),
    (8721, 12),
    (8722, 8),
    (8723, 22),
    (8724, 18),
    (8725, 22),
    (8726, 24),
    (8727, 24),
    (8728, 16),
    (8729, 10),
    (8730, 18),
    (8731, 14),
    (8732, 14),
    (8733, 10),
    (8734, 8),
    (8735, 16),
    (8736, 16),
    (8737, 12),
    (8738, 18),
    (8739, 26),
    (8740, 26),
    (8741, 26),
    (8742, 26),
    (8743, 26),
    (8751, 16),
    (8752, 16),
    (8753, 16),
    (8754, 16),
];

/// One more plant in the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grown {
    pub room: RoomId,
    number: RoomNumber,
    what: Text,
}

impl Grown {
    fn of(plant: ItemId, world: &World) -> Option<Grown> {
        let Some(Place::Room(room)) = world.place(plant) else {
            return None;
        };
        Some(Grown {
            room,
            number: world.room(room)?.number(),
            what: world.item(plant)?.short_description.clone(),
        })
    }

    /// Whoever is there reads this.
    fn line(&self) -> Vec<u8> {
        let what = self.what.as_bytes();
        said(&[b"You notice ", what, b" is in bloom in this area\r\n"])
    }

    /// And this is for the log of the server.
    pub fn logged(&self) -> Vec<u8> {
        let room = format!(" was just grown in room number {}", self.number);
        said(&[self.what.as_bytes(), room.as_bytes()])
    }
}

/// `GrowPlants` has room for 150 bytes, including the final zero.
fn said(parts: &[&[u8]]) -> Vec<u8> {
    parts
        .iter()
        .flat_map(|part| part.iter().copied())
        .take(149)
        .collect()
}

pub type Harvest = Vec<Result<Grown, (ItemNumber, CannotMake)>>;

/// What happens when the hour for plants comes, in the order of `GrowPlants`. Each missing
/// kind is reported first by `make_object`, then by `GrowPlants` itself.
pub fn in_season(game: &mut impl Making) -> Harvest {
    let harvest = grow(&mut game.parts());
    for plant in &harvest {
        match plant {
            Ok(grown) => {
                game.tell_room(grown.room, &grown.line(), &[]);
                all_gods_read(game, &grown.logged());
            }
            Err((number, CannotMake::Missing(Missing::Unknown))) => {
                all_gods_read(game, &newcomers::missing_kind(*number));
                all_gods_read(
                    game,
                    &format!("trying to grow non-existent plant: {number}"),
                );
            }
            Err((number, why)) => {
                the_file_has(game, &format!("Plant {number} does not grow: {why:?}"));
            }
        }
    }
    harvest
}

/// Each of them may grow, somewhere in the wild. Of one that cannot this says why.
pub fn grow(parts: &mut Parts<'_, impl Random>) -> Harvest {
    let mut all = Vec::new();
    for (number, one_in) in PLANTS {
        if parts.random.number(1, one_in) != 1 {
            continue;
        }
        let kind = ItemNumber(number);
        let place = |world: &World, random: &mut _| somewhere(world, random).map(Place::Room);
        match newcomers::item_somewhere(kind, place, parts) {
            Ok(plant) => all.extend(Grown::of(plant, parts.world).map(Ok)),
            Err(why) => all.push(Err((kind, why))),
        }
    }
    all
}

/// A room where plants grow, each with the same luck. None if there is no such room: the C++ server
/// would look for one for ever.
fn somewhere(world: &World, random: &mut impl Random) -> Option<RoomId> {
    world.rooms().find(|(_, room)| is_wild(room))?;
    let last = i32::try_from(world.highest_room()?.0).unwrap_or(i32::MAX);
    loop {
        let number = RoomNumber(random.number_range(0, last).into());
        let id = world.find_room(number);
        if let Some(id) = id.filter(|id| world.room(*id).is_some_and(is_wild)) {
            return Some(id);
        }
    }
}

/// The C++ code speaks of deserts as well, but leaves them out. Room 0 is the void, where nothing grows.
fn is_wild(room: &Room) -> bool {
    use Sector::*;
    let open = matches!(room.sector.known(), Some(Field | Forest | Hills | Mountain));
    let closed = [
        RoomFlags::DEATH,
        RoomFlags::IMMORT_RM,
        RoomFlags::GOD_RM,
        RoomFlags::BRUJAH_RM,
    ];
    let is_void = room.number().0 == 0;
    open && !is_void && !closed.iter().any(|flag| room.flags.has(*flag))
}
