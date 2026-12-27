//! Magic that goes on by itself, from time to time, while it has time and whoever cast it is here:
//! `spevent_type` in the server. What others read of it is in [`together`](crate::spells::together).
//!
//! | What | It begins when | It ends when |
//! |---|---|---|
//! | somebody waits for others who cast the same | they cast it alone | they are elsewhere, or somebody joins them |
//! | a group prepares an ambush | they prepare | they are away at the next second, or a monk leads them |
//! | somebody waits for others to probe a monster | they begin it alone | the same, or the monster is gone |
//! | each room where they are becomes a forest | there are enough of them | its time is over, or somebody joins them again |
//! | a trap waits for its time | somebody sets it | the clock reaches its time |
//! | a room is a forest | one of those is in it | its time is over, or the room goes |
//! | energy goes through a room | they let it off | after three waves, or when they or the room are gone |
//! | a spell leaves energy on the caster | it strikes or ends | a monk takes it, or five seconds pass |
//! | a monk is absorbing charges | they start | they cannot pay the next hour, or leave |
//! | an aura is around somebody | they want it | they want it no longer, or whoever has the [`Beat`] says so |
//!
//! All that is somebody's ends with them, whichever way they go: [`Left`](super::Left) has the rooms.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use super::arena::Id;
use super::{CharacterId, RoomId, Timer, World};
use crate::skills::{Aura, Known, Skill};
use crate::world::code::{Coded, Sector};
use crate::world::flags::RoomFlags;

mod elements;
pub use elements::{Absorbing, Collected};

#[cfg(kani)]
mod proofs;

#[derive(Clone, Debug)]
pub struct Rite {
    of: CharacterId,
    does: Does,
}

impl Rite {
    /// A wave stays in its first room, even if the caster has gone elsewhere.
    fn pulses_in(&self, here: RoomId) -> bool {
        matches!(self.does, Does::Pulses { room, .. } if room == here)
    }

    /// Only the caster has chosen somebody to probe.
    fn probe_by(&self, who: CharacterId) -> Option<CharacterId> {
        match self.does {
            Does::Probes { whom, .. } if self.of == who => Some(whom),
            _ => None,
        }
    }

    /// A probe is tied to both the caster and the monster.
    fn depends_on(&self, who: CharacterId) -> bool {
        self.of == who || matches!(self.does, Does::Probes { whom, .. } if whom == who)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    Remains {
        spell: Skill,
        on: CharacterId,
    },
    Absorbs(Absorbing),
    Waits {
        spell: Skill,
        room: RoomId,
        /// How many had cast it before them.
        place: usize,
    },
    Probes {
        whom: CharacterId,
        room: RoomId,
    },
    /// So many pulses are left, and one more in which it ends.
    Spreads {
        left: i32,
    },
    /// The same for a room.
    Grows {
        room: RoomId,
        left: i32,
    },
    Trap(Trap),
    Pulses {
        room: RoomId,
        wave: Wave,
    },
    Surrounds {
        aura: Aura,
        /// Where they were when it began.
        began: RoomId,
        /// How well they knew it then.
        known: Known,
        /// How often it has done something since they paid.
        unpaid: Unpaid,
    },
}

/// How many beats have passed since the previous payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Unpaid {
    None,
    One,
    Two,
}

impl Unpaid {
    /// Each third beat costs as much as starting the aura.
    fn charge(&mut self, cost: u8) -> u8 {
        let (next, due) = match self {
            Self::None => (Self::One, 0),
            Self::One => (Self::Two, 0),
            Self::Two => (Self::None, cost),
        };
        *self = next;
        due
    }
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
#[derive(Debug, PartialEq, Eq)]
#[must_use = "somebody reads of it, or a skill continues"]
pub enum Over {
    /// They make no more forests.
    For(CharacterId),
    /// This room is what it was.
    In(RoomId),
    /// Whoever set this trap reads that it has gone off.
    Trap(CharacterId, Trap),
    /// A monk has taken one or more charges, or has run out of mana.
    Charged(Collected),
    /// Only until the next time, if whoever has this wants that.
    Until(Acting),
}

/// Only these need the rest of the game to decide how they continue.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the skill would neither go on nor end"]
pub enum Acting {
    Aura(Beat),
    Pulse(Pulsing),
}

/// The energy stays in its original room even when whoever let it off moves away.
#[derive(Debug, PartialEq, Eq)]
pub struct Pulsing {
    timer: Performing,
}

impl Pulsing {
    pub(crate) fn active(&self, world: &World) -> Option<(CharacterId, RoomId, Wave)> {
        let rite = world.rites.get(self.timer.rite)?;
        let Does::Pulses { room, wave } = rite.does else {
            return None;
        };
        Some((rite.of, room, wave))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wave {
    First,
    Shock,
    Last,
}

impl Wave {
    /// Seconds since they let it off, or since the last wave actually happened.
    fn delay(self) -> NonZeroU32 {
        let seconds = match self {
            Self::First => 3,
            Self::Shock => 2,
            Self::Last => 5,
        };
        NonZeroU32::new(seconds).unwrap_or(NonZeroU32::MIN)
    }

    fn next(self) -> Option<Self> {
        match self {
            Self::First => Some(Self::Shock),
            Self::Shock => Some(Self::Last),
            Self::Last => None,
        }
    }
}

/// An aura does something now. It goes on with [`World::aura_goes_on`] and is over with
/// [`World::aura_is_over`], and nobody can do both.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the aura would neither go on nor end"]
pub struct Beat {
    timer: Performing,
}

/// The world supplies this at the moment the aura acts.
pub(crate) struct ActiveAura {
    pub who: CharacterId,
    pub aura: Aura,
    /// How well they knew it when it began.
    pub known: Known,
    /// Whether they are in another zone than when it began.
    pub is_abroad: bool,
}

impl Beat {
    /// An aura may have ended since its timer came due.
    pub(crate) fn active(&self, world: &World) -> Option<ActiveAura> {
        let rite = world.rites.get(self.timer.rite)?;
        let Does::Surrounds {
            aura, began, known, ..
        } = rite.does
        else {
            return None;
        };
        let zone = |room| world.room(room).map(|room| room.zone);
        Some(ActiveAura {
            who: rite.of,
            aura,
            known,
            is_abroad: world.room_of(rite.of).and_then(zone) != zone(began),
        })
    }
}

/// What somebody can set with `trap`. The timer is theirs wherever they go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    Sleep,
    Fire,
    Poison,
}

impl Trap {
    fn seconds(self) -> NonZeroU32 {
        let delay = match self {
            Trap::Sleep => 10,
            Trap::Fire => 12,
            Trap::Poison => 8,
        };
        NonZeroU32::new(delay).unwrap_or(NonZeroU32::MIN)
    }
}

impl Performing {
    /// The tag given to a new spell event. The set trap keeps the zero from spevent_new.
    pub(crate) fn event_number(&self, world: &World) -> Option<i32> {
        Some(match world.rites.get(self.rite)?.does {
            Does::Waits { spell, .. } | Does::Remains { spell, .. } => spell.number().into(),
            Does::Spreads { .. } | Does::Grows { .. } => Skill::Enforest.number().into(),
            Does::Probes { .. } => Skill::Probe.number().into(),
            Does::Surrounds { aura, .. } => aura.number(),
            Does::Pulses { .. } => Skill::Pulse.number().into(),
            Does::Absorbs(_) => Skill::ChargeElements.number().into(),
            Does::Trap(..) => 0,
        })
    }

    pub(super) fn id(&self) -> RiteId {
        self.rite
    }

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
            Does::Grows { .. }
            | Does::Surrounds { .. }
            | Does::Probes { .. }
            | Does::Trap(..)
            | Does::Remains { .. }
            | Does::Absorbs(_)
            | Does::Pulses { .. } => None,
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

    fn own_probe(&self, who: CharacterId) -> Option<(RiteId, CharacterId)> {
        self.rites
            .iter()
            .find_map(|(id, rite)| Some((id, rite.probe_by(who)?)))
    }

    /// Whoever is being probed cannot start or join a probe either.
    pub(crate) fn in_probe(&self, who: CharacterId) -> bool {
        self.rites
            .iter()
            .any(|(_, rite)| matches!(rite.does, Does::Probes { .. }) && rite.depends_on(who))
    }

    /// Whom they want to probe, and wait for somebody to help them with it.
    pub fn probes(&self, who: CharacterId) -> Option<CharacterId> {
        self.own_probe(who).map(|(_, whom)| whom)
    }

    /// Wait where they are. Leaving this room ends the wait on the next pulse.
    /// The monster can move while they wait, but leaving the game ends it at once.
    pub(crate) fn waits_to_probe(&mut self, who: CharacterId, whom: CharacterId) {
        let Some(room) = self.room_of(who) else {
            return;
        };
        if self.in_probe(who) || self.room_of(whom) != Some(room) {
            return;
        }
        let does = Does::Probes { whom, room };
        let _ = self.rite_begins(Rite { of: who, does }, 1);
    }

    pub(crate) fn probes_no_more(&mut self, who: CharacterId) {
        if let Some((own, _)) = self.own_probe(who) {
            self.rites.remove(own);
        }
    }

    /// From the next pulse on, each room where they are becomes a forest, for so many pulses.
    pub fn spreads_forests(&mut self, who: CharacterId, pulses: i32) {
        self.takes_part_anew(who, Skill::Enforest, Does::Spreads { left: pulses });
    }

    /// Somebody led them, or nobody will.
    pub(crate) fn waits_no_longer(&mut self, who: CharacterId, spell: Skill) {
        if let Some((before, _)) = self.own_part(who, spell) {
            self.rites.remove(before);
        }
    }

    fn takes_part_anew(&mut self, who: CharacterId, spell: Skill, does: Does) {
        self.waits_no_longer(who, spell);
        if self.character(who).is_some() {
            let _ = self.rite_begins(Rite { of: who, does }, 1);
        }
    }

    /// Every trap belongs to the one who set it, even after another is set.
    pub(crate) fn lays_a_trap(&mut self, who: CharacterId, trap: Trap) -> bool {
        let rite = Rite {
            of: who,
            does: Does::Trap(trap),
        };
        self.character(who).is_some() && self.rite_begins(rite, 1).is_some()
    }

    fn rite_begins(&mut self, rite: Rite, pulses: i32) -> Option<RiteId> {
        // After 2^64 of them there are no more.
        let does = rite.does;
        let rite = self.rites.insert(rite).ok()?;
        self.next_part(Performing { rite }, does, pulses);
        Some(rite)
    }

    fn next_part(&mut self, timer: Performing, does: Does, pulses: i32) {
        match does {
            Does::Waits {
                spell: Skill::GroupAttack,
                ..
            } => self.waits_seconds(NonZeroU32::MIN, timer),
            Does::Remains { .. } => {
                self.waits_seconds(NonZeroU32::new(5).unwrap_or(NonZeroU32::MIN), timer)
            }
            Does::Pulses { wave, .. } => self.waits_seconds(wave.delay(), timer),
            Does::Trap(trap) => self.waits_seconds(trap.seconds(), timer),
            _ => self.waits(pulses, Timer::Rite(timer)),
        }
    }

    /// Several pulses of energy may be on their way from the same person.
    pub(crate) fn sends_pulse(&mut self, who: CharacterId) {
        if let Some(room) = self.room_of(who) {
            let does = Does::Pulses {
                room,
                wave: Wave::First,
            };
            let _ = self.rite_begins(Rite { of: who, does }, 1);
        }
    }

    pub fn pulses_of(&self, who: CharacterId) -> usize {
        self.rites
            .iter()
            .filter(|(_, rite)| rite.of == who && matches!(rite.does, Does::Pulses { .. }))
            .count()
    }

    /// Use the same timer at most once. A blow can already have ended it.
    pub(crate) fn after_wave(&mut self, pulse: Pulsing) {
        let timer = pulse.timer;
        let Some(rite) = self.rites.get_mut(timer.rite) else {
            return;
        };
        let Does::Pulses { room, wave } = rite.does else {
            return;
        };
        if let Some(wave) = wave.next() {
            let next = Does::Pulses { room, wave };
            rite.does = next;
            self.next_part(timer, next, 1);
        } else {
            self.end_rite(timer.rite);
        }
    }

    /// This room is gone. A new one with the same number has its own identity.
    fn cancel_pulses_in(&mut self, gone: RoomId) {
        let here = self
            .rites
            .iter()
            .filter_map(|(id, rite)| rite.pulses_in(gone).then_some(id));
        for id in here.collect::<Vec<_>>() {
            self.end_rite(id);
        }
    }

    fn own_aura(&self, who: CharacterId, which: Aura) -> Option<RiteId> {
        let mut rites = self.rites.iter();
        let is_it = |does: &Does| matches!(does, Does::Surrounds { aura, .. } if *aura == which);
        let own = rites.find(|(_, rite)| rite.of == who && is_it(&rite.does));
        own.map(|(id, _)| id)
    }

    /// Whether this one is around them.
    pub fn has_aura(&self, who: CharacterId, aura: Aura) -> bool {
        self.own_aura(who, aura).is_some()
    }

    /// It is around them from now on, once, and does something for the first time after so many pulses.
    pub fn takes_aura(&mut self, who: CharacterId, aura: Aura, known: Known, pulses: i32) {
        let Some(began) = self.room_of(who) else {
            return;
        };
        self.drops_aura(who, aura);
        let does = Does::Surrounds {
            aura,
            began,
            known,
            unpaid: Unpaid::None,
        };
        let _ = self.rite_begins(Rite { of: who, does }, pulses);
    }

    pub fn drops_aura(&mut self, who: CharacterId, aura: Aura) {
        if let Some(own) = self.own_aura(who, aura) {
            self.rites.remove(own);
        }
    }

    /// Pay for each third beat and schedule the next. Neither happens if a blow ended the aura.
    pub fn aura_goes_on(&mut self, beat: Beat, pulses: i32, cost: u8) {
        let Some(rite) = self.rites.get_mut(beat.timer.rite) else {
            return;
        };
        let Does::Surrounds { unpaid, .. } = &mut rite.does else {
            return;
        };
        let who = rite.of;
        let due = unpaid.charge(cost);
        if due > 0 {
            self.pay_upkeep(who, due);
        }
        self.waits(pulses, Timer::Rite(beat.timer));
    }

    pub fn aura_is_over(&mut self, beat: Beat) {
        self.rites.remove(beat.timer.rite);
    }

    /// The time until now is over for it. What it says if that was the last one. Nobody reads of it when whoever waited
    /// has gone elsewhere.
    pub fn rite_goes_on(&mut self, timer: Performing) -> Option<Over> {
        let rite = self.rites.get(timer.rite)?;
        let (of, does) = (rite.of, rite.does);
        let here = self.room_of(of);
        let (next, over) = match does {
            Does::Remains { .. } => (None, None),
            Does::Absorbs(charges) => self.absorbs(of, charges),
            Does::Waits { room, .. } => ((here == Some(room)).then_some(does), None),
            Does::Probes { whom, room } => {
                let goes_on = here == Some(room) && self.character(whom).is_some();
                (goes_on.then_some(does), None)
            }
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
            Does::Trap(trap) => (None, Some(Over::Trap(of, trap))),
            Does::Surrounds { .. } => return Some(Over::Until(Acting::Aura(Beat { timer }))),
            Does::Pulses { .. } => return Some(Over::Until(Acting::Pulse(Pulsing { timer }))),
        };
        match (next, self.rites.get_mut(timer.rite)) {
            (Some(next), Some(rite)) => {
                rite.does = next;
                self.next_part(timer, next, 1);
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
        let Some(rite) = self.rite_begins(Rite { of, does }, 1) else {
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
        self.cancel_pulses_in(room);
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
        let of_them = self
            .rites
            .iter()
            .rev()
            .filter(|(_, rite)| rite.depends_on(who));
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
            if let Does::Probes { whom, .. } = rite.does
                && self.character(whom).is_none()
            {
                wrong.push(format!("{id:?} waits to probe {whom:?}, who is gone"));
            }
            if let Does::Pulses { room, .. } = rite.does
                && self.room(room).is_none()
            {
                wrong.push(format!("{id:?} pulses in {room:?}, which is gone"));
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
