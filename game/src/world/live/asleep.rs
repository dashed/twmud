//! Zones that sleep: swept, with nobody and nothing there until a mortal player wants to come.
//!
//! No mortal player is ever in one. The world refuses both ways to it: somebody comes in
//! ([`World::enter`]), or the zone falls asleep around them. `spec/waking.spock` says so, too.
//!
//! What wakes a zone is a reset, and what lets it sleep is a sweep. Both are in
//! [`Zones`](crate::zones::Zones), and clippy.toml lets nobody else call the three functions for it.

use super::{Character, CharacterId, RoomId, World};
use crate::world::flags::MonsterFlags;
use crate::world::number::ZoneNumber;
use crate::world::template::Zone;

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

/// A mortal player is in the zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StillThere;

impl World {
    /// Nobody and nothing is there until a mortal player wants to come.
    pub fn is_asleep(&self, zone: ZoneNumber) -> bool {
        self.asleep.of(zone) == Some(Sleep::Asleep)
    }

    /// A mortal player can come in as it is.
    pub fn is_open(&self, zone: ZoneNumber) -> bool {
        matches!(self.asleep.of(zone), None | Some(Sleep::Awake))
    }

    /// The zone that has to wake before they can be in this room. None if they can come now:
    /// monsters and gods can always, and wake nobody.
    pub fn sleeps_for(&self, who: CharacterId, room: RoomId) -> Option<ZoneNumber> {
        let zone = self.room(room)?.zone;
        (is_mortal_player(self.character(who)?) && !self.is_open(zone)).then_some(zone)
    }

    /// Its reset is over: everything is back there.
    pub(crate) fn wakes(&mut self, zone: ZoneNumber) {
        self.asleep.set(zone, Sleep::Awake);
    }

    /// It is swept from now on.
    pub(crate) fn closes(&mut self, zone: ZoneNumber) {
        self.asleep.set(zone, Sleep::Closing);
    }

    /// It is swept. It does not fall asleep around a mortal player.
    pub(crate) fn falls_asleep(&mut self, zone: ZoneNumber) -> Result<(), StillThere> {
        let is_mortal = |id| self.character(id).is_some_and(is_mortal_player);
        let is_in = |id| {
            let room = self.room_of(id).and_then(|room| self.room(room));
            room.is_some_and(|room| room.zone == zone)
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
