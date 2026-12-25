//! Of how much use something is that a monster can do, as it finds things now: englogic.c. Nothing is
//! drawn here, and nothing changes.

use std::cmp::Ordering;

use rules::position::Position;

use super::Scene;
use crate::class::Class;
use crate::effects::change::Flags;
use crate::following::has_place_for_more;
use crate::skills::{Contender, Skill, reaction, upper_hand};
use crate::spells::saving::{Saving, throw};
use crate::spells::working::{Around, is_around, is_under};
use crate::world::flags::{AffectFlags, Immunities, MonsterFlags, MoreAffectFlags};
use crate::world::live::{Character, CharacterId, Kind, Slot, World};

/// `RACE_UNDEAD`
const UNDEAD: i16 = 25;

/// From here on somebody is good enough for what a paladin does.
const GOOD: i32 = 350;

/// The kinds of blows of the weapons that a monster takes for something to put into a back, when it
/// is one of the things that it can do. One that attacks by itself has [others](super::super).
const STABS: std::ops::RangeInclusive<i32> = 5..=9;

/// Against nothing in particular.
const NOTHING: Immunities = Immunities(0);

/// How much it is worth to `who` now. From 1 on it is of use. The server's tables name twenty things
/// that nobody judges, and no monster does one of them: here they are worth nothing.
pub fn worth(scene: &impl Scene, who: CharacterId, enemy: Option<CharacterId>, what: Skill) -> i32 {
    let world = scene.world();
    let Some(one) = Side::of(world, who) else {
        return 0;
    };
    let other = || Side::of(world, enemy?);
    let own = for_itself(scene, &one, what);
    own.unwrap_or_else(|| other().map_or(0, |other| against(scene, &one, &other, what)))
}

/// Whether there is a weapon in the hand of the enemy, and room to strike it away.
pub fn could_disarm(world: &World, who: CharacterId, enemy: CharacterId) -> bool {
    let sides = Side::of(world, who).zip(Side::of(world, enemy));
    sides.is_some_and(|(one, other)| one.could_disarm(&other))
}

/// None if it is not for the monster itself.
fn for_itself(scene: &impl Scene, one: &Side, what: Skill) -> Option<i32> {
    use Skill::*;
    let missing = scene
        .most(one.id)
        .hit_points
        .saturating_sub(one.is.life().hit_points());
    let stays = one.is.traits().flags.has(MonsterFlags::SENTINEL);
    let lacks = |flag| !one.flags.affected.has(flag);
    let shield = |flag| when(!one.flags.more.has(flag) && !one.is_under(what), 3);
    let ends = |spell| when(one.stands() && one.is_under(spell), 2);
    let is_seen = lacks(AffectFlags::INVISIBLE) && !one.is_under(Invisibility);
    let walks_loudly = one.stands() && lacks(AffectFlags::SNEAK);
    Some(match what {
        CureLight => when(missing > 12, 1),
        CureSerious => when(missing > 25, 2),
        CureCritic => when(missing > 50, 2),
        Heal => when(missing > 100, 3),
        LayHands => {
            let heals = i32::from(one.is.life().levels().of(Class::Paladin)) * 3;
            when(one.is_good() && missing >= heals, 3)
        }
        RemovePoison => ends(Poison),
        RemoveCurse => ends(Curse),
        Sanctuary => {
            let is_open = lacks(AffectFlags::SANCTUARY) && !one.is_under(what);
            when(one.stands() && is_open, 3)
        }
        FireShield => when(lacks(AffectFlags::FIRESHIELD) && !one.is_under(what), 3),
        ElectricShield => shield(MoreAffectFlags::ELECSHIELD),
        ColdShield => shield(MoreAffectFlags::COLDSHIELD),
        PoisonShield => shield(MoreAffectFlags::POISONSHIELD),
        EnergyShield => shield(MoreAffectFlags::ENERGYSHIELD),
        VampireShield => shield(MoreAffectFlags::VAMPSHIELD),
        ManaShield => shield(MoreAffectFlags::MANASHIELD),
        MoveShield => shield(MoreAffectFlags::MOVESHIELD),
        AcidShield => shield(MoreAffectFlags::ACIDSHIELD),
        SpellShield => when(stays && !one.is_under(what), 3),
        Invisibility => when(one.stands() && is_seen, 2),
        Vanish => when(one.stands() && is_seen, 3),
        Sneak => when(walks_loudly, 3),
        Camouflage => {
            let is_wild = is_around(scene, one.id, Around::Wilderness);
            when(is_wild && walks_loudly, 3)
        }
        Hide => when(one.stands() && stays && lacks(AffectFlags::HIDE), 3),
        Berserk => {
            let energy = one.is.energy();
            let is_able = energy.mana() >= 17 && energy.movement() >= 17;
            let fights = one.world.opponent(one.id).is_some();
            when(fights && is_able && lacks(AffectFlags::BERSERK), 3)
        }
        IllusionaryShroud | Tolerance => 3,
        _ => return None,
    })
}

/// What is for the enemy.
fn against(scene: &impl Scene, one: &Side, other: &Side, what: Skill) -> i32 {
    use Skill::*;
    let outdoors = is_around(scene, one.id, Around::Outdoors);
    let wilderness = is_around(scene, one.id, Around::Wilderness);
    let harm = |kind| other.suffers(kind);
    let spell = |kind| other.falls_for(Saving::Spell, kind);
    let grip = || other.falls_for(Saving::Paralysis, Immunities::HOLD);
    let afresh = |worth| when(!other.is_under(what), worth);
    let is_free = !other.flags.affected.has(AffectFlags::PARALYSIS);
    match what {
        AcidRain => harm(Immunities::ACID),
        ChillTouch | FrostCloud | IceStorm => harm(Immunities::COLD),
        BurningHands | Fireball | FireWind | LavaStorm => harm(Immunities::FIRE),
        ShockingGrasp | ChainElectrocution => harm(Immunities::ELEC),
        CallLightning => when(outdoors && scene.is_raining(), harm(Immunities::ELEC)),
        Implode | HarmfulTouch | Rupture | Disintegrate => harm(Immunities::ENERGY),
        VampyricTouch => harm(Immunities::DRAIN),
        Earthquake | WindStorm | Geyser => when(outdoors, 2),
        Thorn | Vine | CreepingDoom => when(wilderness, 2),
        // Whoever comes to help strikes with something blunt.
        PhantasmalKiller => {
            let leads = has_place_for_more(one.world, one.id);
            when(leads, harm(Immunities::BLUNT))
        }
        AnimalSummoning => {
            let leads = has_place_for_more(one.world, one.id);
            when(wilderness && leads, harm(Immunities::BLUNT))
        }

        EnergyDrain => spell(Immunities::DRAIN),
        Poison | PoisonGas => spell(Immunities::POISON),
        Electrocute | ElectricFire => spell(Immunities::ELEC),
        Flamestrike => spell(Immunities::FIRE),
        AcidBlast => spell(Immunities::ACID),
        Wither => spell(Immunities::ENERGY),
        Sleep => when(one.stands(), spell(Immunities::SLEEP)),
        Blindness | Curse | FaerieFire => afresh(spell(NOTHING)),
        Weakness => afresh(spell(Immunities::DRAIN)),
        Sunray => {
            let sees = !other.is_under(Blindness);
            when(outdoors && !scene.is_night() && sees, spell(NOTHING))
        }
        Paralyze => when(is_free, grip()),
        Web => {
            let is_quick = other.is.energy().movement() > scene.most(other.id).movement / 4;
            when(is_quick, grip())
        }
        Fear => {
            let is_stronger = one.level() > other.level();
            let is_alive = other.is.traits().race != UNDEAD;
            when(is_stronger && is_alive, spell(Immunities::HOLD))
        }
        DispelMagic => when(one.level() >= other.level() && other.is_warded(), 4),

        Blast => 3,
        Backstab => when(one.can_stab(other), 3),
        Kick => when(one.has_room(2, other, 2), one.kicks(other)),
        Trip => when(one.has_room(3, other, 5), one.topples(other)),
        Bash => {
            let has_shield = one.world.worn(one.id, Slot::Shield).is_some();
            when(has_shield && one.has_room(3, other, 5), one.topples(other))
        }
        Disarm => when(one.could_disarm(other), one.disarms(other)),
        Stun => {
            let is_fresh = one.is.energy().movement() >= 30;
            when(is_fresh && is_free, one.stuns(other))
        }
        Thrust => one.outwits(Class::Ranger, other),
        WarCry => when(one.is_good(), one.frightens(other)),
        _ => 0,
    }
}

fn when(is_so: bool, worth: i32) -> i32 {
    if is_so { worth } else { 0 }
}

/// The monster, or its enemy.
struct Side<'a> {
    world: &'a World,
    id: CharacterId,
    is: &'a Character,
    flags: Flags,
    contender: Contender,
    saving_throws: [i16; 5],
    /// How many fight them.
    attackers: usize,
}

impl Side<'_> {
    fn of(world: &World, id: CharacterId) -> Option<Side<'_>> {
        Some(Side {
            world,
            id,
            is: world.character(id)?,
            flags: world.flags_of(id)?,
            contender: world.contender(id)?,
            saving_throws: world.numbers_of(id)?.saving_throws,
            attackers: world.attackers(id).count(),
        })
    }

    fn level(&self) -> i32 {
        self.contender.level.into()
    }

    /// Nobody does who fights.
    fn stands(&self) -> bool {
        self.is.life().position().number() >= Position::Standing as i8
    }

    fn is_good(&self) -> bool {
        self.is.traits().alignment >= GOOD
    }

    fn is_under(&self, spell: Skill) -> bool {
        is_under(self.world, self.id, spell)
    }

    fn is_armed(&self) -> bool {
        self.world.worn(self.id, Slot::Wielded).is_some()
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
            || WARDS.into_iter().any(|ward| self.is_under(ward))
    }

    /// How much this kind of harm hurts them: `logic_damage`.
    fn suffers(&self, kind: Immunities) -> i32 {
        let immunity = self.flags.immunity;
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

    /// How seldom they save themselves from this: `logic_saves`. The class counts for a player in their
    /// own body.
    fn falls_for(&self, saving: Saving, kind: Immunities) -> i32 {
        let immunity = self.flags.immunity;
        if immunity.immune.has(kind) {
            return 1;
        }
        if immunity.susceptible.has(kind) {
            return 3;
        }
        let mut throws = i32::from(self.saving_throws[saving as usize]);
        if self.is.kind() == Kind::Player {
            let classes = self.world.classes_of(self.id).unwrap_or_default();
            let class = classes.best_for_magic();
            throws += throw(class, classes.levels.of(class), saving);
        }
        match throws.max(1) {
            20.. => 3,
            throws => throws / 5 - i32::from(immunity.resistant.has(kind)),
        }
    }

    /// Whether there is room for it: so many fight the one at most, and so many the other, who rides
    /// nobody.
    fn has_room(&self, around: usize, other: &Side, around_them: usize) -> bool {
        self.attackers <= around
            && other.attackers <= around_them
            && self.world.mount(other.id).is_none()
    }

    fn can_stab(&self, other: &Side) -> bool {
        let weapon = self.world.worn(self.id, Slot::Wielded);
        let weapon = weapon.and_then(|weapon| self.world.item(weapon));
        self.stands()
            && self.world.opponent(self.id).is_none()
            && self.has_room(0, other, 2)
            && !other.is.traits().flags.has(MonsterFlags::HUGE)
            && !other.flags.immunity.immune.has(Immunities::PIERCE)
            && weapon.is_some_and(|weapon| STABS.contains(&weapon.values[3]))
    }

    /// `logic_kick`
    fn kicks(&self, other: &Side) -> i32 {
        let dodges = (10 - i32::from(other.contender.armor) / 10) * 2 + 50;
        (100 - dodges).min(75) / 25 + 1
    }

    /// How much quicker the other one is, in percent.
    fn is_eluded_by(&self, other: &Side) -> i32 {
        let quick = |side: &Side| i32::from(reaction(&side.contender.abilities));
        50 - quick(self) * 10 + quick(other) * 10
    }

    /// `logic_bash` and `logic_trip`
    fn topples(&self, other: &Side) -> i32 {
        let stronger = when(other.level() > 12, (other.level() - 10) * 5);
        (100 - self.is_eluded_by(other) - stronger).min(75) / 25
    }

    fn could_disarm(&self, other: &Side) -> bool {
        self.attackers <= 3 && other.is_armed()
    }

    /// `logic_disarm`. With bare hands it seems easier.
    fn disarms(&self, other: &Side) -> i32 {
        let stronger = when(other.level() > 20, (other.level() - 18) * 5);
        let bare_hands = when(!self.is_armed(), 50);
        (100 - self.is_eluded_by(other) - stronger + bare_hands).min(75) / 25
    }

    /// How likely it is to stun them, by the levels alone: `logic_new_skill_saves`.
    fn stuns(&self, other: &Side) -> i32 {
        let immunity = other.flags.immunity;
        if immunity.immune.has(Immunities::HOLD) {
            1
        } else if immunity.susceptible.has(Immunities::HOLD) {
            3
        } else {
            match self.level() - other.level() {
                ..-6 => 0,
                -6..7 => 1,
                7..14 => 2,
                14.. => 3,
            }
        }
    }

    /// How likely one of this class is to get the better of them: `logic_skill_saves`.
    fn outwits(&self, class: Class, other: &Side) -> i32 {
        let level = self.is.life().levels().of(class);
        let by_feet = match other.contender.abilities.dexterity().cmp(&10) {
            Ordering::Greater => -5,
            Ordering::Equal => 0,
            Ordering::Less => 5,
        };
        (upper_hand(level, &self.contender, &other.contender) + by_feet - 1) / 25
    }

    /// `logic_holy_warcry`
    fn frightens(&self, other: &Side) -> i32 {
        let more = i32::from(self.is.life().levels().of(Class::Paladin)) - other.level();
        let by_level = match more {
            20.. => return 3,
            11..20 => 1,
            -5..11 => 0,
            -10..-5 => -1,
            ..-10 => return 0,
        };
        (by_level + self.outwits(Class::Paladin, other)).clamp(0, 3)
    }
}
