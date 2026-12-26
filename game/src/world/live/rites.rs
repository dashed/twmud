//! Magic that goes on by itself, pulse by pulse, while it has time and whoever cast it is here:
//! `spevent_type` in the server. What others read of it is in [`together`](crate::spells::together).
//!
//! | What | It begins when | It ends when |
//! |---|---|---|
//! | somebody waits for others who cast the same | they cast it alone | they are elsewhere, or somebody joins them |
//! | each room where they are becomes a forest | there are enough of them | its time is over, or somebody joins them again |
//! | a room is a forest | one of those is in it | its time is over, or the room goes |
//!
//! All that is somebody's ends with them, whichever way they go: [`Left`](super::Left) has the rooms.

use std::collections::BTreeMap;

use super::arena::Id;
use super::{CharacterId, RoomId, Timer, World};
use crate::skills::Skill;
use crate::world::code::{Coded, Sector};
use crate::world::flags::RoomFlags;

#[derive(Clone, Debug)]
pub struct Rite {
    of: CharacterId,
    does: Does,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    Waits {
        spell: Skill,
        room: RoomId,
        /// How many had cast it before them.
        place: usize,
    },
    /// So many pulses are left, and one more in which it ends.
    Spreads { left: i32 },
    /// The same for a room.
    Grows { room: RoomId, left: i32 },
}

/// What of a room is not its own while it is a forest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Own {
    rite: RiteId,
    sector: Coded<Sector>,
    is_indoors: bool,
}

/// The rooms that are forests by magic. Each is one once, so what is in here is always its own.
#[derive(Clone, Debug, Default)]
pub(super) struct Forests(BTreeMap<RoomId, Own>);

/// The timer of such magic. Only the world makes one, when it begins, and nobody can copy it.
///
/// ```compile_fail,E0451
/// use game::world::live::{Performing, RiteId};
/// fn another(rite: RiteId) -> Performing {
///     Performing { rite }
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the magic would never end"]
pub struct Performing {
    rite: RiteId,
}

pub type RiteId = Id<Rite>;

/// Its time is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    /// They make no more forests.
    For(CharacterId),
    /// This room is what it was.
    In(RoomId),
}

impl Performing {
    pub(super) fn is_there(&self, world: &World) -> bool {
        world.rites.get(self.rite).is_some()
    }
}

impl World {
    /// Whether somebody waits for others with this spell, or it goes on already. The number is that of those who
    /// had cast it before them.
    pub fn takes_part(&self, who: CharacterId, spell: Skill) -> Option<usize> {
        self.own_part(who, spell).map(|(_, place)| place)
    }

    fn own_part(&self, who: CharacterId, spell: Skill) -> Option<(RiteId, usize)> {
        let of_them = self.rites.iter().filter(|(_, rite)| rite.of == who);
        let mut parts = of_them.filter_map(|(id, rite)| match rite.does {
            Does::Waits {
                spell: of, place, ..
            } => (of == spell).then_some((id, place)),
            Does::Spreads { .. } => (spell == Skill::Enforest).then_some((id, 0)),
            Does::Grows { .. } => None,
        });
        parts.next()
    }

    /// They wait where they are for others with this spell, and no longer elsewhere.
    pub fn waits_for_others(&mut self, who: CharacterId, spell: Skill, place: usize) {
        let Some(room) = self.room_of(who) else {
            return;
        };
        self.takes_part_anew(who, spell, Does::Waits { spell, room, place });
    }

    /// From the next pulse on, each room where they are becomes a forest, for so many pulses.
    pub fn spreads_forests(&mut self, who: CharacterId, pulses: i32) {
        self.takes_part_anew(who, Skill::Enforest, Does::Spreads { left: pulses });
    }

    fn takes_part_anew(&mut self, who: CharacterId, spell: Skill, does: Does) {
        if let Some((before, _)) = self.own_part(who, spell) {
            self.rites.remove(before);
        }
        if self.character(who).is_some() {
            let _ = self.rite_begins(Rite { of: who, does });
        }
    }

    fn rite_begins(&mut self, rite: Rite) -> Option<RiteId> {
        // After 2^64 of them there are no more.
        let rite = self.rites.insert(rite).ok()?;
        self.waits(1, Timer::Rite(Performing { rite }));
        Some(rite)
    }

    /// A pulse of it is over. What it says if that was the last one. Nobody reads of it when whoever waited
    /// has gone elsewhere.
    pub fn rite_goes_on(&mut self, timer: Performing) -> Option<Over> {
        let rite = self.rites.get(timer.rite)?;
        let (of, does) = (rite.of, rite.does);
        let here = self.room_of(of);
        let (next, over) = match does {
            Does::Waits { room, .. } => ((here == Some(room)).then_some(does), None),
            Does::Spreads { left } if left >= 0 => {
                let left = left - 1;
                if let Some(room) = here {
                    self.grows(of, room, left);
                }
                (Some(Does::Spreads { left }), None)
            }
            Does::Spreads { .. } => (None, Some(Over::For(of))),
            Does::Grows { room, left } if left > 0 => {
                let left = left - 1;
                (Some(Does::Grows { room, left }), None)
            }
            Does::Grows { room, .. } => (None, Some(Over::In(room))),
        };
        match (next, self.rites.get_mut(timer.rite)) {
            (Some(next), Some(rite)) => {
                rite.does = next;
                self.waits(1, Timer::Rite(timer));
            }
            _ => {
                self.end_rite(timer.rite);
            }
        }
        over
    }

    /// The room is a forest for so many pulses more, if it is not one by magic already.
    fn grows(&mut self, of: CharacterId, room: RoomId, left: i32) {
        if self.forests.0.contains_key(&room) {
            return;
        }
        let does = Does::Grows { room, left };
        let Some(rite) = self.rite_begins(Rite { of, does }) else {
            return;
        };
        let Some(is) = self.room_mut(room) else {
            self.rites.remove(rite);
            return;
        };
        let own = Own {
            rite,
            sector: is.sector,
            is_indoors: is.flags.has(RoomFlags::INDOORS),
        };
        is.sector = Sector::Forest.into();
        is.flags = is.flags.without(RoomFlags::INDOORS);
        self.forests.0.insert(room, own);
    }

    /// The empty room can now leave. End its spell while it can still be found.
    /// The druid's own rite can go on in other rooms.
    pub(super) fn ends_in(&mut self, room: RoomId) {
        if let Some(own) = self.forests.0.get(&room) {
            self.end_rite(own.rite);
        }
    }

    /// The room that is no forest any more, if it was that.
    fn end_rite(&mut self, id: RiteId) -> Option<RoomId> {
        let Does::Grows { room, .. } = self.rites.remove(id)?.does else {
            return None;
        };
        let own = self.forests.0.remove(&room)?;
        let is = self.room_mut(room)?;
        is.sector = own.sector;
        if own.is_indoors {
            is.flags = is.flags.with(RoomFlags::INDOORS);
        }
        Some(room)
    }

    /// All that goes on by somebody ends. These rooms are what they were again: the newest first, as whoever
    /// is there reads of it.
    #[must_use = "whoever is in these rooms has to read of it"]
    pub fn end_rites(&mut self, who: CharacterId) -> Vec<RoomId> {
        let of_them = self.rites.iter().rev().filter(|(_, rite)| rite.of == who);
        let of_them: Vec<RiteId> = of_them.map(|(id, _)| id).collect();
        of_them
            .into_iter()
            .filter_map(|id| self.end_rite(id))
            .collect()
    }

    /// What does not fit, for [`World::check`].
    pub(super) fn check_rites(&self) -> Vec<String> {
        let mut wrong = Vec::new();
        let mut forests: Vec<RoomId> = self.forests.0.keys().copied().collect();
        for (id, rite) in self.rites.iter() {
            if self.character(rite.of).is_none() {
                wrong.push(format!("{id:?} goes on by {:?}, who is gone", rite.of));
            }
            if let Does::Grows { room, .. } = rite.does {
                if self.room(room).is_none() {
                    wrong.push(format!("{id:?} still holds the lost room {room:?}"));
                }
                if let Some(own) = self.forests.0.get(&room)
                    && own.rite != id
                {
                    wrong.push(format!("{room:?} holds another rite than {id:?}"));
                }
                match forests.iter().position(|one| *one == room) {
                    Some(at) => drop(forests.swap_remove(at)),
                    None => wrong.push(format!(
                        "{id:?} is for {room:?}, which has nothing to go back to"
                    )),
                }
            }
        }
        for room in forests {
            wrong.push(format!("{room:?} stays a forest for ever"));
        }
        wrong
    }
}
