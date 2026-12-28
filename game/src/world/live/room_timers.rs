//! The river and the teleport of one room may each be waiting once.
//! A replacement ends both. A callback for the old room cannot be
//! mistaken for one that belongs to the new room, even after a reload
//! in place. See spec/room_timers.spock.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::sync::Arc;

use super::{CharacterId, RoomId, Timer, World};
use crate::pulse::Heart;
use crate::world::flags::TeleportFlags;
use crate::world::template::{River, Teleport};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum WhatMoves {
    Teleport,
    River,
}

type Key = (RoomId, WhatMoves);

#[derive(Debug, Default)]
pub(super) struct RoomTimers(BTreeMap<Key, Arc<()>>);

/// One timer for the heart. Only an arrival can make it. A new copy
/// of the room has a different mark even if its number and id stay.
///
/// ```compile_fail,E0451
/// use game::world::live::RoomTimer;
/// fn change(one: RoomTimer) -> RoomTimer {
///     RoomTimer { ..one }
/// }
/// ```
/// ```compile_fail,E0382
/// use game::world::live::RoomTimer;
/// fn twice(one: RoomTimer) -> [RoomTimer; 2] {
///     [one, one]
/// }
/// ```
#[derive(Debug)]
#[must_use = "the room would wait for ever"]
pub struct RoomTimer {
    key: Key,
    mark: Arc<()>,
}

impl PartialEq for RoomTimer {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && Arc::ptr_eq(&self.mark, &other.mark)
    }
}

impl Eq for RoomTimer {}

impl RoomTimers {
    fn begin(&mut self, key: Key) -> Option<RoomTimer> {
        let Entry::Vacant(slot) = self.0.entry(key) else {
            return None;
        };
        let mark = Arc::clone(slot.insert(Arc::new(())));
        Some(RoomTimer { key, mark })
    }

    pub(super) fn stop(&mut self, room: RoomId) {
        for what in [WhatMoves::Teleport, WhatMoves::River] {
            self.0.remove(&(room, what));
        }
    }
}

impl RoomTimer {
    pub(super) fn is_there(&self, world: &World) -> bool {
        let mark = world.room_timers.0.get(&self.key);
        mark.is_some_and(|mark| Arc::ptr_eq(mark, &self.mark))
    }

    /// The same label stays on a timer that is queued again.
    pub fn tag(&self, world: &World) -> Option<String> {
        let (room, kind) = self.due(world)?;
        let name = match kind {
            WhatMoves::Teleport => "teleport",
            WhatMoves::River => "river",
        };
        Some(format!("{name} {}", world.room(room)?.number()))
    }

    pub(crate) fn due(&self, world: &World) -> Option<(RoomId, WhatMoves)> {
        self.is_there(world).then_some(self.key)
    }

    pub(crate) fn still_water(&self, world: &mut World) {
        if let Some((id, WhatMoves::River)) = self.due(world)
            && let Some(water) = world.room_mut(id).and_then(|room| room.river.as_mut())
        {
            water.speed = 0;
        }
    }
}

/// A count of zero can still be selected when the time is not zero.
/// The heart owns what zero and a whole hour mean.
fn starts(
    player: bool,
    tele: Option<Teleport>,
    current: Option<River>,
) -> [(WhatMoves, Option<i8>); 2] {
    let sends = match tele {
        Some(tele) if player && (tele.time != 0 || tele.count != 0) => {
            let count = tele.flags.has(TeleportFlags::COUNT);
            Some(if count { tele.count } else { tele.time })
        }
        _ => None,
    };
    let water = match current {
        Some(river) if player && river.speed != 0 => Some(river.speed),
        _ => None,
    };
    // For two due together, the last to begin comes first.
    [(WhatMoves::Teleport, sends), (WhatMoves::River, water)]
}

impl World {
    /// Keep the mark while the deed runs. Somebody else coming in then
    /// must not start a second timer, nor can a later reload revive it.
    pub(crate) fn finish_room_timer(&mut self, timer: RoomTimer, again: Option<i32>) {
        if !timer.is_there(self) {
            return;
        }
        match again {
            Some(pulses) => self.waits(pulses, Timer::Room(timer)),
            None => {
                self.room_timers.0.remove(&timer.key);
            }
        }
    }

    /// `char_to_room` starts both timers after applying light and darkness.
    /// A player in a shape counts. A borrowed monster does not.
    pub(super) fn on_arrival(&mut self, who: CharacterId, id: RoomId) {
        let player = self.character(who).is_some_and(|is| is.is_player());
        let Some(room) = self.room(id) else { return };
        for (what, delay) in starts(player, room.teleport, room.current()) {
            if let Some(pulses) = delay
                && let Some(timer) = self.room_timers.begin((id, what))
            {
                self.waits(i32::from(pulses), Timer::Room(timer));
            }
        }
    }

    pub(super) fn check_room_timers(&self, heart: &Heart<Timer>) -> Vec<String> {
        let mut counts = BTreeMap::<Key, usize>::new();
        for (_, what) in heart.timers().waiting() {
            if let Timer::Room(one) = what
                && let Some(key) = one.due(self)
            {
                *counts.entry(key).or_default() += 1;
            }
        }
        let mut wrong = Vec::new();
        for &(room, kind) in self.room_timers.0.keys() {
            let count = counts.get(&(room, kind)).copied().unwrap_or_default();
            if count != 1 || self.room(room).is_none() {
                wrong.push(format!("{kind:?} in {room:?} has {count} timers"));
            }
        }
        wrong
    }
}

/// What an arrival would start in a room with both clocks free, in order.
#[cfg(kani)]
pub fn room_clocks(
    player: bool,
    tele: Option<Teleport>,
    sector: i8,
    river: River,
) -> [(bool, Option<i8>); 2] {
    use crate::world::code::Coded;
    let current = river.in_sector(Coded::from_number(sector));
    starts(player, tele, current).map(|(what, after)| (what == WhatMoves::River, after))
}

#[cfg(kani)]
mod proofs {
    use super::{River, Teleport, TeleportFlags, WhatMoves, starts};
    use crate::world::number::RoomNumber;

    fn tries(drop_zero: bool) {
        let player: bool = kani::any();
        let mask: i8 = kani::any();
        let time: i8 = kani::any();
        let count: i8 = kani::any();
        let speed: i8 = kani::any();
        let water: bool = kani::any();
        let sends: bool = kani::any();
        let river = water.then_some(River {
            speed,
            direction: kani::any(),
        });
        let teleport = sends.then_some(Teleport {
            time,
            to: RoomNumber(kani::any()),
            flags: TeleportFlags(mask),
            count,
        });
        let [(first, mut when), (second, runs)] = starts(player, teleport, river);
        kani::cover!(when == Some(0) && count == 0, "a zero count");
        kani::cover!(when == Some(0) && time == 0, "a zero time");
        kani::cover!(runs == Some(i8::MIN), "the least speed");
        kani::cover!(when == Some(i8::MAX) && when == runs, "both together");
        kani::cover!(!player && water && sends, "a monster");
        if drop_zero && when == Some(0) {
            when = None;
        }
        assert!(first == WhatMoves::Teleport && second == WhatMoves::River);
        assert!(runs.is_some() == (player && water && speed != 0));
        if let Some(wait) = runs {
            assert!(wait == speed);
        }
        assert!(when.is_some() == (player && sends && (time != 0 || count != 0)));
        if let Some(wait) = when {
            let selected = if mask & 2 == 0 { time } else { count };
            assert!(wait == selected);
        }
    }

    #[kani::proof]
    fn both_clocks_and_all_their_times() {
        tries(false);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn missing_the_zero_delay_is_noticed() {
        tries(true);
    }
}
