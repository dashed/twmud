//! Somebody tries something on somebody else: how likely it is to go well between these two, and for
//! how long whoever is struck lies there.

use rules::abilities::CutAbilities;

use super::table::Skill;
use crate::random::Random;
use crate::world::flags::Immunities;
use crate::world::live::{CharacterId, World};
use crate::world::template::Immunity;

/// What of somebody counts when they try something on another one, or another one on them.
#[derive(Clone, Copy, Debug)]
pub struct Contender {
    /// The highest that they have in any class.
    pub level: u8,
    pub abilities: CutAbilities,
    pub armor: i16,
    pub weight: i32,
    pub height: i32,
    pub immunity: Immunity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ability {
    Strength,
    Dexterity,
    Intelligence,
    Wisdom,
    Constitution,
    Charisma,
}

/// What somebody tries on another one.
#[derive(Clone, Copy, Debug)]
pub struct Contest {
    /// How likely it is in percent, if the two are of one level and like each other.
    pub between_equals: i32,
    /// Whoever has more of these is better at it, and at not letting it happen. Constitution helps
    /// only the one whom it is tried on.
    pub counts: &'static [Ability],
    /// Whether it is harder against somebody with good armor.
    pub armor: bool,
    /// It is harder against who is immune against one of these, or resists it.
    pub against: Immunities,
}

/// How likely something is to go well, in percent: from 5 to 100. Even 100 fails one time in a
/// hundred, and 5 goes well four times.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chance(u8);

/// What leaves somebody lying there, unable to do anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stun {
    Bash,
    Trip,
    Pinch,
    /// The skill of this name.
    Stun,
    /// The spell.
    Paralysis,
}

/// `dex_app` in constants.c: what is added to the armor for a dexterity of 0 to 25.
const DODGING: [i16; 26] = [
    60, 50, 50, 40, 30, 20, 10, 0, 0, 0, 0, 0, 0, 0, 0, -5, -10, -15, -20, -25, -35, -45, -50, -50,
    -50, -50,
];

/// What dexterity adds to the armor. Less is better.
pub fn dodging(abilities: &CutAbilities) -> i16 {
    DODGING[usize::from(abilities.dexterity().min(25))]
}

impl Ability {
    fn of(self, who: &Contender) -> i32 {
        let abilities = &who.abilities;
        i32::from(match self {
            Ability::Strength => abilities.strength(),
            Ability::Dexterity => abilities.dexterity(),
            Ability::Intelligence => abilities.intelligence(),
            Ability::Wisdom => abilities.wisdom(),
            Ability::Constitution => abilities.constitution(),
            Ability::Charisma => abilities.charisma(),
        })
    }
}

impl Contest {
    /// `skill` is how well whoever tries it can do such things at all ([`Skill::chance`]), or 0 if
    /// nobody learns this. Without `whom` nobody stands in their way: `SkillChance` in skills.c.
    pub fn chance(&self, skill: i32, who: &Contender, whom: Option<&Contender>) -> Chance {
        let mut chance = self.between_equals + skill;
        if let Some(whom) = whom {
            chance += i32::from(who.level) - i32::from(whom.level);
            for ability in self.counts {
                chance += match ability {
                    Ability::Constitution => 13 - ability.of(whom),
                    _ => ability.of(who) - ability.of(whom),
                };
            }
            if self.armor {
                let armor = i32::from(whom.armor) + i32::from(dodging(&whom.abilities));
                chance += (armor / 10).clamp(-20, 20) / 10;
            }
            let has = |kinds: Immunities| kinds.0 & self.against.0 != 0;
            if has(whom.immunity.immune) {
                chance /= 4;
            } else if has(whom.immunity.resistant) {
                chance /= 2;
            } else if has(whom.immunity.susceptible) {
                chance *= 2;
            }
        }
        Chance(chance.clamp(5, 100) as u8)
    }
}

impl Chance {
    pub fn percent(self) -> u8 {
        self.0
    }

    /// One draw decides.
    pub fn comes(self, random: &mut impl Random) -> bool {
        random.percent() < self.0.into()
    }
}

impl Stun {
    /// Whose name what they are under then has.
    pub fn skill(self) -> Skill {
        match self {
            Stun::Bash => Skill::Bash,
            Stun::Trip => Skill::Trip,
            Stun::Pinch => Skill::Pinch,
            Stun::Stun => Skill::Stun,
            Stun::Paralysis => Skill::Paralyze,
        }
    }

    /// For how many rounds: `CalcStunDuration` in skills.c. With 0 it ends with the round that has
    /// begun.
    pub fn rounds(self, who: &Contender, whom: &Contender) -> i32 {
        use Ability::{Constitution, Dexterity, Intelligence, Strength, Wisdom};
        let counts: &[Ability] = match self {
            Stun::Bash => &[Strength],
            Stun::Trip | Stun::Stun => &[Strength, Dexterity],
            Stun::Pinch => &[Strength, Constitution],
            Stun::Paralysis => &[Intelligence, Wisdom, Constitution],
        };
        let more = |ability: &Ability| (ability.of(who) - ability.of(whom)) / 3;
        let mut rounds: i32 = counts.iter().map(more).sum();
        if matches!(self, Stun::Bash | Stun::Trip) {
            rounds += (who.weight.wrapping_sub(whom.weight)) / 20;
            rounds += (who.height.wrapping_sub(whom.height)) / 50;
        }
        let mut rounds = rounds.max(1);
        let holds = |kinds: Immunities| kinds.has(Immunities::HOLD);
        // Each of these counts, also if somebody has more than one.
        if holds(whom.immunity.immune) {
            rounds /= 2;
        }
        if holds(whom.immunity.resistant) {
            rounds /= 4;
        }
        if holds(whom.immunity.susceptible) {
            rounds += rounds / 2;
        }
        rounds
    }
}

impl World {
    /// Somebody as they are now. None if they are gone.
    pub fn contender(&self, who: CharacterId) -> Option<Contender> {
        let numbers = self.numbers_of(who)?;
        Some(Contender {
            level: self.character(who)?.life().level(),
            abilities: self.abilities_of(who)?,
            armor: numbers.armor,
            weight: numbers.weight,
            height: numbers.height,
            immunity: self.flags_of(who)?.immunity,
        })
    }
}
