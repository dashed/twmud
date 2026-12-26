//! Somebody tries something on somebody else: how likely it is to go well between these two, and for
//! how long whoever is struck lies there.

use std::cmp::Ordering;

use rules::abilities::CutAbilities;

use super::chance::{Known, Learner};
use super::table::Skill;
use crate::effects::change::Change;
use crate::effects::lasting::{Effect, Lasts};
use crate::random::Random;
use crate::world::flags::{AffectFlags, Immunities};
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

/// Who is quicker of two, once chance has its part.
#[derive(Clone, Copy, Debug)]
pub struct Race {
    /// So much is lost against anybody.
    pub harder: i32,
    /// So much is lost by the levels that the other one has more, or gained by those that they have
    /// less.
    pub by_level: fn(i32) -> i32,
    /// So much is lost for each step that the other one acts more quickly: [`reaction`].
    pub by_reaction: i32,
    /// In which abilities one can be quicker. The server has the same steps for each.
    pub quick: &'static [Ability],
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

/// `dex_app` as well: how quickly somebody acts.
const REACTION: [i8; 26] = [
    -7, -6, -4, -3, -2, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 5, 5, 5, 5,
];

/// How quickly somebody acts, by their dexterity. More is better.
pub fn reaction(abilities: &CutAbilities) -> i8 {
    Ability::Dexterity.quickness(abilities)
}

impl Ability {
    fn quickness(self, abilities: &CutAbilities) -> i8 {
        REACTION[usize::from(self.points(abilities).min(25))]
    }

    fn of(self, who: &Contender) -> i32 {
        self.points(&who.abilities).into()
    }

    fn points(self, abilities: &CutAbilities) -> u8 {
        match self {
            Ability::Strength => abilities.strength(),
            Ability::Dexterity => abilities.dexterity(),
            Ability::Intelligence => abilities.intelligence(),
            Ability::Wisdom => abilities.wisdom(),
            Ability::Constitution => abilities.constitution(),
            Ability::Charisma => abilities.charisma(),
        }
    }
}

impl Contest {
    /// `skill` is how well whoever tries it can do such things at all ([`Skill::chance`]), or 0 if
    /// nobody learns this. Without `whom` nobody stands in their way: `SkillChance` in skills.c.
    pub fn chance(&self, skill: i32, who: &Contender, whom: Option<&Contender>) -> Chance {
        let mut chance = self.between_equals;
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
        }
        chance += skill;
        if let Some(whom) = whom {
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

impl Race {
    /// How much is lost of what somebody knows of it before anything is drawn, in percent. It is less
    /// than 0 against somebody slow or weak.
    fn lost(&self, who: &Contender, whom: &Contender) -> i32 {
        let above = i32::from(whom.level) - i32::from(who.level);
        let quicker = self.quick.iter().fold(0, |all, ability| {
            let [one, other] = [who, whom].map(|one| ability.quickness(&one.abilities));
            all + i32::from(other) - i32::from(one)
        });
        self.harder + (self.by_level)(above) + quicker * self.by_reaction
    }

    /// Whether the other one is too quick for somebody who knows it so well, in percent.
    pub fn is_lost(
        &self,
        known: i32,
        who: &Contender,
        whom: &Contender,
        random: &mut impl Random,
    ) -> bool {
        random.number(1, 101) + self.lost(who, whom) > known
    }
}

/// In percent, how likely somebody is to get the better of somebody else by what a class has taught
/// them, in which they have this level, before chance and the feet of the other one count:
/// `SkillSave` in skills.c, and `logic_skill_saves` in englogic.c for monsters that judge it.
pub fn upper_hand(level: u8, who: &Contender, whom: &Contender) -> i32 {
    let by_level = match level.cmp(&whom.level) {
        Ordering::Greater => 70,
        Ordering::Equal => 60,
        Ordering::Less => 40,
    };
    let wits = Ability::Intelligence.of(who);
    let by_wits = match wits.cmp(&Ability::Wisdom.of(whom)) {
        Ordering::Greater => 5,
        Ordering::Equal => 0,
        Ordering::Less => -10,
    };
    by_level + by_wits
}

/// Whether they do get the better of them: `SkillSave`. Two draws decide.
pub fn outdoes(level: u8, who: &Contender, whom: &Contender, random: &mut impl Random) -> bool {
    let by_luck = match random.dice(1, 20).cmp(&Ability::Dexterity.of(whom)) {
        Ordering::Greater => 5,
        Ordering::Equal => 0,
        Ordering::Less => -5,
    };
    random.dice(1, 101) < upper_hand(level, who, whom) + by_luck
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

/// How much it helps somebody that another one wants to be the master of their mind, or, below 0, how much
/// it does not: `do_hypnosis` in skills.c. They are so many levels above the other one, and have so much
/// more intelligence.
pub fn hold_of_their_mind(above: i32, more_wits: i32, immunity: &Immunity) -> i32 {
    let by_nature = match Immunities::CHARM {
        charm if immunity.immune.has(charm) => 6,
        charm if immunity.resistant.has(charm) => 3,
        charm if immunity.susceptible.has(charm) => -3,
        _ => 0,
    };
    above / 5 + more_wits + by_nature
}

/// Whether somebody is safe from what another one does to them: [`World::escape`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escape {
    /// The other one cannot do it at all.
    Certain,
    /// They are, if one of so many draws is below these odds. Without a draw they are not.
    Drawn { odds: i32, times: u8 },
}

impl Escape {
    /// The other one does it so well, in percent, and is this many levels above them. Whoever is immune
    /// has three throws at better odds, whoever resists it two, and whoever is susceptible one less.
    fn new(skill: i32, above: i32, against: Immunities, immunity: Immunity) -> Escape {
        if skill == 0 {
            return Escape::Certain;
        }
        let likely = f64::from(skill) / 90.0 * 0.5 * (0.055 * f64::from(above)).exp();
        let odds = 100 - ((100.0 * likely) as i32).clamp(6, 95);
        let is_kept_by = |kinds: Immunities| kinds.0 & against.0 != 0;
        let (odds, times) = if is_kept_by(immunity.immune) {
            ((odds * 2).min(95), 3)
        } else if is_kept_by(immunity.resistant) {
            (odds, 2)
        } else {
            (odds, 1)
        };
        let times = times - u8::from(is_kept_by(immunity.susceptible));
        Escape::Drawn { odds, times }
    }

    pub fn comes(self, random: &mut impl Random) -> bool {
        match self {
            Escape::Certain => true,
            Escape::Drawn { odds, times } => (0..times).any(|_| random.number(1, 100) < odds),
        }
    }
}

impl World {
    /// Whether `whom` is safe from what `who` does to them by this spell or skill: `NewSkillSave`.
    ///
    /// `bonus` is worth as many levels to `whom`. It is harder against who is immune against one of
    /// `against`, or resists it. From who cannot do it at all everybody is safe, and nothing is drawn:
    /// so it is with a monster that has learned nothing, and with who is gone.
    pub fn is_safe(
        &self,
        whom: CharacterId,
        who: CharacterId,
        by: Skill,
        bonus: i32,
        against: Immunities,
        random: &mut impl Random,
    ) -> bool {
        self.escape(whom, who, by, bonus, against).comes(random)
    }

    /// The same before anything is drawn, for who has the world and the random numbers together.
    pub fn escape(
        &self,
        whom: CharacterId,
        who: CharacterId,
        by: Skill,
        bonus: i32,
        against: Immunities,
    ) -> Escape {
        let (Some(one), Some(other)) = (self.contender(who), self.contender(whom)) else {
            return Escape::Certain;
        };
        let above = i32::from(one.level) - (i32::from(other.level) + bonus);
        Escape::new(self.chance_of(who, by), above, against, other.immunity)
    }

    /// [`hold_of_their_mind`] for `whom` against `who`. The intelligence that a race cannot use counts too,
    /// as in the server. None if one of them is gone.
    pub fn hold_of_their_mind(&self, whom: CharacterId, who: CharacterId) -> Option<i32> {
        let level = |who| Some(i32::from(self.character(who)?.life().level()));
        let wits = |who| Some(i32::from(self.numbers_of(who)?.intelligence));
        let above = level(whom)? - level(who)?;
        let more_wits = wits(whom)? - wits(who)?;
        let immunity = self.flags_of(whom)?.immunity;
        Some(hold_of_their_mind(above, more_wits, &immunity))
    }

    /// What of somebody counts when they use a skill or learn from it. None if they are gone.
    pub fn learner_of(&self, who: CharacterId) -> Option<Learner> {
        let character = self.character(who)?;
        Some(Learner {
            classes: self.classes_of(who)?,
            abilities: self.abilities_of(who)?,
            is_woman: self.numbers_of(who)?.is_woman(),
            alignment: character.traits().alignment,
            race: character.traits().race,
        })
    }

    /// How likely somebody is to do this well, in percent: [`Skill::chance`]. 0 for those who are gone
    /// and for monsters, who have learned nothing.
    pub fn chance_of(&self, who: CharacterId, skill: Skill) -> i32 {
        let known = self.skill_of(who, skill).map(Known);
        known
            .zip(self.learner_of(who))
            .map_or(0, |(known, who)| skill.chance(known, &who))
    }

    /// Somebody stuns somebody. Who is paralysed already is a round nearer to its end, and nobody
    /// else can do anything for some rounds: `stun_opponent` in skills.c. How they lie there is for
    /// [`World::stun`].
    pub fn paralyse(&mut self, who: CharacterId, whom: CharacterId, how: Stun) {
        let (Some(one), Some(other)) = (self.contender(who), self.contender(whom)) else {
            return;
        };
        let flags = self.flags_of(whom).unwrap_or_default();
        let Some(mut effects) = self.effects_mut(whom) else {
            return;
        };
        if flags.affected.has(AffectFlags::PARALYSIS) {
            effects.slap();
            return;
        }
        effects.begin(Effect {
            of: how.skill().number() as i16,
            left: how.rounds(&one, &other) as i16,
            change: Change {
                flags: AffectFlags::PARALYSIS.0.cast_signed(),
                ..Change::default()
            },
            lasts: Lasts::Rounds,
            // Each round takes one from it, and below 4 a saving throw ends it sooner.
            bonus: 4,
            caster: Some(who),
        });
    }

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
