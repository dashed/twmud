//! One effect, and how long it lasts: `affect_event` in handler.c and `stun_event` in skills.c.

use crate::flags::AffectFlags;

use super::change::Change;

/// What a spell, a potion, a skill or a trap does to somebody while it lasts. `W` is what says who
/// cast it: a handle in the game.
#[derive(Copy, Debug)]
pub struct Effect<W: Copy> {
    /// The spell or skill, by its number in spells.h.
    pub of: i16,
    /// How much longer. What the number counts depends on `lasts`.
    pub left: i16,
    pub change: Change,
    pub lasts: Lasts,
    /// Added to the saving throw of the holder, where one ends the effect.
    pub bonus: i32,
    /// Who cast it. They may be gone since.
    pub caster: Option<W>,
}

// Derived, it would clone the Option, which the tools for the proofs do not know.
impl<W: Copy> Clone for Effect<W> {
    fn clone(&self) -> Effect<W> {
        *self
    }
}

/// What an effect lasts for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lasts {
    /// For the hours that are left, and the one that has begun.
    Hours,
    /// For as long as who cast it has the mana that it costs each hour, and is in the same zone.
    Mana {
        cost: i32,
        /// What it makes of their body.
        form: Form,
    },
    /// For the rounds of a fight that are left: a stun.
    Rounds,
}

impl Lasts {
    /// A charm on somebody with no level costs zero. It still has its
    /// charm timer, but each hour counts down and a save keeps it.
    fn upkeep(self) -> Option<i32> {
        match self {
            Self::Hours | Self::Rounds | Self::Mana { cost: 0, .. } => None,
            Self::Mana { cost, .. } => Some(cost),
        }
    }

    pub fn is_a_form(self) -> bool {
        match self {
            Lasts::Mana { form, .. } => match form {
                Form::Unchanged => false,
                Form::Body | Form::Hands(_) => true,
            },
            Lasts::Hours | Lasts::Rounds => false,
        }
    }
}

/// What a shifter makes of their own body for a while. When it ends, more has to be done than to end
/// the effect, and dispel magic does nothing to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Form {
    /// It is an effect like any other, and they look as before.
    Unchanged,
    /// Their skin, or what grows out of it.
    Body,
    /// Their hands are weapons: `form` in skills.c.
    Hands(Hands),
}

/// The weapons that a shifter can make of their hands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Hands {
    Hammers,
    Blades,
    Lances,
    Claws,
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
    /// After how many pulses: `next_pulse(-1)` in the C++ server, which makes it 299, and
    /// `PULSE_VIOLENCE`.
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

impl<W: Copy> Effect<W> {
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

    /// Whether luck decides about what the hour or the round that is over does, and with which bonus
    /// for the holder: whether they shake off a charm that would end otherwise, or come round from a
    /// stun before its time, which they never do after the first round. `caster` is who cast it, if
    /// they are still there.
    pub fn asks(&self, caster: Option<Caster>) -> Option<i32> {
        let is_open = match self.lasts {
            Lasts::Rounds => self.left > 0 && self.bonus < 4,
            Lasts::Hours | Lasts::Mana { .. } => self.charms() && self.after_an_hour(caster).0 <= 0,
        };
        if is_open && caster.is_some() {
            Some(self.bonus)
        } else {
            None
        }
    }

    /// The hour or the round is over. `saves` is what luck said, and counts only for an effect that
    /// [`asks`](Effect::asks).
    pub fn passes(&mut self, caster: Option<Caster>, saves: bool) -> Passed {
        let saves = saves && self.asks(caster).is_some();
        match self.lasts {
            Lasts::Rounds => {
                let ends = caster.is_none() || self.left <= 0 || saves;
                if !ends {
                    self.bonus = self.bonus.wrapping_sub(1);
                    self.left -= 1;
                }
                Passed { paid: 0, ends }
            }
            Lasts::Hours | Lasts::Mana { .. } => {
                let (left, paid) = self.after_an_hour(caster);
                self.left = left;
                if left <= 0 && self.charms() {
                    if caster.is_none() || saves {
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
        }
    }

    /// How much longer after this hour, before anybody shakes anything off, and what the hour costs
    /// who cast it.
    fn after_an_hour(&self, caster: Option<Caster>) -> (i16, i32) {
        match (self.lasts.upkeep(), caster) {
            (Some(cost), Some(caster)) if caster.can_pay(cost) => (self.left, cost),
            (Some(_), _) => (-1, 0),
            (None, _) => (self.left.wrapping_sub(1), 0),
        }
    }

    /// What a save keeps of it. Nothing of what costs mana: that ends when somebody leaves.
    pub fn kept(&self) -> Option<Kept> {
        match self.lasts.upkeep() {
            Some(_) => None,
            None => Some(Kept {
                of: self.of,
                left: self.left,
                // A save has 32 bits with a sign for both. No flag is above these.
                change: Change {
                    on: self.change.on,
                    by: i64::from(self.change.by as i32),
                    flags: i64::from(self.change.flags as i32),
                },
            }),
        }
    }

    /// Of the same spell, and changes the same.
    pub fn is_like(&self, other: &Effect<W>) -> bool {
        self.of == other.of && self.change.on == other.change.on
    }

    /// Joined with one that is there already: `affect_join`.
    #[must_use]
    pub fn joined(mut self, other: &Effect<W>, joining: Joining) -> Effect<W> {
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

/// An effect in a save. Who cast it and what it added to a saving throw is not there, nor that it
/// counted rounds: a stun comes back with as many hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub of: i16,
    pub left: i16,
    pub change: Change,
}

/// What becomes of two effects that are made one: they last as long as both together and are as
/// strong, or half of that, which is the average.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Joining {
    pub half_the_time: bool,
    pub half_the_strength: bool,
}
