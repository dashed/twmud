//! Who and what is where: the one part of the [`World`] that says it, for both directions.
//!
//! A character is in one room or in none, may follow a leader and may ride a mount. An item is in
//! one [`Place`]. The C++ server keeps each of these twice, as a pointer from here and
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

use std::collections::BTreeSet;

use rules::position::Position;

use super::super::code::ItemKind;
use super::super::flags::{AffectFlags, RoomFlags};
use super::super::number::{ItemNumber, ZoneNumber};
use super::within::{Circle, Within};
use super::{CharacterId, ItemId, LotId, Money, RoomId, World};
use crate::effects::cuts;
use crate::slot::Slot;

/// How much somebody can carry, for a strength from 0 to 25, and then for one of 18 and so many percent.
const LIFTS: [i16; 31] = [
    0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 165, 185, 210, 240, 275,
    315, 360, 410, 465, 525, 210, 220, 230, 240, 250,
];

/// Whether whoever carries so much, and can carry so much at `most`, is able to carry this much more.
fn fits(carried: i32, more: i32, most: i32) -> bool {
    carried.saturating_add(more) <= most
}

/// Where an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// On the floor.
    Room(RoomId),
    Carried(CharacterId),
    Worn(CharacterId, Slot),
    Inside(ItemId),
    /// For sale, owed to somebody or unclaimed: see [`sale`](super::sale).
    Lot(LotId),
}

/// Something has gone from somebody to somebody else, and both have it in their last save, or neither
/// has. [`handing`](crate::player::saving::handing) does that, and knows who is first. Nobody else can say
/// that something was given:
///
/// ```compile_fail,E0451
/// # fn nothing(who: game::world::live::CharacterId) {
/// let given = game::world::live::Given { from: who, to: who };
/// # }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "both of them have to be saved"]
pub struct Given {
    pub(super) from: CharacterId,
    pub(super) to: CharacterId,
}

impl Given {
    pub(crate) fn goes_to(&self) -> CharacterId {
        self.to
    }

    pub(crate) fn both(self) -> (CharacterId, CharacterId) {
        (self.from, self.to)
    }
}

/// A handle whose room, character or item is not there any more. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gone;

/// Somebody was still there when the world was asked: [`World::still_there`]. Nothing else can say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here(());

/// Why somebody stays where they are. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotEnter {
    /// They, or the room, are not there any more.
    Gone,
    /// The room is in a zone that sleeps, and they are a mortal player: it has to wake before they
    /// see it. [`come_into`](crate::movement::come_into) sees to that.
    Asleep(ZoneNumber),
}

/// Why an item stays where it is, or does not come into the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotPut {
    /// The item, or the place, is not there any more.
    Gone,
    /// It would be in itself, or in something that is in it.
    InItself,
    /// Something else is worn there, or would be: a slot has place for one.
    SlotTaken,
    /// As many items have come as there are numbers for them.
    Full,
    /// Only the owner of lots moves things to or from them: see [`sale`](super::sale).
    InTheAuction,
}

/// Why somebody stays in the world. Nothing has changed, and nothing of theirs has moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotLeave {
    /// They are not there any more.
    Gone,
    /// Whoever has their death sees to it: [`World::bury`].
    Dead,
    /// They play, and nobody has shown that this player's save is in its file.
    Unsaved,
    /// What they have cannot go to that place: it is not there, or is with them, or is a slot.
    Things(CannotPut),
}

/// What becomes of the things of somebody who goes, each with all that is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Things {
    /// They are in this place from now on, such as a floor or a corpse. They come there in the
    /// order of [`World::belongings`].
    To(Place),
    /// They go out of the world too.
    Go,
}

/// Why somebody follows whom they followed before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotFollow {
    /// One of the two is not there any more.
    Gone,
    /// They would follow themselves, over any number of others.
    Circle,
    /// A player has gone into this monster, and players are nobody's pets: [`World::may_charm`].
    Borrowed,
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
    /// The mount is in another room.
    Apart,
    /// The mount sits on the rider, or on somebody who does.
    Circle,
}

/// Some are on their way together, until all have come: [`World::sets_out`].
#[must_use = "`World::has_come` ends it"]
#[derive(Debug)]
pub(crate) struct Journey {
    /// It is a part of another one, which goes on.
    is_a_part: bool,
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
    /// Somebody gives light: [`World::is_lit`]. In a room that is not dark this says nothing, because
    /// nobody has asked.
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

/// Somebody has come into a room.
///
/// Light may have met darkness there, and whoever wore something with either reads of it: whoever
/// moves somebody hands this to [`Telling::arrived`](crate::telling::Telling::arrived).
///
/// ```compile_fail,E0382
/// use game::telling::Telling;
/// use game::world::live::{CharacterId, RoomId, World};
/// fn tell_it_twice(world: &mut World, game: &mut impl Telling, who: CharacterId, room: RoomId) {
///     let entered = world.enter(who, room).unwrap();
///     game.arrived(entered);
///     game.arrived(entered);
/// }
/// ```
/// ```
/// #![deny(unused_must_use)]
/// use game::telling::Telling;
/// use game::world::live::{CharacterId, RoomId, World};
/// fn move_somebody(world: &mut World, game: &mut impl Telling, who: CharacterId, room: RoomId) {
///     let entered = world.enter(who, room).unwrap();
///     game.arrived(entered);
/// }
/// ```
#[must_use = "`Telling::arrived` tells whose items have faded"]
#[derive(Debug, PartialEq, Eq)]
pub struct Entered {
    /// Where they were before.
    pub from: Option<RoomId>,
    /// In the order in which it happened.
    pub(crate) faded: Vec<Faded>,
}

/// Some magic has faded away from an item: see [`cuts::meet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Faded {
    /// Whoever wears it.
    pub who: CharacterId,
    pub item: ItemId,
    /// Whether anybody gave light to the room at that moment: they might not have seen what faded.
    pub lit: bool,
}

/// What somebody who is gone leaves behind.
#[must_use = "somebody has to see to each of these"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    /// They follow nobody now, and are no longer charmed.
    pub followers: Vec<CharacterId>,
    /// They ride nothing now, and stand if their wounds let them.
    pub rider: Option<CharacterId>,
    pub ends: EndsWithThem,
    /// What they had in hand and in the bank.
    pub money: Money,
}

/// What is over with somebody who has left, or whose life begins again. The world has ended it, but others
/// have to read of it: [`fight::stop_all`](crate::fight::stop_all) takes this, and nothing else in the game does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use = "others have to read of it: `fight::stop_all` takes this"]
pub struct EndsWithThem {
    /// Whoever fought them, from the newest in the game to the oldest. They fight nobody now, and stand. But
    /// whoever was berserk still is.
    pub(super) attackers: Vec<CharacterId>,
    /// Stops to report to the program log because the target's count was already zero.
    pub(crate) too_few: usize,
    /// The rooms that were forests by them, and are what they were again.
    pub(super) rooms: Vec<RoomId>,
}

impl EndsWithThem {
    /// To look at them alone.
    pub fn attackers(&self) -> &[CharacterId] {
        &self.attackers
    }

    /// The attackers and the rooms.
    pub(crate) fn into_parts(self) -> (Vec<CharacterId>, Vec<RoomId>) {
        (self.attackers, self.rooms)
    }

    fn and(mut self, others: EndsWithThem) -> EndsWithThem {
        self.attackers.extend(others.attackers);
        self.too_few += others.too_few;
        self.rooms.extend(others.rooms);
        self
    }
}

impl Left {
    /// With what the shape leaves behind that they had, which was there first.
    pub(super) fn with(self, shape: Option<Left>) -> Left {
        let Some(mut all) = shape else {
            return self;
        };
        all.followers.extend(self.followers);
        all.rider = all.rider.or(self.rider);
        all.ends = all.ends.and(self.ends);
        // The shape has handed on its gold by then.
        all.money = self.money;
        all
    }
}

/// The room being entered and whose place is reserved until it wakes.
#[derive(Debug)]
#[must_use = "finish the entry after asking the zone to wake"]
pub(crate) struct Entry {
    who: CharacterId,
    to: RoomId,
    reserved: bool,
}

/// See the head of this module.
#[derive(Clone, Debug, Default)]
pub(super) struct Places {
    people: Within<CharacterId, RoomId>,
    /// A traveller between rooms keeps the old place in line in case
    /// the destination does not wake. They are present in neither room.
    between: BTreeSet<CharacterId>,
    /// By leader.
    followers: Within<CharacterId, CharacterId>,
    /// By mount, which has one rider at most. Both are in the same room, but while they travel.
    riders: Within<CharacterId, CharacterId>,
    /// Some are on their way together: see [`Journey`].
    travels: bool,
}

/// Where the characters are, and with whom.
impl World {
    /// Whether somebody is still in the world, after something that could be the end of them. Whoever
    /// goes on with what they do has to look at the answer first.
    pub fn still_there(&self, who: CharacterId) -> Result<Here, Gone> {
        self.character(who).map(|_| Here(())).ok_or(Gone)
    }

    /// During a reset, the previous place is reserved until the
    /// traveller can enter. Only the consistency check needs that place.
    pub(super) fn kept_place(&self, character: CharacterId) -> Option<RoomId> {
        self.places.people.holder(character)
    }

    pub fn room_of(&self, character: CharacterId) -> Option<RoomId> {
        let room = self.kept_place(character)?;
        (!self.places.between.contains(&character)).then_some(room)
    }

    pub(crate) fn zone_of(&self, who: CharacterId) -> Option<ZoneNumber> {
        Some(self.room(self.room_of(who)?)?.zone)
    }

    pub fn people(&self, room: RoomId) -> impl Iterator<Item = CharacterId> {
        self.places
            .people
            .members(room)
            .filter(move |who| !self.places.between.contains(who))
    }

    /// The caller of char_to_room has already left when fill_zone
    /// brings back the inhabitants. Room messages and light see this.
    pub(crate) fn begins_entry(&mut self, who: CharacterId, to: RoomId) -> Entry {
        let reserved = self.sleeps_for(who, to).is_some()
            && self.room_of(who).is_some()
            && self.places.between.insert(who);
        Entry { who, to, reserved }
    }

    /// The same entry checks apply after the reset. A removal or a
    /// separate move during it has the last word.
    pub(crate) fn completes_entry(&mut self, entry: Entry) -> Result<Entered, CannotEnter> {
        if entry.reserved && !self.places.between.remove(&entry.who) {
            return Err(CannotEnter::Gone);
        }
        self.enter(entry.who, entry.to)
    }

    /// The character comes into the room, and is the first of those there, also if they were there
    /// before. Light and darkness that meet by this end each other: [`cuts::meet`]. Whoever is now in
    /// another room than their mount is no longer on it.
    pub fn enter(&mut self, character: CharacterId, room: RoomId) -> Result<Entered, CannotEnter> {
        self.character(character).ok_or(CannotEnter::Gone)?;
        self.room(room).ok_or(CannotEnter::Gone)?;
        if let Some(zone) = self.sleeps_for(character, room) {
            return Err(CannotEnter::Asleep(zone));
        }
        let Ok(from) = self.places.people.put(character, room) else {
            return Err(CannotEnter::Gone);
        };
        if from.is_some() {
            self.has_left_room(character);
        }
        if !self.places.travels {
            let rider = self.rider(character);
            for rider in [Some(character), rider].into_iter().flatten() {
                self.gets_off_if_apart(rider);
            }
        }
        let flags = |who| Some((who, self.flags_of(who)?.affected));
        let mut faded = Vec::new();
        for (who, flag) in cuts::meet(self.people(room).filter_map(flags)) {
            self.loses(who, flag);
            let lit = self.is_lit(room);
            for slot in Slot::ALL {
                let Some(item) = self.worn(who, slot) else {
                    continue;
                };
                let Some(about) = self.item_mut(item) else {
                    continue;
                };
                let times = cuts::fade(&mut about.effects, flag);
                faded.extend(std::iter::repeat_n(Faded { who, item, lit }, times));
            }
        }
        self.on_arrival(character, room);
        Ok(Entered { from, faded })
    }

    /// Some go somewhere together, one after the other, and whoever rides stays on their mount for so
    /// long. [`together`](crate::movement::together) alone calls this.
    pub(crate) fn sets_out(&mut self) -> Journey {
        let is_a_part = std::mem::replace(&mut self.places.travels, true);
        Journey { is_a_part }
    }

    /// All have come, and whoever is in another room than their mount is no longer on it.
    pub(crate) fn has_come(&mut self, journey: Journey) {
        if journey.is_a_part {
            return;
        }
        self.places.travels = false;
        let riders: Vec<_> = self.places.riders.all().map(|(rider, _)| rider).collect();
        for rider in riders {
            self.gets_off_if_apart(rider);
        }
    }

    fn is_apart(&self, rider: CharacterId, mount: CharacterId) -> bool {
        self.room_of(rider) != self.room_of(mount)
    }

    /// Nobody rides from afar. One who sleeps or fights goes on with that.
    fn gets_off_if_apart(&mut self, rider: CharacterId) {
        if self
            .mount(rider)
            .is_none_or(|mount| !self.is_apart(rider, mount))
        {
            return;
        }
        self.parts_with_the_mount(rider);
        let is = self.character(rider).map(|is| is.life().position());
        if is.is_some_and(|is| is.known() == Some(Position::Mounted)) {
            self.take_position(rider, Position::Standing);
        }
    }

    /// The character is in no room any more. Whom they follow and what they ride stays, until one of
    /// the two comes into a room.
    pub fn leave(&mut self, character: CharacterId) -> Option<RoomId> {
        let room = self.places.people.take(character)?;
        self.has_left_room(character);
        Some(room)
    }

    fn has_left_room(&mut self, character: CharacterId) {
        self.places.between.remove(&character);
        self.blackjack.remove(character);
    }

    /// The bodies in which players act in the rooms of a zone. The server asks of those who are playing
    /// alone, which whoever has the connections knows: `is_empty`.
    pub fn players_in(&self, zone: ZoneNumber) -> impl Iterator<Item = CharacterId> {
        let players = self
            .characters()
            .filter(|(id, _)| self.player_in(*id).is_some());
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

    /// Whether somebody could follow this leader: `circle_follow` in spell_parser.c.
    pub fn may_follow(
        &self,
        character: CharacterId,
        leader: CharacterId,
    ) -> Result<(), CannotFollow> {
        if self.character(character).is_none() || self.character(leader).is_none() {
            return Err(CannotFollow::Gone);
        }
        let mut above = std::iter::successors(Some(leader), |who| self.leader(*who));
        match above.any(|who| who == character) {
            true => Err(CannotFollow::Circle),
            false => Ok(()),
        }
    }

    /// The character follows this leader, and nobody else any more. Says whom they followed. Whoever
    /// had charmed them for that one has done so no longer.
    ///
    /// They are in no group then, and lead none: their [companions](World::companions) follow them
    /// still, and are in no group any more. So whom a member follows, follows nobody, and all of a
    /// group are of one group with each other: `spec/followers.spock`.
    pub fn follow(
        &mut self,
        character: CharacterId,
        leader: CharacterId,
    ) -> Result<Option<CharacterId>, CannotFollow> {
        if self.character(character).is_none() || self.character(leader).is_none() {
            return Err(CannotFollow::Gone);
        }
        let put = self.places.followers.put(character, leader);
        let before = put.map_err(|Circle| CannotFollow::Circle)?;
        if before.is_some() {
            self.free(character);
        }
        self.leaves_group(character);
        for companion in self.companions(character) {
            self.leaves_group(companion);
        }
        Ok(before)
    }

    /// Says whom they followed. If they were charmed, they no longer are: `stop_follower` in
    /// spell_parser.c.
    pub fn stop_following(&mut self, character: CharacterId) -> Option<CharacterId> {
        let leader = self.places.followers.take(character)?;
        self.free(character);
        Some(leader)
    }

    pub fn mount(&self, rider: CharacterId) -> Option<CharacterId> {
        self.places.riders.holder(rider)
    }

    pub fn rider(&self, mount: CharacterId) -> Option<CharacterId> {
        self.places.riders.first(mount)
    }

    /// They sit in the saddle of this mount from now on: `do_mount` in act.other.c, when all is well.
    /// `spec/riding.spock` says what becomes of the two after this.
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
        if self.is_apart(rider, mount) {
            return Err(CannotMount::Apart);
        }
        let put = self.places.riders.put(rider, mount);
        put.map_err(|Circle| CannotMount::Circle)?;
        self.sits_on_mount(rider);
        Ok(())
    }

    /// They get off or fall off, and land in this position: `Dismount` in act.other.c. Whoever has
    /// no hit points left stays as their wounds have them. What they rode, if they did.
    pub fn dismount(&mut self, rider: CharacterId, lands: Position) -> Option<CharacterId> {
        let mount = self.places.riders.take(rider)?;
        self.take_position(rider, lands);
        Some(mount)
    }

    /// The same for two who are about to leave the game: nobody lands, and a rider who sleeps does not
    /// notice.
    pub(crate) fn parts_with_the_mount(&mut self, rider: CharacterId) -> Option<CharacterId> {
        self.places.riders.take(rider)
    }
}

/// Where somebody can have something: what they wear, slot by slot, and then what they carry.
pub(super) fn places_with(character: CharacterId) -> impl Iterator<Item = Place> {
    let worn = Slot::ALL.map(|slot| Place::Worn(character, slot));
    worn.into_iter().chain([Place::Carried(character)])
}

/// Where the items are.
impl World {
    /// None if there is no such item any more: each that is there has a place.
    pub fn place(&self, item: ItemId) -> Option<Place> {
        self.things.place(item)
    }

    /// What is in this place itself, and not in something there.
    pub fn items_in(&self, place: Place) -> impl Iterator<Item = ItemId> {
        self.things.members(place)
    }

    pub fn worn(&self, character: CharacterId, slot: Slot) -> Option<ItemId> {
        self.things.first(Place::Worn(character, slot))
    }

    /// What somebody wears, slot by slot, and then what they carry. In this order it falls to the
    /// floor or goes into their corpse: what they had carried for the longest time ends up on top,
    /// and what they wore at the bottom.
    pub fn belongings(&self, character: CharacterId) -> Vec<ItemId> {
        let places = places_with(character);
        places.flat_map(|place| self.items_in(place)).collect()
    }

    /// Everything just unpacked for this player. Follow containers even
    /// inside something that will no longer be kept in the next save.
    pub(crate) fn unpacked(&self, who: CharacterId) -> impl Iterator<Item = (ItemId, ItemNumber)> {
        self.things
            .listed(places_with(who), |_| true)
            .filter_map(move |(id, _)| self.item(id).map(|item| (id, item.number())))
    }

    /// The item goes from where it is to this place, with all that is in it, and is the first of
    /// those there, also if it was there before. Says where it was.
    ///
    /// Whoever puts it on has the flags that it gives, also if something had taken them away, and a
    /// monster is as strong as a weapon needs: `World::gives_strength`. Armor and what an item gives are
    /// worked out anew each time that somebody asks, so this strength is the only thing that stays
    /// when the item goes.
    ///
    /// Only the owner of lots moves things to or from them: [`World::offers`].
    pub fn put(&mut self, item: ItemId, place: Place) -> Result<Place, CannotPut> {
        self.may_come(place)?;
        if let Some(Place::Lot(_)) = self.place(item) {
            return Err(CannotPut::InTheAuction);
        }
        self.goes(item, place)
    }

    /// The same, also from and to a lot, for whoever sees to that: [`sale`](super::sale).
    pub(super) fn goes(&mut self, item: ItemId, place: Place) -> Result<Place, CannotPut> {
        self.is_there(place)?;
        let before = self.things.put(item, place)?;
        self.is_put_on(item, place);
        Ok(before)
    }

    /// The item has come to this place. Nothing happens if it is not worn there.
    pub(super) fn is_put_on(&mut self, item: ItemId, place: Place) {
        self.gives_flags(item, place);
        self.gives_strength(item, place);
    }

    /// What somebody has on there goes into their inventory, the last of it to the front:
    /// `unequip_char` and `obj_to_char` in handler.c.
    pub fn take_off(&mut self, who: CharacterId, slots: &[Slot]) {
        for slot in slots {
            if let Some(item) = self.worn(who, *slot) {
                let taken = self.put(item, Place::Carried(who));
                // semguard: -nothing-stops-the-game -- `worn` has just found both, and hands hold any number
                taken.expect("they are there, and it is not inside of itself");
            }
        }
    }

    /// What somebody carries goes to somebody else, and both have to be saved: see [`Given`].
    pub(crate) fn give_item(&mut self, item: ItemId, to: CharacterId) -> Result<Given, CannotPut> {
        let Some(Place::Carried(from)) = self.place(item) else {
            return Err(CannotPut::Gone);
        };
        self.put(item, Place::Carried(to))?;
        Ok(Given { from, to })
    }

    /// Reverses a tentative [`give_item`] when a paired delivery is refused before committing.
    pub(crate) fn undo_give_item(&mut self, item: ItemId, from: CharacterId, slot: Option<Slot>) {
        let back = match slot {
            Some(slot) => Place::Worn(from, slot),
            None => Place::Carried(from),
        };
        let _ = self.put(item, back);
    }

    /// Whether the room or the character is there with whom this place is. Of an item in which it is
    /// the items know that themselves.
    pub(super) fn is_there(&self, place: Place) -> Result<(), CannotPut> {
        let is_there = match place {
            Place::Room(room) => self.room(room).is_some(),
            Place::Carried(who) | Place::Worn(who, _) => self.character(who).is_some(),
            Place::Inside(_) => true,
            Place::Lot(lot) => self.is_lot(lot),
        };
        is_there.then_some(()).ok_or(CannotPut::Gone)
    }

    /// Whether anybody can put something there.
    pub(super) fn may_come(&self, place: Place) -> Result<(), CannotPut> {
        match place {
            Place::Lot(_) => Err(CannotPut::InTheAuction),
            place => self.is_there(place),
        }
    }

    /// All that these have goes to this place, in the order of [`World::belongings`], or none of it
    /// does.
    pub(super) fn hand_over(&mut self, who: &[CharacterId], to: Place) -> Result<(), CannotPut> {
        self.may_come(to)?;
        self.things.hand_over(who, to)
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

    /// The place itself, or where the container is that it is in, however deep that is in others.
    fn outermost(&self, mut place: Place) -> Place {
        while let Place::Inside(container) = place
            && let Some(around) = self.place(container)
        {
            place = around;
        }
        place
    }

    /// Who carries or wears it, or what it is in, however deep: `char_holding`.
    pub fn holder(&self, item: ItemId) -> Option<CharacterId> {
        match self.outermost(self.place(item)?) {
            Place::Carried(who) | Place::Worn(who, _) => Some(who),
            Place::Room(_) | Place::Inside(_) | Place::Lot(_) => None,
        }
    }

    /// The room that the item is in, or that whoever has it is in, however deep it is in something:
    /// `room_of_object`.
    pub fn room_around(&self, item: ItemId) -> Option<RoomId> {
        match self.outermost(self.place(item)?) {
            Place::Room(room) => Some(room),
            Place::Carried(who) | Place::Worn(who, _) => self.room_of(who),
            Place::Inside(_) | Place::Lot(_) => None,
        }
    }
}

/// What follows from where everything is.
impl World {
    /// What an item weighs with all that is in it. [`ItemTraits::weight`](super::ItemTraits::weight) is what it
    /// weighs by itself.
    pub fn weight(&self, item: ItemId) -> i32 {
        let all = self.with_all_inside(item).into_iter();
        all.filter_map(|item| self.item(item))
            .fold(0, |sum, item| sum.saturating_add(item.weight()))
    }

    /// How much the character carries. What they wear does not count.
    pub fn carried_weight(&self, character: CharacterId) -> i32 {
        let carried = self.items_in(Place::Carried(character));
        carried.fold(0, |sum, item| sum.saturating_add(self.weight(item)))
    }

    /// How much the character is able to carry: `CAN_CARRY_W`. None if they are gone.
    pub fn most_weight(&self, character: CharacterId) -> Option<i32> {
        let strength = self.abilities_of(character)?.strength_step();
        Some(LIFTS[usize::from(strength)].into())
    }

    /// How many things the character is able to carry: `CAN_CARRY_N`. None if they are gone.
    pub fn most_things(&self, character: CharacterId) -> Option<usize> {
        let dexterity = self.abilities_of(character)?.dexterity();
        let level = self.character(character)?.life().level();
        Some(5 + usize::from(dexterity / 2) + usize::from(level / 2))
    }

    /// Whether the character is able to carry one more thing, by their number.
    pub fn can_hold_more(&self, character: CharacterId) -> bool {
        let most = self.most_things(character).unwrap_or_default();
        self.carried_count(character) < most
    }

    /// Whether the character is strong enough for this thing too, besides what they carry.
    pub fn can_lift(&self, character: CharacterId, item: ItemId) -> bool {
        let most = self.most_weight(character).unwrap_or_default();
        fits(self.carried_weight(character), self.weight(item), most)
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
        let flags = self.flags_of(character).unwrap_or_default().affected;
        match () {
            () if flags.has(AffectFlags::CONTINUAL_DARK) => Glow::Dark,
            () if flags.has(AffectFlags::CONTINUAL_LIGHT) => Glow::Light,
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

    /// What there is to see by for whoever looks into a room from another one, as if they were the
    /// last who came: what they carry goes before all others there.
    pub fn light_by(&self, who: CharacterId, light: Light) -> Light {
        match self.glow(who) {
            Glow::None => light,
            glow => Light {
                lit: glow == Glow::Light,
                ..light
            },
        }
    }

    /// What there is to see by, when `night` says whether neither sun nor moon reaches the room.
    pub fn light(&self, room: RoomId, night: bool) -> Light {
        let flags = self.room(room).map(|room| room.flags);
        let always_dark = flags.is_some_and(|flags| flags.has(RoomFlags::DARK));
        Light {
            always_dark,
            night,
            // It costs a look at all that everybody there wears.
            lit: (always_dark || night) && self.is_lit(room),
        }
    }
}

/// For the owner alone: who and what goes for good leaves no trace here.
impl World {
    /// The character is in no room, nobody follows or rides them, and they follow and ride nobody.
    /// Whoever listened to them is told so before, by [`is_gone`](crate::gods::snoop::is_gone).
    pub(super) fn forget_character(&mut self, character: CharacterId, money: Money) -> Left {
        self.leave(character);
        self.listeners.leaves(character);
        // Whoever leaves keeps what charmed them, as in a save.
        self.places.followers.take(character);
        let followers = self.places.followers.clear(character);
        followers.iter().for_each(|follower| self.free(*follower));
        self.places.riders.take(character);
        let rider = self.places.riders.clear(character).pop();
        if let Some(rider) = rider {
            self.take_position(rider, Position::Standing);
        }
        let rooms = self.end_rites(character);
        let (attackers, too_few) = self.forget_opponent(character);
        let ends = EndsWithThem {
            rooms,
            attackers,
            too_few,
        };
        Left {
            followers,
            rider,
            ends,
            money,
        }
    }

    pub(super) fn is_in_use(&self, room: RoomId) -> bool {
        let people = self.places.people.first(room).is_some();
        people || self.things.first(Place::Room(room)).is_some()
    }

    /// What does not fit, for [`World::check`].
    pub(super) fn check_places(&self) -> Vec<String> {
        let room = |id| self.room(id).is_some();
        let character = |id| self.character(id).is_some();
        // That it is on the list is proved, and looked at all the same, as in [`Within::check`].
        let is_somewhere = |(id, _)| {
            let place = self.place(id);
            place.is_some_and(|at| {
                let holds = |container| self.item(container).is_some();
                let inside = !matches!(at, Place::Inside(container) if !holds(container));
                inside && self.is_there(at).is_ok() && self.items_in(at).any(|one| one == id)
            })
        };
        let Places {
            people,
            between,
            followers,
            riders,
            travels,
        } = &self.places;
        // One who is in no room is on the way to one, as the C++ server has it. So is one of two who go
        // together, and at the end [`World::has_come`] sees to them.
        let is_beside = |(rider, mount)| match (self.room_of(rider), self.room_of(mount)) {
            (Some(one), Some(other)) => one == other,
            _ => true,
        };
        let held = between.iter().all(|who| people.holder(*who).is_some());
        let checked = [
            ("people", people.check(character, room)),
            ("travellers", held),
            ("followers", followers.check(character, character)),
            ("riders", riders.check(character, character)),
            ("riders and mounts", *travels || riders.all().all(is_beside)),
            ("items", self.items().all(is_somewhere)),
        ];
        let wrong = checked.into_iter().filter(|(_, right)| !right);
        let wrong = wrong.map(|(which, _)| format!("the {which} are not where the lists say"));
        wrong.collect()
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Whatever they carry, whatever the thing weighs, and however strong they are: they can have it
    /// with them if the sum, which has room for both, is no more than they are able to carry.
    #[kani::proof]
    fn nobody_lifts_more_than_they_can() {
        let (carried, more, step): (i32, i32, usize) = kani::any();
        kani::assume(step < LIFTS.len());
        let most = LIFTS[step].into();
        let sum = i64::from(carried) + i64::from(more);
        assert!(fits(carried, more, most) == (sum <= i64::from(most)));
        kani::cover!(sum == i64::from(most) && more > 0, "just so much");
        kani::cover!(sum == i64::from(most) + 1, "one too much");
        kani::cover!(sum > i64::from(i32::MAX), "more than a number holds");
    }

    /// With a sum that goes round its end, whoever has the heaviest things can take any other.
    #[kani::proof]
    #[kani::should_panic]
    fn a_sum_that_goes_round_is_noticed() {
        let (carried, more): (i32, i32) = kani::any();
        kani::assume(carried > 0 && more > 0);
        let most = i32::from(LIFTS[25]);
        let sum = i64::from(carried) + i64::from(more);
        kani::cover!(sum > i64::from(i32::MAX), "more than a number holds");
        assert!((carried.wrapping_add(more) <= most) == (sum <= i64::from(most)));
    }
}
