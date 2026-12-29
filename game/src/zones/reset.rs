//! What a reset of a zone does: `reset_zone` in db.world.c.
//!
//! The commands of the zone are carried out one after the other. Some depend on whether an earlier
//! one did something, most often what a monster gets on whether that monster came.
//!
//! Each step does what comes next in the [`World`], and gives back what the rest of the game has to
//! do about it before the reset goes on. That may be anything: also to end the monster that has just
//! come. What the zone still had for them then goes to nobody.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::limit::{is_item_wanted, is_monster_wanted};
use crate::newcomers::{self, Parts};
use crate::random::Random;
use crate::slot::Slot;
use crate::world::flags::{DoorFlags, MonsterFlags};
use crate::world::live::{CharacterId, Charm, Entered, ItemId, Kind, Place, RoomId, World};
use crate::world::number::{ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use crate::world::template::{Action, Command};

/// Whether the server has just started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// It has: what is unique comes only now.
    First,
    Later,
}

/// What the rest of the game has to do before the reset goes on.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Event {
    /// Now the commands of this zone begin.
    Begins(ZoneNumber, Start),
    /// Somebody new, who is nowhere yet: what a special procedure does at the start comes now.
    Made(CharacterId),
    /// The last one who was made is in their room, before everybody who was there.
    Arrived(CharacterId, Entered),
    /// The last one who came follows this leader, and is under their charm. Whoever is there sees
    /// it.
    Follows {
        follower: CharacterId,
        leader: CharacterId,
    },
    /// A monster has put on something, and what that gives counts from now on.
    Worn {
        by: CharacterId,
        slot: Slot,
        item: ItemId,
    },
    /// It does not suit their alignment: they are zapped, and it lies in the room.
    Zapped { who: CharacterId, item: ItemId },
    /// For the log.
    Complaint(Complaint),
}

/// A command that cannot be carried out, as whoever wrote it should know. [`fmt::Display`] is what
/// the server logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Complaint {
    MonsterWithoutRoom(RoomNumber),
    ItemWithoutRoom(RoomNumber),
    DoorWithoutRoom(RoomNumber),
    /// The number is that of the exit in the file.
    NoSuchDoor(RoomNumber, i32),
    NoLeader(MonsterNumber),
    NoContainer(ItemNumber),
    NobodyToGive(ItemNumber),
    NobodyToWear(ItemNumber, i32),
    NobodyToHate(i32, i32),
    NobodyToFear(i32, i32),
    /// The number is not that of a place on the body.
    NoSuchSlot {
        only_after: i8,
        item: ItemNumber,
        limit: i32,
        at: i32,
    },
    SlotTaken(MonsterNumber, Slot),
    Unknown(ZoneNumber, usize),
}

impl fmt::Display for Complaint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Complaint::*;
        match self {
            MonsterWithoutRoom(room) => write!(f, "Loading mob in non-existent room: #{room}"),
            ItemWithoutRoom(room) => write!(f, "Loading object in nonexistent room #{room}"),
            DoorWithoutRoom(room) => write!(f, "Setting door in non-existent room: {room}"),
            NoSuchDoor(room, exit) => {
                write!(f, "Setting non existent door in room: {room},{exit}")
            }
            NoLeader(monster) => write!(f, "Loading charmed with no master: #{monster}"),
            NoContainer(item) => write!(f, "No object #{item} for new object"),
            NobodyToGive(item) => write!(f, "No mob to give #{item} to"),
            NobodyToWear(item, at) => write!(f, "Nobody equipped with {item} ({at})"),
            NobodyToHate(what, which) => write!(f, "Nobody gets a hatred! ({what}, {which})"),
            NobodyToFear(what, which) => write!(f, "Nobody gets a fear! ({what}, {which})"),
            NoSuchSlot {
                only_after,
                item,
                limit,
                at,
            } => write!(f, "Cannot equip object: E {only_after} {item} {limit} {at}"),
            SlotTaken(monster, slot) => write!(
                f,
                "Error in zone file: mob {monster} equips location {} more than once",
                slot.number()
            ),
            Unknown(zone, command) => {
                write!(f, "Undefd cmd in reset table; zone {zone} cmd {command}.")
            }
        }
    }
}

/// What is left of a command that takes more than one step.
#[derive(Clone, Copy, Debug)]
enum Rest {
    /// All of it.
    Everything,
    Nothing,
    /// The new monster goes to its room, and is under the charm of this leader.
    Enters {
        room: RoomId,
        charm: Option<(CharacterId, MonsterFlags)>,
    },
    Follows(CharacterId, MonsterFlags),
}

/// A reset that is going on. [`Zones`](super::Zones) has it until it is over.
#[derive(Debug)]
pub(super) struct Reset {
    zone: ZoneNumber,
    start: Start,
    /// For this reset only, these items have not reached enters_world.
    waiting: BTreeMap<ItemNumber, BTreeSet<ItemId>>,
    /// Of each command so far, whether it did something.
    worked: Vec<bool>,
    rest: Rest,
    /// Who came last, and gets what comes next. They stay the last also when the next monster does
    /// not come.
    newest: Option<CharacterId>,
    /// The last that came by a command for a monster of its own.
    leader: Option<CharacterId>,
}

impl Reset {
    pub(super) fn new(zone: ZoneNumber, start: Start) -> Reset {
        Reset {
            zone,
            start,
            waiting: BTreeMap::new(),
            worked: Vec::new(),
            rest: Rest::Everything,
            newest: None,
            leader: None,
        }
    }

    pub(super) fn defer_inventory(&mut self, world: &World, who: CharacterId) {
        for (item, number) in world.unpacked(who) {
            self.waiting.entry(number).or_default().insert(item);
        }
    }

    pub(super) fn zone(&self) -> ZoneNumber {
        self.zone
    }

    /// The next step, and what is to be done about it. None: the reset is over.
    pub(super) fn advance(&mut self, parts: &mut Parts<'_, impl Random>) -> Option<Event> {
        loop {
            let event = match std::mem::replace(&mut self.rest, Rest::Nothing) {
                Rest::Everything => Some(Event::Begins(self.zone, self.start)),
                Rest::Nothing => {
                    let zone = parts.world.zones().get(usize::from(self.zone.0))?;
                    let command = *zone.commands.get(self.worked.len())?;
                    let (worked, event) = if self.is_wanted(command) {
                        self.carry_out(command, parts)
                    } else {
                        (false, None)
                    };
                    self.worked.push(worked);
                    event
                }
                Rest::Enters { room, charm } => self.enters(room, charm, parts.world),
                Rest::Follows(leader, flags) => self.follows(leader, flags, parts.world),
            };
            if event.is_some() {
                return event;
            }
        }
    }

    /// Whether the command that it depends on did something.
    fn is_wanted(&self, command: Command) -> bool {
        match usize::try_from(command.only_after) {
            Err(_) | Ok(0) => true,
            Ok(back) => {
                let before = self.worked.len().checked_sub(back);
                before.is_some_and(|before| self.worked[before])
            }
        }
    }

    /// Does a command, or the first step of it, and says whether it did something.
    fn carry_out(
        &mut self,
        command: Command,
        parts: &mut Parts<'_, impl Random>,
    ) -> (bool, Option<Event>) {
        let complain = |complaint| (false, Some(Event::Complaint(complaint)));
        let world = &mut *parts.world;
        let newest = self.newest.filter(|who| world.character(*who).is_some());
        match command.action {
            Action::Monster {
                monster,
                limit,
                room,
            } => {
                let Some(room) = world.find_room(room) else {
                    return complain(Complaint::MonsterWithoutRoom(room));
                };
                let Some(count) = world.number_for_reset(monster) else {
                    return (false, None);
                };
                if !is_monster_wanted(limit, count) {
                    self.leader = None;
                    return (false, None);
                }
                let made = self.make(monster, parts);
                self.leader = self.newest;
                self.rest = Rest::Enters { room, charm: None };
                (made.is_some(), made)
            }
            Action::Follower {
                monster,
                limit,
                flags,
            } => {
                let leader = self.leader.and_then(|who| Some((who, world.room_of(who)?)));
                let Some((leader, room)) = leader else {
                    return complain(Complaint::NoLeader(known_monster(world, monster)));
                };
                let count = world.number_for_reset(monster);
                if !count.is_some_and(|count| is_monster_wanted(limit, count)) {
                    return (false, None);
                }
                let made = self.make(monster, parts);
                let charm = Some((leader, flags));
                self.rest = Rest::Enters { room, charm };
                (made.is_some(), made)
            }
            Action::Item { item, limit, room } => match world.find_room(room) {
                None => complain(Complaint::ItemWithoutRoom(room)),
                Some(room) => {
                    let place = Place::Room(room);
                    let made = self.item(item, limit, place, parts);
                    (made.is_some(), None)
                }
            },
            Action::Put { item, limit, into } => {
                if world.item_kinds().find(item).is_none()
                    || world.item_kinds().find(into).is_none()
                {
                    return (false, None);
                }
                let Ok(container) = world.newest_item(into) else {
                    newcomers::item_for_nobody(item, parts);
                    return complain(Complaint::NoContainer(into));
                };
                let place = Place::Inside(container);
                let made = self.item(item, limit, place, parts);
                (made.is_some(), None)
            }
            Action::Give { item, limit } => match newest {
                None => complain(Complaint::NobodyToGive(known_item(world, item))),
                Some(who) => {
                    let place = Place::Carried(who);
                    let made = self.item(item, limit, place, parts);
                    (made.is_some(), None)
                }
            },
            Action::Equip { item, limit, at } => {
                let Some(who) = newest else {
                    return complain(Complaint::NobodyToWear(known_item(world, item), at));
                };
                if world.item_kinds().find(item).is_none() {
                    return (false, None);
                }
                let slot = usize::try_from(at).ok().and_then(Slot::from_number);
                let Some(slot) = slot else {
                    return complain(Complaint::NoSuchSlot {
                        only_after: command.only_after,
                        item,
                        limit,
                        at,
                    });
                };
                if world.worn(who, slot).is_some() {
                    let kind = world.character(who).map(|who| who.kind());
                    let Some(Kind::Monster(monster)) = kind else {
                        return (false, None);
                    };
                    return complain(Complaint::SlotTaken(monster, slot));
                }
                let hands = Place::Carried(who);
                match self.item(item, limit, hands, parts) {
                    None => (false, None),
                    Some(item) => (true, wear(who, slot, item, parts.world)),
                }
            }
            Action::Door { room, exit, state } => {
                let Some(id) = world.find_room(room) else {
                    return complain(Complaint::DoorWithoutRoom(room));
                };
                let door = command.action.door().map(|(_, direction)| direction);
                let there = world.room_mut(id).zip(door);
                let exit_there = there.and_then(|(room, door)| room.exits[door].as_mut());
                let Some(exit) = exit_there else {
                    return complain(Complaint::NoSuchDoor(room, exit));
                };
                exit.flags = with_state(exit.flags, state);
                (true, None)
            }
            Action::TakeAway { item, room } => {
                if let Some(room) = world.find_room(room)
                    && let Some(item) = world.item_of_kind_at(item, Place::Room(room))
                {
                    world.remove_item(item);
                }
                (true, None)
            }
            Action::Chance { percent } => (parts.random.number(0, 99) < percent, None),
            Action::Limit { .. } => (true, None),
            Action::Hate { what, which } => match newest {
                Some(who) => (world.learns_to_hate(who, what, which), None),
                None => complain(Complaint::NobodyToHate(what, which)),
            },
            Action::Fear { what, which } => match newest {
                Some(who) => (world.learns_to_fear(who, what, which), None),
                None => complain(Complaint::NobodyToFear(what, which)),
            },
            Action::Unknown { .. } => complain(Complaint::Unknown(self.zone, self.worked.len())),
        }
    }

    /// A new monster, who gets what the next commands have for one.
    fn make(
        &mut self,
        monster: MonsterNumber,
        parts: &mut Parts<'_, impl Random>,
    ) -> Option<Event> {
        let who = newcomers::monster(monster, parts).ok()?;
        self.newest = Some(who);
        Some(Event::Made(who))
    }

    fn enters(
        &mut self,
        room: RoomId,
        charm: Option<(CharacterId, MonsterFlags)>,
        world: &mut World,
    ) -> Option<Event> {
        let who = self.newest?;
        let entered = world.enter(who, room).ok()?;
        if let Some((leader, flags)) = charm {
            self.rest = Rest::Follows(leader, flags);
        }
        Some(Event::Arrived(who, entered))
    }

    fn follows(
        &mut self,
        leader: CharacterId,
        flags: MonsterFlags,
        world: &mut World,
    ) -> Option<Event> {
        let follower = self.newest?;
        world.charm(follower, leader, Charm::ForGood).ok()?;
        world.takes_on(follower, flags);
        Some(Event::Follows { follower, leader })
    }

    /// A new item at this place, if there are not too many of its kind with it.
    fn item(
        &self,
        number: ItemNumber,
        limit: i32,
        place: Place,
        parts: &mut Parts<'_, impl Random>,
    ) -> Option<ItemId> {
        let id = newcomers::item(number, place, parts).ok()?;
        let world = &mut *parts.world;
        let item = world.item(id)?;
        // A step can run other code. Never subtract an item that has gone,
        // even if another of the same kind has appeared in the meantime.
        let waiting = self
            .waiting
            .get(&number)
            .into_iter()
            .flatten()
            .filter(|item| world.item(**item).is_some())
            .count();
        let count = world.item_count(number)?.before_entry(waiting);
        if is_item_wanted(
            limit,
            count,
            self.start,
            item.kind,
            item.level,
            parts.random,
        ) {
            Some(id)
        } else {
            world.remove_item(id);
            None
        }
    }
}

/// The number, or that of none if no file describes such a monster. The log has no other then.
fn known_monster(world: &World, monster: MonsterNumber) -> MonsterNumber {
    let known = world.monster_kinds().find(monster).is_some();
    if known { monster } else { MonsterNumber(-1) }
}

fn known_item(world: &World, item: ItemNumber) -> ItemNumber {
    let known = world.item_kinds().find(item).is_some();
    if known { item } else { ItemNumber::NONE }
}

/// The monster puts on what they carry, or is zapped: `equip_char`.
fn wear(who: CharacterId, slot: Slot, item: ItemId, world: &mut World) -> Option<Event> {
    let alignment = world.character(who)?.traits().alignment;
    if world.item(item)?.suits(alignment) {
        world.put(item, Place::Worn(who, slot)).ok()?;
        Some(Event::Worn {
            by: who,
            slot,
            item,
        })
    } else {
        world.put(item, Place::Room(world.room_of(who)?)).ok()?;
        Some(Event::Zapped { who, item })
    }
}

/// What a door is like after a command for it. Many commands of the world have another number than
/// these three, and leave the door as it is.
fn with_state(flags: DoorFlags, state: i32) -> DoorFlags {
    match state {
        0 => flags.without(DoorFlags::LOCKED.with(DoorFlags::CLOSED)),
        1 => flags.with(DoorFlags::CLOSED).without(DoorFlags::LOCKED),
        2 => flags.with(DoorFlags::LOCKED.with(DoorFlags::CLOSED)),
        _ => flags,
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// The D command in reset_zone changes only EX_CLOSED and EX_LOCKED.
    /// Old files also give states that mean no change.
    fn door(change: impl FnOnce(DoorFlags, i32) -> DoorFlags) {
        let before = DoorFlags(kani::any());
        let state: i32 = kani::any();
        kani::cover!(state == 0 && before.0 & 6 == 6, "open a locked door");
        kani::cover!(state == 1 && before.0 & 4 != 0, "unlock without opening");
        kani::cover!(state == 2 && before.0 & 8 != 0, "lock a secret door");
        kani::cover!(state < 0, "a negative state");
        kani::cover!(state > 2, "an unknown positive state");
        let bits = match state {
            0 => 0,
            1 => 2,
            2 => 6,
            _ => before.0 & 6,
        };
        let after = change(before, state);
        assert!(after.0 & 6 == bits);
        assert!((after.0 ^ before.0) & !6 == 0);
    }

    #[kani::proof]
    fn resetting_a_door_changes_only_its_lock_and_closure() {
        door(with_state);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_secret_door_shown_when_locked_is_noticed() {
        door(|flags, state| {
            let reset = with_state(flags, state);
            if state == 2 {
                reset.without(DoorFlags::SECRET)
            } else {
                reset
            }
        });
    }
}
