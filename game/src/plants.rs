//! Plants grow in the wild, at three in the night and at eight in the evening: `GrowPlants` in utility.c.

use crate::newcomers::CannotMake;
use crate::random::Random;
use crate::telling::{Stage, Telling};
use crate::world::code::Sector;
use crate::world::flags::RoomFlags;
use crate::world::live::{ItemId, Place, Room, World};
use crate::world::number::{ItemNumber, RoomNumber};

/// What can grow, and in how many times it does so once.
const PLANTS: [(ItemNumber, i32); 32] = [
    (ItemNumber(8716), 28), // a few strands of nightshade
    (ItemNumber(8717), 12), // an eye of midnight
    (ItemNumber(8718), 12), // a clove of ginseng
    (ItemNumber(8719), 10), // a sprig of goosefoot
    (ItemNumber(8720), 20), // a reed
    (ItemNumber(8721), 12), // a stalk of hellebore
    (ItemNumber(8722), 8),  // a sprig of mistletoe
    (ItemNumber(8723), 22), // a bit of stoneweed
    (ItemNumber(8724), 18), // a piece of red cockscomb
    (ItemNumber(8725), 22), // a black lotus plant
    (ItemNumber(8726), 24), // a shoot of crimson weed
    (ItemNumber(8727), 24), // a few camphor leaves
    (ItemNumber(8728), 16), // a perfect silver rose
    (ItemNumber(8729), 10), // some juniper berries
    (ItemNumber(8730), 18), // some jewel weed leaves
    (ItemNumber(8731), 14), // a Fireweed plant
    (ItemNumber(8732), 14), // a Dogwood plant
    (ItemNumber(8733), 10), // a Ghost Orchid
    (ItemNumber(8734), 8),  // a dwarf clover
    (ItemNumber(8735), 16), // an ice plant
    (ItemNumber(8736), 16), // a swamp lily
    (ItemNumber(8737), 12), // some blue coral
    (ItemNumber(8738), 18), // a venus flytrap
    (ItemNumber(8739), 26), // a golden bell plant
    (ItemNumber(8740), 26), // a wild hibiscus
    (ItemNumber(8741), 26), // some english ivy
    (ItemNumber(8742), 26), // a sprig of ginger
    (ItemNumber(8743), 26), // a cattail stalk
    (ItemNumber(8751), 16), // a broken pine branch
    (ItemNumber(8752), 16), // a broken oak branch
    (ItemNumber(8753), 16), // a cherry wood branch
    (ItemNumber(8754), 16), // a bamboo stock
];

/// Whoever has a place for what grows.
pub trait Garden: Stage {
    /// A new one of this kind lies [in the wild](in_the_wild), where that is drawn once it is made.
    fn grows(&mut self, kind: ItemNumber) -> Result<ItemId, CannotMake>;
}

/// Each kind may grow, one after the other, and whoever is there reads of it.
pub fn grow(game: &mut impl Garden) {
    for (kind, times) in PLANTS {
        if game.random().number(1, times) != 1 {
            continue;
        }
        let grown = match game.grows(kind) {
            Ok(grown) => grown,
            Err(CannotMake::Missing(_)) => {
                game.log(format!("trying to grow non-existent plant: {}", kind.0).as_bytes());
                continue;
            }
            Err(CannotMake::Nowhere | CannotMake::Put(_)) => continue,
        };
        let world = game.world();
        let (Some(is), Some(Place::Room(room))) = (world.item(grown), world.place(grown)) else {
            continue;
        };
        let name = is.short_description.as_bytes().to_vec();
        let number = world.room(room).map_or(-1, |room| room.number().0);
        let text = [b"You notice ", &name[..], b" is in bloom in this area\r\n"].concat();
        game.tell_room(room, &text, &[]);
        let end = format!(" was just grown in room number {number}");
        game.log(&[&name[..], end.as_bytes()].concat());
    }
}

/// A room where plants grow, drawn from all numbers up to the highest until there is one. None if the
/// whole world has none: the server in C++ would look for it forever.
pub fn in_the_wild(world: &World, random: &mut impl Random) -> Option<Place> {
    let last = world.rooms().map(|(_, room)| room.number().0).max()?;
    let last = i32::try_from(last).ok()?;
    if !world.rooms().any(|(_, room)| is_wild(room)) {
        return None;
    }
    loop {
        let drawn = RoomNumber(random.number_range(0, last).into());
        let Some(id) = world.find_room(drawn) else {
            continue;
        };
        if world.room(id).is_some_and(is_wild) {
            return Some(Place::Room(id));
        }
    }
}

/// Nothing grows in the room with the number 0.
fn is_wild(room: &Room) -> bool {
    use Sector::{Field, Forest, Hills, Mountain};
    let closed = RoomFlags::DEATH
        .with(RoomFlags::IMMORT_RM)
        .with(RoomFlags::GOD_RM)
        .with(RoomFlags::BRUJAH_RM);
    let grows = matches!(room.sector.known(), Some(Field | Forest | Hills | Mountain));
    grows && !room.flags.has(closed) && room.number() != RoomNumber(0)
}
