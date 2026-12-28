//! A mortal visitor wakes a sleeping zone before entering. The Void is never
//! cleared. Whoever is already there or was swept there can wait while its
//! zone sleeps. Someone there may become mortal or take a shape without
//! entering. A return from storage is a new entry and wakes the zone.
//! `spec/waking.spock` models rooms a sweep clears. It covers changes of
//! rank outside a zone or while it is open.
//!
//! What wakes a zone is a reset, and what lets it sleep is a sweep. Both are in
//! [`Zones`](crate::zones::Zones), and clippy.toml lets nobody else call the three functions for it.

use super::{Character, CharacterId, RoomId, World};
use crate::world::flags::MonsterFlags;
use crate::world::number::{RoomNumber, ZoneNumber};
use crate::world::template::{Room, Zone};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sleep {
    Awake,
    /// It is being swept. Whoever is still there goes, and no mortal player comes any more.
    Closing,
    /// `swapped`
    Asleep,
}

/// By the number of the zone.
#[derive(Clone, Debug)]
pub(super) struct Asleep(Vec<Sleep>);

impl Asleep {
    /// Each zone sleeps that can be swept: nothing is there yet.
    pub fn at_the_start(zones: &[Zone]) -> Asleep {
        let first = |zone: &Zone| match zone.can_swap {
            true => Sleep::Asleep,
            false => Sleep::Awake,
        };
        Asleep(zones.iter().map(first).collect())
    }

    fn of(&self, zone: ZoneNumber) -> Option<Sleep> {
        self.0.get(usize::from(zone.0)).copied()
    }

    fn set(&mut self, zone: ZoneNumber, sleep: Sleep) {
        if let Some(now) = self.0.get_mut(usize::from(zone.0)) {
            *now = sleep;
        }
    }
}

/// Only rooms the sweep clears must be empty before a zone can sleep.
/// Room zero keeps both the people already there and those sent to it.
/// A room made past the last boundary belongs to that zone but is not swept.
pub fn sweep_clears(
    number: RoomNumber,
    here: ZoneNumber,
    zone: ZoneNumber,
    last: RoomNumber,
) -> bool {
    number != RoomNumber::VOID && here == zone && number <= last
}

/// A mortal player is still in a room that had to be cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StillThere;

impl World {
    /// The next mortal visitor must wake this zone before entering.
    pub fn is_asleep(&self, zone: ZoneNumber) -> bool {
        self.asleep.of(zone) == Some(Sleep::Asleep)
    }

    /// A mortal player can come in as it is.
    pub fn is_open(&self, zone: ZoneNumber) -> bool {
        matches!(self.asleep.of(zone), None | Some(Sleep::Awake))
    }

    /// Only somebody already in this zone can go to the Void while the
    /// sweep is in progress. A new arrival after it ends needs a reset.
    pub(crate) fn stays_in_the_zone(&self, who: CharacterId, room: RoomId) -> bool {
        let Some(to) = self.room(room) else {
            return false;
        };
        to.number() == RoomNumber::VOID
            && self.asleep.of(to.zone) == Some(Sleep::Closing)
            && self
                .room_of(who)
                .and_then(|id| self.room(id))
                .is_some_and(|here| here.zone == to.zone)
    }

    /// The zone that has to wake before they can be in this room. None if they can come now:
    /// monsters and gods can always, and wake nobody.
    pub fn sleeps_for(&self, who: CharacterId, room: RoomId) -> Option<ZoneNumber> {
        let zone = self.room(room)?.zone;
        (is_mortal_player(self.character(who)?)
            && !self.is_open(zone)
            && !self.stays_in_the_zone(who, room))
        .then_some(zone)
    }

    /// Its reset is over: everything is back there.
    pub(crate) fn wakes(&mut self, zone: ZoneNumber) {
        self.asleep.set(zone, Sleep::Awake);
    }

    /// It is swept from now on.
    pub(crate) fn closes(&mut self, zone: ZoneNumber) {
        self.asleep.set(zone, Sleep::Closing);
    }

    /// Use the same boundary to choose the rooms and to check them afterwards.
    pub(crate) fn sweep_includes(&self, room: &Room, zone: ZoneNumber) -> bool {
        self.zones()
            .get(usize::from(zone.0))
            .is_some_and(|area| sweep_clears(room.number(), room.zone, zone, area.last_room))
    }

    /// Finish the sweep unless a mortal player remains in a room it clears.
    pub(crate) fn falls_asleep(&mut self, zone: ZoneNumber) -> Result<(), StillThere> {
        let is_mortal = |id| self.character(id).is_some_and(is_mortal_player);
        let is_in = |id| {
            let room = self.room_of(id).and_then(|room| self.room(room));
            room.is_some_and(|room| self.sweep_includes(room, zone))
        };
        let stays = |(id, _)| is_mortal(id) && is_in(id);
        if self.characters().any(stays) {
            return Err(StillThere);
        }
        self.asleep.set(zone, Sleep::Asleep);
        Ok(())
    }
}

/// `IS_PC` and not `IS_IMMORTAL`. A god in another shape has the trust of the shape, which is none.
fn is_mortal_player(who: &Character) -> bool {
    match who.player() {
        Some(player) => !player.is_god(),
        None => who.traits().flags.has(MonsterFlags::POLYSELF),
    }
}
