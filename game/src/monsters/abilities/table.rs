//! Ordered choices from smart_mobs.c, spec_astral.c and spec_mobs.c.
//!
//! The monster uses the first set with a useful choice. The tables omit entries
//! without a judgment in spelltab.c. The engine skips those before choosing.

use crate::class::Class;
use crate::monsters::procedures::Compiled;
use crate::skills::Skill;

/// All that a monster can do besides blows, and what it begins with for that.
#[derive(Debug, PartialEq, Eq)]
pub struct Abilities {
    pub start: Start,
    /// For when there is somebody to fight.
    pub in_fight: &'static [&'static [Skill]],
    pub in_peace: &'static [&'static [Skill]],
}

/// What a monster begins with: `init_atts` and `init_skills`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// So much more than anybody has.
    pub mana: More,
    pub movement: More,
    /// It is of these classes, at its own level.
    pub classes: &'static [Class],
}

impl Start {
    pub const fn new(mana: i16, movement: i16, classes: &'static [Class]) -> Start {
        Start {
            mana: More::Points(mana),
            movement: More::Points(movement),
            classes,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum More {
    Points(i16),
    ForEachLevel(i16),
}

impl More {
    pub fn at(self, level: u8) -> i16 {
        match self {
            More::Points(points) => points,
            More::ForEachLevel(points) => points * i16::from(level),
        }
    }
}

macro_rules! tables {
    ($($procedure:ident $mana:ident($more_mana:literal) $movement:ident($more_movement:literal)
        [$($class:ident)+] fight $([$($attack:ident)+])+ peace $([$($quiet:ident)+])*;)*) => {
        // A monster must be able to carry out every choice the tables allow.
        const _: () = {
            use super::doing::can_use;
            $(
                $($(assert!(can_use(Skill::$attack));)+)+
                $($(assert!(can_use(Skill::$quiet));)+)*
            )*
        };

        /// What monsters with this procedure can do, if that is all that it is for.
        pub const fn of(procedure: Compiled) -> Option<&'static Abilities> {
            Some(match procedure {
                $(Compiled::$procedure => &Abilities {
                    start: Start {
                        mana: More::$mana($more_mana),
                        movement: More::$movement($more_movement),
                        classes: &[$(Class::$class),+],
                    },
                    in_fight: &[$(&[$(Skill::$attack),+]),+],
                    in_peace: &[$(&[$(Skill::$quiet),+]),*],
                },)*
                _ => return None,
            })
        }
    };
}

tables! {
    GenericMage Points(100) Points(100) [Mage]
        fight [IceStorm ChainElectrocution AcidRain LavaStorm] [DispelMagic] [ElectricFire AcidBlast
            Fireball FrostCloud] [ChillTouch BurningHands ShockingGrasp EnergyDrain Electrocute FireWind
            Flamestrike Sleep]
        peace [FireShield] [ElectricShield ColdShield VampireShield];
    OldGenericCleric Points(100) Points(100) [Cleric]
        fight [PoisonGas] [DispelMagic] [HarmfulTouch Wither Rupture Implode Disintegrate] [Paralyze
            Weakness Blindness Poison Curse]
        peace [Sanctuary] [RemovePoison CureLight CureSerious CureCritic Heal RemoveCurse];
    GenericWarrior Points(100) Points(100) [Warrior]
        fight [Bash Disarm] [Berserk]
        peace;
    GenericThief Points(100) Points(100) [Thief]
        fight [Backstab Disarm Trip]
        peace [Hide Sneak];
    GenericPaladin Points(100) Points(100) [Paladin]
        fight [Bash Kick WarCry Disarm] [RemovePoison CureLight CureCritic CureSerious LayHands]
        peace [RemovePoison CureLight CureSerious CureCritic LayHands] [MoveShield EnergyShield];
    GenericDruid Points(100) Points(100) [Druid]
        fight [CreepingDoom Geyser Earthquake WindStorm] [CallLightning Thorn Vine Sunray] [FaerieFire
            AnimalSummoning]
        peace [Camouflage] [ColdShield PoisonShield] [AcidShield];
    GenericPsi Points(100) Points(100) [Psionicist]
        fight [Blast PhantasmalKiller Fear] [Sleep]
        peace [SpellShield Vanish IllusionaryShroud] [Tolerance];
    GenericRanger Points(100) Points(100) [Ranger]
        fight [Stun] [Thrust Web FaerieFire]
        peace [Camouflage] [AcidShield PoisonShield];
    RivendellGandalf Points(200) Points(100) [Cleric Mage]
        fight [IceStorm ChainElectrocution AcidRain LavaStorm] [DispelMagic] [FrostCloud AcidBlast Fireball
            ElectricFire EnergyDrain]
        peace [Sanctuary FireShield] [Heal];
    Nightmare Points(200) Points(200) [Druid Mage Psionicist Cleric Ranger Thief]
        fight [CreepingDoom LavaStorm IceStorm AcidRain PoisonGas ChainElectrocution] [DispelMagic Stun]
            [FrostCloud AcidBlast Fireball ElectricFire VampyricTouch Disintegrate Blast]
        peace [Sanctuary FireShield Heal] [Invisibility] [Hide];
    MageGuildmasters ForEachLevel(10) Points(100) [Mage]
        fight [IceStorm ChainElectrocution AcidRain LavaStorm] [DispelMagic] [ElectricFire AcidBlast
            Fireball FrostCloud] [ChillTouch BurningHands ShockingGrasp EnergyDrain Electrocute FireWind
            Flamestrike]
        peace [FireShield];
    ClericGuildmasters ForEachLevel(10) Points(100) [Cleric]
        fight [PoisonGas] [DispelMagic] [HarmfulTouch Wither Rupture Implode Disintegrate] [Paralyze
            Weakness Blindness Poison Curse]
        peace [Sanctuary] [RemovePoison CureLight CureSerious CureCritic Heal RemoveCurse];
    ThiefGuildmasters Points(100) Points(100) [Thief]
        fight [Disarm Kick]
        peace [Hide Sneak];
    BardGuildmasters Points(100) Points(100) [Bard]
        fight [Kick]
        peace;
    WarriorGuildmasters Points(100) Points(100) [Warrior]
        fight [Berserk] [Bash Kick Disarm]
        peace;
    PaladinGuildmasters ForEachLevel(5) Points(100) [Paladin]
        fight [Bash Kick WarCry Disarm] [RemovePoison CureLight CureCritic CureSerious LayHands]
        peace [RemovePoison CureLight CureSerious CureCritic LayHands];
    DruidGuildmasters ForEachLevel(10) Points(100) [Druid]
        fight [CreepingDoom Geyser Earthquake WindStorm] [CallLightning Thorn Vine Sunray FaerieFire
            AnimalSummoning]
        peace [Camouflage];
    PsiGuildmasters ForEachLevel(10) Points(100) [Psionicist]
        fight [Blast Fear PhantasmalKiller]
        peace [SpellShield Vanish IllusionaryShroud];
    RangerGuildmasters ForEachLevel(5) ForEachLevel(5) [Ranger]
        fight [Stun] [Thrust Web FaerieFire]
        peace [Camouflage];
    GithyankiKnight Points(300) Points(300) [Cleric Ranger Warrior]
        fight [DispelMagic Berserk] [Bash Kick Disarm] [Thrust Stun Sanctuary Heal]
        peace [Sanctuary] [Heal];
    GithyankiMage Points(300) Points(300) [Cleric Mage]
        fight [IceStorm Earthquake] [DispelMagic Web] [ChillTouch Disintegrate AcidBlast]
        peace [Sanctuary FireShield] [Heal];
    AstralBeholder Points(500) Points(500) [Mage Warrior Psionicist Cleric Ranger]
        fight [DispelMagic Stun Bash Berserk Disarm SpellShield] [Blast EnergyDrain Disintegrate]
        peace [Sanctuary FireShield Invisibility] [Heal];
    AstralSpy Points(200) Points(200) [Thief]
        fight [Disarm Backstab]
        peace [Hide Sneak];
    AstralRanger Points(400) Points(400) [Ranger Cleric Warrior]
        fight [Stun Berserk DispelMagic] [Thrust Kick Disarm Heal]
        peace [Heal] [Sanctuary];
    AlkianWarrior Points(500) Points(500) [Mage Psionicist Cleric Ranger Warrior Druid]
        fight [DispelMagic Berserk] [VampyricTouch Disintegrate] [Bash Kick] [Stun LavaStorm AcidRain]
            [Blast] [Heal]
        peace [Sanctuary Heal FireShield] [ElectricShield ColdShield PoisonShield] [VampireShield
            ManaShield MoveShield];
    AlkianFetch Points(500) Points(500) [Mage Psionicist Cleric Ranger Warrior Druid]
        fight [DispelMagic Berserk] [VampyricTouch Bash Fireball Stun] [LavaStorm Disintegrate AcidRain]
            [Heal AcidBlast]
        peace [Sanctuary Heal FireShield];
    AlkianHolly Points(500) Points(500) [Cleric Paladin Mage Psionicist Warrior Ranger]
        fight [DispelMagic Berserk Bash LayHands] [Disintegrate Fireball LavaStorm Stun]
        peace [Heal Sanctuary FireShield];
    AlkianDemonspawn Points(500) Points(500) [Mage Psionicist Cleric Ranger Warrior Druid]
        fight [DispelMagic Berserk] [VampyricTouch Fireball Stun] [Earthquake CallLightning CreepingDoom]
            [LavaStorm Disintegrate AcidRain] [Heal AcidBlast] [Poison PoisonGas]
        peace [Sanctuary Heal FireShield];
    AlkianUndertaker Points(500) Points(500) [Cleric Mage Druid Ranger]
        fight [Earthquake CreepingDoom Vine Thorn] [CallLightning Heal Berserk Stun]
        peace [Heal Sanctuary FireShield];
    GenericAlkian Points(500) Points(500) [Cleric Mage Druid Ranger Thief Psionicist]
        fight [DispelMagic Berserk] [VampyricTouch Heal] [Stun Poison] [Blast]
        peace [Sanctuary FireShield Heal] [Hide Sneak] [VampireShield];
    AlkianMaster Points(500) Points(500) [Cleric Mage Druid Ranger Thief Psionicist]
        fight [DispelMagic Berserk Stun] [Fireball Disintegrate] [LavaStorm CallLightning PoisonGas]
            [AcidRain Kick CreepingDoom] [Blast] [Trip Heal]
        peace [Sanctuary FireShield] [Heal];
    DeepWarrior Points(500) Points(500) [Mage Psionicist Cleric Ranger Warrior Druid]
        fight [DispelMagic Berserk Sleep] [VampyricTouch Disintegrate] [Bash] [Stun LavaStorm AcidRain]
            [Blast] [Weakness Heal]
        peace [Sanctuary Heal FireShield] [ElectricShield ColdShield PoisonShield] [VampireShield
            ManaShield MoveShield];
}
