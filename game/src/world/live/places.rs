//! Who and what is where: the one part of the [`World`] that says it, for both directions.
//!
//! A character is in one room or in none, may follow a leader and may ride a mount. An item is in
//! one [`Place`] or in none. The C++ server keeps each of these twice, as a pointer from here and
//! a list there, and besides that a sum of what everybody carries and what every container holds.
//! Here each is written down once, in a [`Within`], and lists, weights and light are asked of it.
//! So nothing can be in two places, in a list that it does not know of, or still weigh on somebody
//! after it is gone. That leaves four things that could be written down and make no sense: an item
//! in itself, two things in one slot, somebody who follows or rides themselves, over any number of
//! others, and a handle of somebody or something that is gone. The world refuses each of them.
//!
//! In every list whoever came last is first, as in the C++ server: `2.sword` is the sword that
//! came before the last one.
//!
//! `spec/places.spock` and `spec/company.spock` say what must hold, and conformance/ compares this
//! with them and with the C++ server.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::super::code::ItemKind;
use super::super::flags::{AffectFlags, RoomFlags};
use super::super::number::ZoneNumber;
use super::{CharacterId, ItemId, Kind, RoomId, World};

/// Where on the body something is worn. The numbers are in the world's files, and the order is the
/// one in which `equipment` lists what somebody wears.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Slot {
    Light,
    RightFinger,
    LeftFinger,
    FirstNeck,
    SecondNeck,
    Body,
    Head,
    Legs,
    Feet,
    Hands,
    Arms,
    Shield,
    About,
    Waist,
    RightWrist,
    LeftWrist,
    Wielded,
    Held,
    /// What a bow is loaded with.
    Loaded,
}

impl Slot {
    pub const ALL: [Slot; 19] = [
        Slot::Light,
        Slot::RightFinger,
        Slot::LeftFinger,
        Slot::FirstNeck,
        Slot::SecondNeck,
        Slot::Body,
        Slot::Head,
        Slot::Legs,
        Slot::Feet,
        Slot::Hands,
        Slot::Arms,
        Slot::Shield,
        Slot::About,
        Slot::Waist,
        Slot::RightWrist,
        Slot::LeftWrist,
        Slot::Wielded,
        Slot::Held,
        Slot::Loaded,
    ];

    pub fn from_number(number: usize) -> Option<Slot> {
        Slot::ALL.get(number).copied()
    }

    pub fn number(self) -> usize {
        self as usize
    }
}

/// Where an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// On the floor.
    Room(RoomId),
    Carried(CharacterId),
    Worn(CharacterId, Slot),
    Inside(ItemId),
}

/// A handle whose room, character or item is not there any more. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gone;

/// Why an item stays where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotPut {
    /// The item, or the place, is not there any more.
    Gone,
    /// It would be in itself, or in something that is in it.
    InItself,
    /// Something else is worn there.
    SlotTaken,
}

/// Why somebody follows whom they followed before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotFollow {
    /// One of the two is not there any more.
    Gone,
    /// They would follow themselves, over any number of others.
    Circle,
}

/// Why somebody cannot mount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotMount {
    /// One of the two is not there any more.
    Gone,
    /// The rider sits on a mount already.
    Riding,
    /// Somebody else sits on the mount.
    Ridden,
    /// The mount sits on the rider, or on somebody who does.
    Circle,
}

/// What a character gives to the room, by a light or by magic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glow {
    None,
    Light,
    /// Continual darkness.
    Dark,
}

/// What there is to see by in a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Light {
    /// The room is dark at any hour.
    pub always_dark: bool,
    /// Neither sun nor moon reaches it now: `dark` of the server's room.
    pub night: bool,
    /// Somebody gives light: [`World::is_lit`].
    pub lit: bool,
}

impl Light {
    /// Whether one sees who is there, and the room itself: `IS_DARK` of the server is the opposite.
    pub fn shows_people(self) -> bool {
        self.lit || !(self.always_dark || self.night)
    }

    /// Whether one sees what lies there: `IS_LIGHT`. By day that is so in a room that is always
    /// dark, too, where nobody is seen.
    pub fn shows_items(self) -> bool {
        self.lit || !(self.always_dark && self.night)
    }
}

/// What somebody who is gone leaves behind.
#[must_use = "somebody has to see to each of these"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    /// What they carried, then what they wore, each with all that is in it. They are in the world,
    /// but nowhere: whoever took the character away has to put them somewhere or end them.
    pub items: Vec<ItemId>,
    /// They follow nobody now, and are no longer charmed.
    pub followers: Vec<CharacterId>,
    /// They sit on nothing now, and stand.
    pub rider: Option<CharacterId>,
}

/// Who is with whom: each member with one holder or with none, and the members of a holder from the
/// last who came to the first.
#[derive(Clone, Debug)]
struct Within<M, H> {
    /// The holder, and which arrival this was.
    holders: BTreeMap<M, (H, u64)>,
    /// The same from the other end.
    members: BTreeMap<(H, Reverse<u64>), M>,
    arrivals: u64,
}

impl<M, H> Default for Within<M, H> {
    fn default() -> Self {
        Within {
            holders: BTreeMap::new(),
            members: BTreeMap::new(),
            arrivals: 0,
        }
    }
}

impl<M: Copy + Ord, H: Copy + Ord> Within<M, H> {
    fn holder(&self, member: M) -> Option<H> {
        self.holders.get(&member).map(|(holder, _)| *holder)
    }

    fn members(&self, holder: H) -> impl Iterator<Item = M> {
        let all = (holder, Reverse(u64::MAX))..=(holder, Reverse(0));
        self.members.range(all).map(|(_, member)| *member)
    }

    /// Takes the member away from where it was, also if that is the same holder.
    fn insert(&mut self, member: M, holder: H) -> Option<H> {
        let before = self.remove(member);
        self.arrivals += 1;
        self.holders.insert(member, (holder, self.arrivals));
        self.members
            .insert((holder, Reverse(self.arrivals)), member);
        before
    }

    fn remove(&mut self, member: M) -> Option<H> {
        let (holder, arrival) = self.holders.remove(&member)?;
        self.members.remove(&(holder, Reverse(arrival)));
        Some(holder)
    }

    /// Takes away all that a holder has.
    fn clear(&mut self, holder: H) -> Vec<M> {
        let members: Vec<_> = self.members(holder).collect();
        for member in &members {
            self.remove(*member);
        }
        members
    }

    /// Whether both ends say the same, of nobody but those who are there.
    fn check(&self, member: impl Fn(M) -> bool, holder: impl Fn(H) -> bool) -> bool {
        let both = self.holders.iter().all(|(one, (by, arrival))| {
            let other = self.members.get(&(*by, Reverse(*arrival)));
            other == Some(one) && *arrival <= self.arrivals && member(*one) && holder(*by)
        });
        both && self.holders.len() == self.members.len()
    }
}

impl<M: Copy + Ord> Within<M, M> {
    /// Whether `member` is `holder`, or with somebody who is with `holder`, over any number.
    fn leads_to(&self, member: M, holder: M) -> bool {
        let mut chain = std::iter::successors(Some(member), |m| self.holder(*m));
        chain.any(|m| m == holder)
    }
}

/// See the head of this module.
#[derive(Clone, Debug, Default)]
pub(super) struct Places {
    people: Within<CharacterId, RoomId>,
    /// By leader.
    followers: Within<CharacterId, CharacterId>,
    /// By mount, which has one rider at most.
    riders: Within<CharacterId, CharacterId>,
    items: Within<ItemId, Place>,
}

/// Where the characters are, and with whom.
impl World {
    pub fn room_of(&self, character: CharacterId) -> Option<RoomId> {
        self.places.people.holder(character)
    }

    pub fn people(&self, room: RoomId) -> impl Iterator<Item = CharacterId> {
        self.places.people.members(room)
    }

    /// The character comes into the room, and is the first of those there, also if they were there
    /// before. Says where they were.
    pub fn enter(&mut self, character: CharacterId, room: RoomId) -> Result<Option<RoomId>, Gone> {
        self.character(character).ok_or(Gone)?;
        self.room(room).ok_or(Gone)?;
        Ok(self.places.people.insert(character, room))
    }

    /// The character is in no room any more. Whom they follow and what they ride stays.
    pub fn leave(&mut self, character: CharacterId) -> Option<RoomId> {
        self.places.people.remove(character)
    }

    /// The players in the rooms of a zone. The server asks of those who are playing alone, which
    /// whoever has the connections knows: `is_empty`.
    pub fn players_in(&self, zone: ZoneNumber) -> impl Iterator<Item = CharacterId> {
        let players = self
            .characters()
            .filter(|(_, one)| one.kind() == Kind::Player);
        let there = move |id: &CharacterId| {
            let room = self.room_of(*id).and_then(|room| self.room(room));
            room.is_some_and(|room| room.zone == zone)
        };
        players.map(|(id, _)| id).filter(there)
    }

    pub fn leader(&self, character: CharacterId) -> Option<CharacterId> {
        self.places.followers.holder(character)
    }

    pub fn followers(&self, leader: CharacterId) -> impl Iterator<Item = CharacterId> {
        self.places.followers.members(leader)
    }

    /// The character follows this leader, and nobody else any more. Says whom they followed.
    pub fn follow(
        &mut self,
        character: CharacterId,
        leader: CharacterId,
    ) -> Result<Option<CharacterId>, CannotFollow> {
        if self.character(character).is_none() || self.character(leader).is_none() {
            return Err(CannotFollow::Gone);
        }
        if self.places.followers.leads_to(leader, character) {
            return Err(CannotFollow::Circle);
        }
        Ok(self.places.followers.insert(character, leader))
    }

    pub fn stop_following(&mut self, character: CharacterId) -> Option<CharacterId> {
        self.places.followers.remove(character)
    }

    pub fn mount(&self, rider: CharacterId) -> Option<CharacterId> {
        self.places.riders.holder(rider)
    }

    pub fn rider(&self, mount: CharacterId) -> Option<CharacterId> {
        self.places.riders.members(mount).next()
    }

    pub fn ride(&mut self, rider: CharacterId, mount: CharacterId) -> Result<(), CannotMount> {
        if self.character(rider).is_none() || self.character(mount).is_none() {
            return Err(CannotMount::Gone);
        }
        if self.mount(rider).is_some() {
            return Err(CannotMount::Riding);
        }
        if self.rider(mount).is_some() {
            return Err(CannotMount::Ridden);
        }
        if self.places.riders.leads_to(mount, rider) {
            return Err(CannotMount::Circle);
        }
        self.places.riders.insert(rider, mount);
        Ok(())
    }

    pub fn dismount(&mut self, rider: CharacterId) -> Option<CharacterId> {
        self.places.riders.remove(rider)
    }
}

/// Where the items are.
impl World {
    /// None is nowhere: the item has just been made, or is on its way.
    pub fn place(&self, item: ItemId) -> Option<Place> {
        self.places.items.holder(item)
    }

    /// What is in this place itself, and not in something there.
    pub fn items_in(&self, place: Place) -> impl Iterator<Item = ItemId> {
        self.places.items.members(place)
    }

    pub fn worn(&self, character: CharacterId, slot: Slot) -> Option<ItemId> {
        self.items_in(Place::Worn(character, slot)).next()
    }

    /// The item goes from wherever it is to this place, with all that is in it, and is the first of
    /// those there, also if it was there before. Says where it was.
    pub fn put(&mut self, item: ItemId, place: Place) -> Result<Option<Place>, CannotPut> {
        let is_there = match place {
            Place::Room(room) => self.room(room).is_some(),
            Place::Carried(who) | Place::Worn(who, _) => self.character(who).is_some(),
            Place::Inside(container) => self.item(container).is_some(),
        };
        if !is_there || self.item(item).is_none() {
            return Err(CannotPut::Gone);
        }
        match place {
            Place::Inside(container) if self.is_part_of(container, item) => {
                Err(CannotPut::InItself)
            }
            Place::Worn(who, slot) if self.worn(who, slot).is_some_and(|i| i != item) => {
                Err(CannotPut::SlotTaken)
            }
            _ => Ok(self.places.items.insert(item, place)),
        }
    }

    /// The item is nowhere, and all that is in it stays in it. Says where it was.
    pub fn take(&mut self, item: ItemId) -> Option<Place> {
        self.places.items.remove(item)
    }

    /// The item, and all that is in it, however deep: each after what it is in.
    pub fn with_all_inside(&self, item: ItemId) -> Vec<ItemId> {
        let mut all = vec![item];
        let mut next = 0;
        while let Some(container) = all.get(next).copied() {
            all.extend(self.items_in(Place::Inside(container)));
            next += 1;
        }
        all
    }

    /// The containers around an item, from the inside out.
    fn containers(&self, item: ItemId) -> impl Iterator<Item = ItemId> {
        std::iter::successors(Some(item), |item| match self.place(*item) {
            Some(Place::Inside(container)) => Some(container),
            _ => None,
        })
        .skip(1)
    }

    /// Whether the item is `container`, or in it, however deep.
    fn is_part_of(&self, item: ItemId, container: ItemId) -> bool {
        item == container || self.containers(item).any(|c| c == container)
    }

    /// The room that the item is in, or that whoever has it is in, however deep it is in something:
    /// `room_of_object`.
    pub fn room_around(&self, item: ItemId) -> Option<RoomId> {
        let outermost = self.containers(item).last().unwrap_or(item);
        match self.place(outermost)? {
            Place::Room(room) => Some(room),
            Place::Carried(who) | Place::Worn(who, _) => self.room_of(who),
            Place::Inside(_) => unreachable!("nothing is around the outermost"),
        }
    }
}

/// What follows from where everything is.
impl World {
    /// What an item weighs with all that is in it. [`Item::weight`](super::Item::weight) is what it
    /// weighs by itself.
    pub fn weight(&self, item: ItemId) -> i32 {
        let all = self.with_all_inside(item).into_iter();
        all.filter_map(|item| self.item(item))
            .fold(0, |sum, item| sum.saturating_add(item.weight))
    }

    /// How much the character carries. What they wear does not count.
    pub fn carried_weight(&self, character: CharacterId) -> i32 {
        let carried = self.items_in(Place::Carried(character));
        carried.fold(0, |sum, item| sum.saturating_add(self.weight(item)))
    }

    /// How many things the character carries, each container as one. What they wear does not count.
    pub fn carried_count(&self, character: CharacterId) -> usize {
        self.items_in(Place::Carried(character)).count()
    }

    fn glow(&self, character: CharacterId) -> Glow {
        let burns = |lamp| {
            let lamp = self.item(lamp);
            lamp.is_some_and(|i| i.kind.known() == Some(ItemKind::Light) && i.values[2] != 0)
        };
        match self.character(character) {
            Some(one) if one.affected_by.has(AffectFlags::CONTINUAL_DARK) => Glow::Dark,
            Some(one) if one.affected_by.has(AffectFlags::CONTINUAL_LIGHT) => Glow::Light,
            _ if self.worn(character, Slot::Light).is_some_and(burns) => Glow::Light,
            _ => Glow::None,
        }
    }

    /// Whether somebody gives light to the room. Continual darkness takes in the light of all who
    /// were there before it.
    pub fn is_lit(&self, room: RoomId) -> bool {
        let mut glows = self.people(room).map(|who| self.glow(who));
        glows.find(|glow| *glow != Glow::None) == Some(Glow::Light)
    }

    /// What there is to see by, when `night` says whether neither sun nor moon reaches the room.
    pub fn light(&self, room: RoomId, night: bool) -> Light {
        let flags = self.room(room).map(|room| room.flags);
        Light {
            always_dark: flags.is_some_and(|flags| flags.has(RoomFlags::DARK)),
            night,
            lit: self.is_lit(room),
        }
    }
}

/// For the owner alone: who and what goes for good leaves no trace here.
impl World {
    /// The character is in no room, nobody follows or rides them, and they follow and ride nobody.
    pub(super) fn forget_character(&mut self, character: CharacterId) -> Left {
        self.leave(character);
        self.stop_following(character);
        let followers = self.places.followers.clear(character);
        self.dismount(character);
        let rider = self.places.riders.clear(character).pop();
        let worn = Slot::ALL.map(|slot| Place::Worn(character, slot));
        let places = [Place::Carried(character)].into_iter().chain(worn);
        let items = places.flat_map(|place| self.places.items.clear(place));
        Left {
            items: items.collect(),
            followers,
            rider,
        }
    }

    /// The item and all that is in it are nowhere: these are the ones.
    pub(super) fn forget_item(&mut self, item: ItemId) -> Vec<ItemId> {
        let all = self.with_all_inside(item);
        for item in &all {
            self.take(*item);
        }
        all
    }

    pub(super) fn is_in_use(&self, room: RoomId) -> bool {
        let people = self.people(room).next().is_some();
        people || self.items_in(Place::Room(room)).next().is_some()
    }

    /// What does not fit, for [`World::check`].
    pub(super) fn check_places(&self) -> Vec<String> {
        let room = |id| self.room(id).is_some();
        let character = |id| self.character(id).is_some();
        let item = |id| self.item(id).is_some();
        let place = |at| match at {
            Place::Room(id) => room(id),
            Place::Carried(id) | Place::Worn(id, _) => character(id),
            Place::Inside(id) => item(id),
        };
        let Places {
            people,
            followers,
            riders,
            items,
        } = &self.places;
        let checked = [
            ("people", people.check(character, room)),
            ("followers", followers.check(character, character)),
            ("riders", riders.check(character, character)),
            ("items", items.check(item, place)),
        ];
        let wrong = checked.into_iter().filter(|(_, right)| !right);
        wrong
            .map(|(which, _)| format!("the {which} are not where the lists say"))
            .collect()
    }
}
