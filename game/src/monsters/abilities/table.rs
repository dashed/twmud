//! What the monsters of each kind of procedure can do: the lists in smart_mobs.c.
//!
//! They try the sets in this order, and do the best of the first one in which anything is of use. The
//! server's lists have twenty more names in them, such as flail, meditate and animate dead, of which
//! nothing there knows when they are of use. No monster has ever done one of these, so they are not
//! here.

use crate::class::Class;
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

/// A mage: `generic_mage`.
pub const MAGE: Abilities = Abilities {
    start: Start::new(100, 100, &[Class::Mage]),
    in_fight: &[
        &[
            Skill::IceStorm,
            Skill::ChainElectrocution,
            Skill::AcidRain,
            Skill::LavaStorm,
        ],
        &[Skill::DispelMagic],
        &[
            Skill::ElectricFire,
            Skill::AcidBlast,
            Skill::Fireball,
            Skill::FrostCloud,
        ],
        &[
            Skill::ChillTouch,
            Skill::BurningHands,
            Skill::ShockingGrasp,
            Skill::EnergyDrain,
            Skill::Electrocute,
            Skill::FireWind,
            Skill::Flamestrike,
            Skill::Sleep,
        ],
    ],
    in_peace: &[
        &[Skill::FireShield],
        &[
            Skill::ElectricShield,
            Skill::ColdShield,
            Skill::VampireShield,
        ],
    ],
};

/// A cleric: `old_generic_cleric`.
pub const CLERIC: Abilities = Abilities {
    start: Start::new(100, 100, &[Class::Cleric]),
    in_fight: &[
        &[Skill::PoisonGas],
        &[Skill::DispelMagic],
        &[
            Skill::HarmfulTouch,
            Skill::Wither,
            Skill::Rupture,
            Skill::Implode,
            Skill::Disintegrate,
        ],
        &[
            Skill::Paralyze,
            Skill::Weakness,
            Skill::Blindness,
            Skill::Poison,
            Skill::Curse,
        ],
    ],
    in_peace: &[
        &[Skill::Sanctuary],
        &[
            Skill::RemovePoison,
            Skill::CureLight,
            Skill::CureSerious,
            Skill::CureCritic,
            Skill::Heal,
            Skill::RemoveCurse,
        ],
    ],
};

/// A warrior: `generic_warrior`.
pub const WARRIOR: Abilities = Abilities {
    start: Start::new(100, 100, &[Class::Warrior]),
    in_fight: &[&[Skill::Bash, Skill::Disarm], &[Skill::Berserk]],
    in_peace: &[],
};

/// A thief: `generic_thief`.
pub const THIEF: Abilities = Abilities {
    start: Start::new(100, 100, &[Class::Thief]),
    in_fight: &[&[Skill::Backstab, Skill::Disarm, Skill::Trip]],
    in_peace: &[&[Skill::Hide, Skill::Sneak]],
};

/// A paladin: `generic_paladin`.
pub const PALADIN: Abilities = Abilities {
    start: Start::new(100, 100, &[Class::Paladin]),
    in_fight: &[
        &[Skill::Bash, Skill::Kick, Skill::WarCry, Skill::Disarm],
        &[
            Skill::RemovePoison,
            Skill::CureLight,
            Skill::CureCritic,
            Skill::CureSerious,
            Skill::LayHands,
        ],
    ],
    in_peace: &[
        &[
            Skill::RemovePoison,
            Skill::CureLight,
            Skill::CureSerious,
            Skill::CureCritic,
            Skill::LayHands,
        ],
        &[Skill::MoveShield, Skill::EnergyShield],
    ],
};

/// A druid: `generic_druid`.
pub const DRUID: Abilities = Abilities {
    start: Start::new(100, 100, &[Class::Druid]),
    in_fight: &[
        &[
            Skill::CreepingDoom,
            Skill::Geyser,
            Skill::Earthquake,
            Skill::WindStorm,
        ],
        &[
            Skill::CallLightning,
            Skill::Thorn,
            Skill::Vine,
            Skill::Sunray,
        ],
        &[Skill::FaerieFire, Skill::AnimalSummoning],
    ],
    in_peace: &[
        &[Skill::Camouflage],
        &[Skill::ColdShield, Skill::PoisonShield],
        &[Skill::AcidShield],
    ],
};

/// A psionicist: `generic_psi`.
pub const PSIONICIST: Abilities = Abilities {
    start: Start::new(100, 100, &[Class::Psionicist]),
    in_fight: &[
        &[Skill::Blast, Skill::PhantasmalKiller, Skill::Fear],
        &[Skill::Sleep],
    ],
    in_peace: &[
        &[Skill::SpellShield, Skill::Vanish, Skill::IllusionaryShroud],
        &[Skill::Tolerance],
    ],
};

/// A ranger: `generic_ranger`.
pub const RANGER: Abilities = Abilities {
    start: Start::new(100, 100, &[Class::Ranger]),
    in_fight: &[
        &[Skill::Stun],
        &[Skill::Thrust, Skill::Web, Skill::FaerieFire],
    ],
    in_peace: &[
        &[Skill::Camouflage],
        &[Skill::AcidShield, Skill::PoisonShield],
    ],
};
