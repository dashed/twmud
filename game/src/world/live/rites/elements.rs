//! A spell leaves one charge on its caster for five seconds. A monk comes once a
//! pulse to gather these in spell order and room order, and spends the oldest first.

use super::{CharacterId, Does, Over, Rite, RiteId, Skill, World};
use crate::class::Class;
use crate::pulse::PULSES_IN_AN_HOUR;

#[cfg(kani)]
mod proofs;

const MOST_CHARGES: usize = 10;

/// Spell and sides of each die in the kick, already including the extra side.
/// Energy drain also leaves a charge, but monks never gather it.
const SPELLS: [(Skill, u8); 6] = [
    (Skill::Flamestrike, 13),
    (Skill::Fireball, 19),
    (Skill::FrostCloud, 16),
    (Skill::AcidBlast, 16),
    (Skill::Electrocute, 13),
    (Skill::CallLightning, 21),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Charge {
    spell: Skill,
    sides: u8,
    direct: bool,
}

/// Only active pulses count towards the next payment. Stopping leaves the clock and charges alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Absorbing {
    on: bool,
    unpaid: u16,
    held: [Option<Charge>; MOST_CHARGES],
}

enum Tick {
    Off,
    Gather,
    PayFirst,
}

impl Absorbing {
    const NEW: Self = Self {
        on: true,
        unpaid: 0,
        held: [None; MOST_CHARGES],
    };

    pub fn on(&self) -> bool {
        self.on
    }

    pub fn unpaid(&self) -> u16 {
        self.unpaid
    }

    /// The spell and whether it was aimed at the monk, oldest first.
    pub fn spells(&self) -> impl Iterator<Item = (Skill, bool)> {
        self.held
            .iter()
            .flatten()
            .map(|one| (one.spell, one.direct))
    }

    fn next(&mut self) -> Tick {
        if !self.on {
            return Tick::Off;
        }
        self.unpaid += 1;
        if self.unpaid == PULSES_IN_AN_HOUR {
            self.unpaid = 0;
            Tick::PayFirst
        } else {
            Tick::Gather
        }
    }

    fn limit(level: u8, god: bool) -> usize {
        if god || level >= 125 {
            MOST_CHARGES
        } else {
            MOST_CHARGES * usize::from(level) / 125
        }
    }

    fn room(&self, limit: usize) -> Option<usize> {
        let mut place = 0;
        while place < MOST_CHARGES && place < limit {
            if self.held[place].is_none() {
                return Some(place);
            }
            place += 1;
        }
        None
    }

    fn keep(&mut self, one: Charge, limit: usize) -> bool {
        let Some(place) = self.room(limit) else {
            return false;
        };
        self.held[place] = Some(one);
        true
    }

    fn spend(&mut self) -> Option<Charge> {
        let first = self.held[0]?;
        let mut place = 1;
        while place < MOST_CHARGES {
            self.held[place - 1] = self.held[place];
            place += 1;
        }
        self.held[MOST_CHARGES - 1] = None;
        Some(first)
    }
}

/// What the monk reads immediately after a pulse.
#[derive(Debug, PartialEq, Eq)]
pub enum Collected {
    RanOut(CharacterId),
    Took {
        who: CharacterId,
        from: Vec<(CharacterId, Skill, bool)>,
        full: bool,
    },
}

impl World {
    /// A second spell of the same kind neither changes the first target nor extends the time.
    pub(crate) fn leaves_energy(&mut self, of: CharacterId, on: CharacterId, spell: Skill) {
        if self.character(of).is_some() && self.residue(of, spell).is_none() {
            let _ = self.rite_begins(
                Rite {
                    of,
                    does: Does::Remains { spell, on },
                },
                1,
            );
        }
    }

    pub fn energy_of(&self, who: CharacterId) -> impl Iterator<Item = (Skill, CharacterId)> {
        self.rites
            .iter()
            .rev()
            .filter_map(move |(_, rite)| match rite.does {
                Does::Remains { spell, on } if rite.of == who => Some((spell, on)),
                _ => None,
            })
    }

    fn residue(&self, who: CharacterId, which: Skill) -> Option<(RiteId, CharacterId)> {
        self.rites.iter().find_map(|(id, rite)| match rite.does {
            Does::Remains { spell, on } if rite.of == who && spell == which => Some((id, on)),
            _ => None,
        })
    }

    fn gathering(&self, who: CharacterId) -> Option<RiteId> {
        self.rites.iter().find_map(|(id, rite)| {
            (rite.of == who && matches!(rite.does, Does::Absorbs(_))).then_some(id)
        })
    }

    pub fn absorption(&self, who: CharacterId) -> Option<&Absorbing> {
        let Does::Absorbs(charges) = &self.rites.get(self.gathering(who)?)?.does else {
            return None;
        };
        Some(charges)
    }

    fn absorption_mut(&mut self, who: CharacterId) -> Option<&mut Absorbing> {
        let id = self.gathering(who)?;
        let Does::Absorbs(charges) = &mut self.rites.get_mut(id)?.does else {
            return None;
        };
        Some(charges)
    }

    pub(crate) fn takes_charges(&mut self, who: CharacterId, on: bool) {
        if let Some(charges) = self.absorption_mut(who) {
            charges.on = on;
        } else if on && self.character(who).is_some() {
            let _ = self.rite_begins(
                Rite {
                    of: who,
                    does: Does::Absorbs(Absorbing::NEW),
                },
                1,
            );
        }
    }

    /// Spend it before the blow. A returned blow can take the monk and every charge away.
    pub(crate) fn spends_charge(&mut self, who: CharacterId) -> Option<(Skill, i32, i32)> {
        let one = self.absorption_mut(who)?.spend()?;
        let strength = if one.direct { 2 } else { 1 };
        Some((one.spell, i32::from(one.sides), strength))
    }

    pub(super) fn absorbs(
        &mut self,
        who: CharacterId,
        mut charges: Absorbing,
    ) -> (Option<Does>, Option<Over>) {
        match charges.next() {
            Tick::Off => return (Some(Does::Absorbs(charges)), None),
            Tick::PayFirst => {
                self.pay_mana(who, Skill::ChargeElements.terms().mana.into());
                if self
                    .character(who)
                    .is_none_or(|one| one.energy().mana() <= 0)
                {
                    return (None, Some(Over::Charged(Collected::RanOut(who))));
                }
            }
            Tick::Gather => {}
        }
        let taken = self.gather_energy(who, &mut charges);
        (Some(Does::Absorbs(charges)), taken.map(Over::Charged))
    }

    fn gather_energy(&mut self, who: CharacterId, charges: &mut Absorbing) -> Option<Collected> {
        let level = self.level_of(who);
        let limit = Absorbing::limit(level, self.rank(who).trust.is_god());
        charges.room(limit)?;
        let room = self.room_of(who)?;
        let people: Vec<_> = self.people(room).filter(|&one| one != who).collect();
        let mut from = Vec::new();
        for (spell, sides) in SPELLS {
            let needed = spell.terms().levels;
            if level < needed.of(Class::Mage).min(needed.of(Class::Druid)) {
                continue;
            }
            for &caster in &people {
                let Some((id, target)) = self.residue(caster, spell) else {
                    continue;
                };
                let direct = target == who;
                if !direct && !self.are_grouped(who, caster) {
                    continue;
                }
                if charges.keep(
                    Charge {
                        spell,
                        sides,
                        direct,
                    },
                    limit,
                ) {
                    self.end_rite(id);
                    from.push((caster, spell, direct));
                    if charges.room(limit).is_none() {
                        return Some(Collected::Took {
                            who,
                            from,
                            full: true,
                        });
                    }
                }
            }
        }
        (!from.is_empty()).then_some(Collected::Took {
            who,
            from,
            full: false,
        })
    }
}
