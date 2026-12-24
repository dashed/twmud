//! Clearing a zone that nobody plays in: `clean_one_room` in db.world.c.

use crate::world::live::{Character, CharacterId, ItemId, Place, RoomId, World};
use crate::world::number::{RoomNumber, ZoneNumber};

/// What the caller has to do before it goes on: until it is done, it is asked for again. Only
/// [`Event::Banishes`] is asked for once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Event {
    /// Whoever is there reads "The world is cleaner."
    Cleans(RoomId),
    /// This monster goes for good, with all that it has: `purge_char`. Whoever follows it, or whom it
    /// follows, reads that this ends.
    Ends(CharacterId),
    /// This item goes for good, with all that is in it.
    Removes(ItemId),
    /// Somebody is still there and goes to the void, room 0: a player without a connection, maybe in
    /// the shape of a monster. That can open the zone of the void, and whoever comes from there to
    /// the room at that moment goes back with them. If they cannot go, because the void is in the zone
    /// that is swept, they stay, and the zone is reset around them.
    Banishes(CharacterId),
}

/// What is next in a room. What has been done is not done again there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Tell,
    Monsters,
    Items,
    People,
}

/// The rooms that are still to be cleared. [`Zones`](super::Zones) has it until it is over.
#[derive(Debug)]
pub(super) struct Sweep {
    zone: ZoneNumber,
    /// The next one is the last here.
    rooms: Vec<RoomId>,
    next: Next,
    /// Who had to go. So the sweep ends, whoever stays.
    banished: Vec<CharacterId>,
}

impl Sweep {
    pub(super) fn new(zone: ZoneNumber, world: &World) -> Sweep {
        // The void stays as it is.
        let rooms = world.rooms().filter(|(_, room)| {
            let number = room.number();
            room.zone == zone && number != RoomNumber(0)
        });
        let mut rooms: Vec<_> = rooms.map(|(id, _)| id).collect();
        rooms.reverse();
        let next = Next::Tell;
        Sweep {
            zone,
            rooms,
            next,
            banished: Vec::new(),
        }
    }

    pub(super) fn zone(&self) -> ZoneNumber {
        self.zone
    }

    pub(super) fn advance(&mut self, world: &World) -> Option<Event> {
        loop {
            let room = *self.rooms.last()?;
            let (event, then) = match self.next {
                Next::Tell => {
                    self.next = Next::Monsters;
                    return Some(Event::Cleans(room));
                }
                Next::Monsters => {
                    let monster = world.people(room).find(|who| !is_player(*who, world));
                    (monster.map(Event::Ends), Next::Items)
                }
                Next::Items => {
                    let item = world.items_in(Place::Room(room)).next();
                    (item.map(Event::Removes), Next::People)
                }
                Next::People => {
                    let who = world.people(room).find(|who| !self.banished.contains(who));
                    match who {
                        Some(who) => self.banished.push(who),
                        None => drop(self.rooms.pop()),
                    }
                    (who.map(Event::Banishes), Next::Tell)
                }
            };
            if event.is_some() {
                return event;
            }
            self.next = then;
        }
    }
}

fn is_player(who: CharacterId, world: &World) -> bool {
    world.character(who).is_some_and(Character::is_player)
}
