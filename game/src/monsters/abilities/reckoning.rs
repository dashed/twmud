//! Of how much use something is that a monster can do: englogic.c, without the world.
//! [`judging`](super::judging) looks up what counts.
//!
//! `conformance/equal/src/ability.rs` proves for each of them, and for whatever counts, that it is worth what
//! the function of the server says that its table has for it.

use crate::class::{Class, Classes, Levels};
use crate::effects::Effects;
use crate::effects::change::Flags;
use crate::fight::aims;
use crate::skills::{Contender, Skill, reaction, upper_hand};
use crate::spells::saving::{Saving, throw};
use crate::world::code::Coded;
use crate::world::flags::{AffectFlags, Immunities, MonsterFlags, MoreAffectFlags};
use rules::position::Position;

/// From here on somebody is good enough for what a paladin does.
const GOOD: i32 = 350;

/// Against nothing in particular.
const NOTHING: Immunities = Immunities(0);

/// What a monster finds when it judges what it can do.
#[derive(Clone, Copy, Debug)]
pub struct Occasion {
    /// The monster.
    pub one: Side,
    /// Whom it fights or would attack.
    pub other: Option<Side>,
    pub around: Surroundings,
    /// One more can follow the monster.
    pub leads: bool,
}

/// What of the place and of the time counts.
#[derive(Clone, Copy, Debug)]
pub struct Surroundings {
    pub outdoors: bool,
    pub wilderness: bool,
    pub rains: bool,
    pub is_night: bool,
}

/// The monster, or its enemy.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub contender: Contender,
    pub flags: Flags,
    pub under: Under,
    pub is: MonsterFlags,
    pub is_undead: bool,
    pub levels: Levels,
    /// In their own body. Their class helps them against spells.
    pub is_a_player: bool,
    pub saving_throws: [i16; 5],
    pub alignment: i32,
    pub position: Coded<Position>,
    pub hit_points: i32,
    pub most_hit_points: i32,
    pub mana: i16,
    pub movement: i16,
    pub most_movement: i16,
    /// How many fight them.
    pub attackers: usize,
    pub fights: bool,
    pub rides: bool,
    /// The kind of blows of the weapon in the hand, if there is one.
    pub weapon: Option<i32>,
    pub has_shield: bool,
}

/// What somebody is under: each spell and skill that has an effect on them, by its number.
#[derive(Clone, Copy, Debug, Default)]
pub struct Under(pub [u64; 6]);

impl Under {
    pub fn those(effects: &Effects) -> Under {
        let mut under = Under::default();
        for (_, effect) in effects.list() {
            let number = usize::from(effect.of.cast_unsigned());
            // The rest is no spell.
            if let Some(some) = under.0.get_mut(number / 64) {
                *some |= 1 << (number % 64);
            }
        }
        under
    }

    /// `affected_by_spell`
    pub fn has(&self, what: Skill) -> bool {
        let number = usize::from(what.number());
        { self.0.get(number / 64) }.is_some_and(|some| some >> (number % 64) & 1 != 0)
    }
}

impl Occasion {
    /// How much it is worth now. From 1 on it is of use. The server's tables name twenty things that nobody
    /// judges, and no monster does one of them: here they are worth nothing.
    pub fn worth(&self, what: Skill) -> i32 {
        let own = self.for_itself(what);
        own.unwrap_or_else(|| self.other.map_or(0, |other| self.against(&other, what)))
    }

    /// Whether there is a weapon in the hand of the enemy, and room to strike it away.
    pub fn could_disarm(&self) -> bool {
        { self.other }.is_some_and(|other| self.one.attackers <= 3 && other.weapon.is_some())
    }

    /// None if it is not for the monster itself.
    fn for_itself(&self, what: Skill) -> Option<i32> {
        use Skill::*;
        let one = &self.one;
        let stays = one.is.has(MonsterFlags::SENTINEL);
        let lacks = |flag| !one.flags.affected.has(flag);
        let shield = |flag| when(!one.flags.more.has(flag) && !one.under.has(what), 3);
        let ends = |spell| when(one.stands() && one.under.has(spell), 2);
        let is_seen = lacks(AffectFlags::INVISIBLE) && !one.under.has(Invisibility);
        let walks_loudly = one.stands() && lacks(AffectFlags::SNEAK);
        Some(match what {
            CureBlind => ends(Blindness),
            Refresh => when(one.movement < one.most_movement, 2),
            CureLight => when(one.has_lost(12), 1),
            CureSerious => when(one.has_lost(25), 2),
            CureCritic => when(one.has_lost(50), 2),
            Heal => when(one.has_lost(100), 3),
            LayHands => {
                let some = i32::from(one.levels.of(Class::Paladin)) * 3;
                when(one.is_good() && one.lost() >= some, 3)
            }
            RemovePoison => ends(Poison),
            RemoveCurse => ends(Curse),
            Sanctuary => {
                let is_open = lacks(AffectFlags::SANCTUARY) && !one.under.has(what);
                when(one.stands() && is_open, 3)
            }
            FireShield => when(lacks(AffectFlags::FIRESHIELD) && !one.under.has(what), 3),
            ElectricShield => shield(MoreAffectFlags::ELECSHIELD),
            ColdShield => shield(MoreAffectFlags::COLDSHIELD),
            PoisonShield => shield(MoreAffectFlags::POISONSHIELD),
            EnergyShield => shield(MoreAffectFlags::ENERGYSHIELD),
            VampireShield => shield(MoreAffectFlags::VAMPSHIELD),
            ManaShield => shield(MoreAffectFlags::MANASHIELD),
            MoveShield => shield(MoreAffectFlags::MOVESHIELD),
            AcidShield => shield(MoreAffectFlags::ACIDSHIELD),
            SpellShield => when(stays && !one.under.has(what), 3),
            Invisibility => when(one.stands() && is_seen, 2),
            Vanish => when(one.stands() && is_seen, 3),
            Sneak => when(walks_loudly, 3),
            Camouflage => when(self.around.wilderness && walks_loudly, 3),
            Hide => when(one.stands() && stays && lacks(AffectFlags::HIDE), 3),
            Berserk => {
                let is_able = one.mana >= 17 && one.movement >= 17;
                when(one.fights && is_able && lacks(AffectFlags::BERSERK), 3)
            }
            IllusionaryShroud | Tolerance | Blur => 3,
            _ => return None,
        })
    }

    /// What is for the enemy.
    fn against(&self, other: &Side, what: Skill) -> i32 {
        use Skill::*;
        let (one, around) = (&self.one, &self.around);
        let harm = |kind| other.suffers(kind);
        let spell = |kind| other.falls_for(Saving::Spell, kind);
        let grip = || other.falls_for(Saving::Paralysis, Immunities::HOLD);
        let afresh = |worth| when(!other.under.has(what), worth);
        let (level, their_level) = (one.contender.level, other.contender.level);
        let is_free = !other.flags.affected.has(AffectFlags::PARALYSIS);
        match what {
            AcidRain => harm(Immunities::ACID),
            ChillTouch | FrostCloud | IceStorm => harm(Immunities::COLD),
            BurningHands | Fireball | FireWind | LavaStorm => harm(Immunities::FIRE),
            ShockingGrasp | ChainElectrocution => harm(Immunities::ELEC),
            CallLightning => when(around.outdoors && around.rains, harm(Immunities::ELEC)),
            Implode | HarmfulTouch | Rupture | Disintegrate => harm(Immunities::ENERGY),
            VampyricTouch => harm(Immunities::DRAIN),
            Earthquake | WindStorm | Geyser => when(around.outdoors, 2),
            Thorn | Vine | CreepingDoom => when(around.wilderness, 2),
            // Whoever comes to help strikes with something blunt.
            MonsterSummoning | PhantasmalKiller => when(self.leads, harm(Immunities::BLUNT)),
            AnimalSummoning => when(around.wilderness && self.leads, harm(Immunities::BLUNT)),

            EnergyDrain => spell(Immunities::DRAIN),
            Poison | PoisonGas => spell(Immunities::POISON),
            Electrocute | ElectricFire => spell(Immunities::ELEC),
            Flamestrike => spell(Immunities::FIRE),
            AcidBlast => spell(Immunities::ACID),
            Wither => spell(Immunities::ENERGY),
            Sleep | Lullabye | Despair => when(one.stands(), spell(Immunities::SLEEP)),
            Slow | Terror => when(one.stands(), spell(Immunities::HOLD)),
            Teleport => spell(Immunities::HOLD),
            Blindness | Curse | FaerieFire => afresh(spell(NOTHING)),
            Weakness => afresh(spell(Immunities::DRAIN)),
            Sunray => {
                let sees = !other.under.has(Blindness);
                when(around.outdoors && !around.is_night && sees, spell(NOTHING))
            }
            Paralyze => when(is_free, grip()),
            Web => when(other.movement > other.most_movement / 4, grip()),
            Turn => when(
                level > their_level && other.is_undead,
                spell(Immunities::HOLD),
            ),
            Fear => {
                let fears = level > their_level && !other.is_undead;
                when(fears, spell(Immunities::HOLD))
            }
            DispelMagic => when(level >= their_level && other.is_warded(), 4),

            Blast => 3,
            Backstab => {
                let has_weapon = one.weapon.is_some_and(|kind| aims::STABS.contains(&kind));
                let can = one.stands() && !one.fights && has_weapon && one.has_room(0, other, 2);
                let is_open = !other.is.has(MonsterFlags::HUGE)
                    && !other.contender.immunity.immune.has(Immunities::PIERCE);
                when(can && is_open, 3)
            }
            Kick => {
                let dodges = (10 - i32::from(other.contender.armor) / 10) * 2 + 50;
                when(one.has_room(2, other, 2), quarters(100 - dodges) + 1)
            }
            Trip => one.topples(other),
            Bash => when(one.has_shield, one.topples(other)),
            Disarm => {
                let stronger = when(their_level > 20, (i32::from(their_level) - 18) * 5);
                // With bare hands it seems easier.
                let bare_hands = when(one.weapon.is_none(), 50);
                let likely = 100 - one.is_eluded(other) - stronger + bare_hands;
                when(self.could_disarm(), quarters(likely))
            }
            Stun | Pinch => when(is_free && one.movement >= 30, one.stuns(other)),
            Thrust => one.outwits(Class::Ranger, other),
            WarCry => one.frightens(other),
            _ => 0,
        }
    }
}

fn when(is_so: bool, worth: i32) -> i32 {
    if is_so { worth } else { 0 }
}

/// What is worth 3 at most, by how likely it is in percent.
fn quarters(likely: i32) -> i32 {
    likely.min(75) / 25
}

impl Side {
    /// Nobody does who fights.
    fn stands(&self) -> bool {
        self.position.is_above(Position::Fighting)
    }

    fn is_good(&self) -> bool {
        self.alignment >= GOOD
    }

    fn lost(&self) -> i32 {
        self.most_hit_points.saturating_sub(self.hit_points)
    }

    /// More than a cure gives at least.
    fn has_lost(&self, more_than: i32) -> bool {
        self.lost() > more_than
    }

    /// Whether there is something on them that [`Skill::DispelMagic`] is for.
    fn is_warded(&self) -> bool {
        use Skill::*;
        const WARDS: [Skill; 10] = [
            Sanctuary,
            FireShield,
            ElectricShield,
            ColdShield,
            PoisonShield,
            EnergyShield,
            VampireShield,
            ManaShield,
            MoveShield,
            AcidShield,
        ];
        let affected = self.flags.affected;
        affected.has(AffectFlags::SANCTUARY.with(AffectFlags::FIRESHIELD))
            || WARDS.into_iter().any(|ward| self.under.has(ward))
    }

    /// How much this kind of harm hurts them: `logic_damage`.
    fn suffers(&self, kind: Immunities) -> i32 {
        let immunity = &self.contender.immunity;
        if immunity.immune.has(kind) {
            1
        } else if immunity.resistant.has(kind) {
            2
        } else if immunity.susceptible.has(kind) {
            4
        } else {
            3
        }
    }

    /// How seldom they save themselves from this: `logic_saves`.
    fn falls_for(&self, saving: Saving, kind: Immunities) -> i32 {
        let immunity = &self.contender.immunity;
        if immunity.immune.has(kind) {
            return 1;
        }
        let mut throws = i32::from(self.saving_throws[saving as usize]);
        if self.is_a_player {
            let set = Default::default();
            let class = {
                Classes {
                    set,
                    levels: self.levels,
                }
            }
            .best_for_magic();
            throws += throw(class, self.levels.of(class), saving);
        }
        match throws.max(1) {
            _ if immunity.susceptible.has(kind) => 3,
            20.. => 3,
            throws => throws / 5 - i32::from(immunity.resistant.has(kind)),
        }
    }

    /// Whether there is room for it: so many fight the one at most, and so many the other, who rides nobody.
    fn has_room(&self, around: usize, other: &Side, around_them: usize) -> bool {
        self.attackers <= around && other.attackers <= around_them && !other.rides
    }

    /// How much quicker the other one is, in percent.
    fn is_eluded(&self, other: &Side) -> i32 {
        let quick = |side: &Side| i32::from(reaction(&side.contender.abilities)) * 10;
        50 - quick(self) + quick(other)
    }

    /// `logic_trip`
    fn topples(&self, other: &Side) -> i32 {
        let level = i32::from(other.contender.level);
        let stronger = when(level > 12, (level - 10) * 5);
        let likely = 100 - self.is_eluded(other) - stronger;
        when(self.has_room(3, other, 5), quarters(likely))
    }

    /// How likely one of this class is to get the better of them: `logic_skill_saves`.
    fn outwits(&self, class: Class, other: &Side) -> i32 {
        let hand = upper_hand(self.levels.of(class), &self.contender, &other.contender);
        let by_feet = match other.contender.abilities.dexterity() {
            0..10 => 5,
            10 => 0,
            11.. => -5,
        };
        (hand + by_feet - 1) / 25
    }

    /// `logic_holy_warcry`
    fn frightens(&self, other: &Side) -> i32 {
        let level = i32::from(self.levels.of(Class::Paladin));
        let by_level = match level - i32::from(other.contender.level) {
            _ if !self.is_good() => return 0,
            20.. => return 3,
            11..20 => 1,
            -5..11 => 0,
            -10..-5 => -1,
            ..-10 => return 0,
        };
        (by_level + self.outwits(Class::Paladin, other)).clamp(0, 3)
    }

    /// How likely it is to stun them, by the levels alone: `logic_new_skill_saves`.
    fn stuns(&self, other: &Side) -> i32 {
        let immunity = &other.contender.immunity;
        if immunity.immune.has(Immunities::HOLD) {
            1
        } else if immunity.susceptible.has(Immunities::HOLD) {
            3
        } else {
            stuns_by_level(i32::from(self.contender.level) - i32::from(other.contender.level))
        }
    }
}

/// `logic_new_skill_saves`, in quarters. The comparison with the C++ power of e
/// covers all 511 differences between two levels.
pub const fn stuns_by_level(higher: i32) -> i32 {
    match higher {
        ..-6 => 0,
        -6..7 => 1,
        7..14 => 2,
        14.. => 3,
    }
}
