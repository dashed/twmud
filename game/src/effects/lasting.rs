//! One effect, and how long it lasts: `affect_event` in handler.c and `stun_event` in skills.c.

use crate::world::flags::AffectFlags;
use crate::world::live::CharacterId;

use super::change::Change;

/// What a spell, a potion, a skill or a trap does to somebody while it lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    /// The spell or skill, by its number in spells.h.
    pub of: i16,
    /// How much longer. What the number counts depends on `lasts`.
    pub left: i16,
    pub change: Change,
    pub lasts: Lasts,
    /// Added to the saving throw of the holder, where one ends the effect.
    pub bonus: i32,
    /// Who cast it. They may be gone since.
    pub caster: Option<CharacterId>,
}

/// What an effect lasts for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lasts {
    /// For the hours that are left, and the one that has begun.
    Hours,
    /// For as long as who cast it has the mana that it costs each hour, and is in the same zone.
    Mana {
        cost: i32,
        /// One of the forms that a psionicist takes on. When it ends, more has to be done than to
        /// end the effect, and dispel magic does nothing to it.
        form: bool,
    },
    /// For the rounds of a fight that are left: a stun.
    Rounds,
}

/// Somebody who cast an effect, when its hour is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caster {
    pub mana: i16,
    /// In the same zone as the holder.
    pub is_near: bool,
}

impl Caster {
    /// They always keep a point.
    fn can_pay(self, cost: i32) -> bool {
        self.is_near && i32::from(self.mana) > cost
    }
}

/// When an effect is looked at again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    InAnHour,
    InARound,
}

impl Due {
    /// For [`Heart::in_pulses`](crate::pulse::Heart::in_pulses). It is `next_pulse(-1)` in the C++
    /// server, which makes it 299, and `PULSE_VIOLENCE`.
    pub fn pulses(self) -> i32 {
        match self {
            Due::InAnHour => -1,
            Due::InARound => 12,
        }
    }
}

/// What an hour or a round did to an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passed {
    /// The mana that it cost who cast it.
    pub paid: i32,
    pub ends: bool,
}

impl Effect {
    /// Whether it makes somebody follow the will of another one.
    pub fn charms(&self) -> bool {
        AffectFlags(self.change.flags as u64).has(AffectFlags::CHARM)
    }

    pub fn due(&self) -> Due {
        match self.lasts {
            Lasts::Rounds => Due::InARound,
            Lasts::Hours | Lasts::Mana { .. } => Due::InAnHour,
        }
    }

    /// An hour has passed. `caster` is who cast it, if they are still there. `saves` is asked, with
    /// the bonus, whether the holder shakes off a charm that would end.
    pub fn hour(&mut self, caster: Option<Caster>, saves: impl FnOnce(i32) -> bool) -> Passed {
        let mut paid = 0;
        match self.lasts {
            Lasts::Mana { cost, .. } if caster.is_some_and(|caster| caster.can_pay(cost)) => {
                paid = cost;
            }
            Lasts::Mana { .. } => self.left = -1,
            Lasts::Hours | Lasts::Rounds => self.left = self.left.wrapping_sub(1),
        }
        if self.left <= 0 && self.charms() {
            if caster.is_none() || saves(self.bonus) {
                self.left = -1;
            } else {
                self.bonus = self.bonus.wrapping_add(1);
                self.left = 0;
            }
        }
        Passed {
            paid,
            ends: self.left < 0,
        }
    }

    /// A round has passed for somebody who is stunned. `saves` is asked, with the bonus, whether
    /// they come round before their time: never after the first round.
    pub fn round(&mut self, caster: Option<Caster>, saves: impl FnOnce(i32) -> bool) -> Passed {
        let ends = caster.is_none() || self.left <= 0 || (self.bonus < 4 && saves(self.bonus));
        if !ends {
            self.bonus = self.bonus.wrapping_sub(1);
            self.left -= 1;
        }
        Passed { paid: 0, ends }
    }

    /// Joined with one that is there already: `affect_join`.
    #[must_use]
    pub fn joined(mut self, other: &Effect, joining: Joining) -> Effect {
        let left = i32::from(self.left) + i32::from(other.left);
        let by = self.change.by.wrapping_add(other.change.by);
        self.left = left as i16;
        if joining.half_the_time {
            self.left /= 2;
        }
        self.change.by = if joining.half_the_strength {
            by / 2
        } else {
            by
        };
        self
    }
}

/// What becomes of two effects that are made one: they last as long as both together and are as
/// strong, or half of that, which is the average.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Joining {
    pub half_the_time: bool,
    pub half_the_strength: bool,
}
