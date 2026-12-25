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
    /// So much more than anybody has.
    pub mana: i16,
    pub movement: i16,
    /// It is of these classes, at its own level.
    pub classes: &'static [Class],
    /// For when there is somebody to fight.
    pub in_fight: &'static [&'static [Skill]],
    pub in_peace: &'static [&'static [Skill]],
}

/// A mage: `generic_mage`.
pub const MAGE: Abilities = Abilities {
    mana: 100,
    movement: 100,
    classes: &[Class::Mage],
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
    mana: 100,
    movement: 100,
    classes: &[Class::Cleric],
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
    mana: 100,
    movement: 100,
    classes: &[Class::Warrior],
    in_fight: &[&[Skill::Bash, Skill::Disarm], &[Skill::Berserk]],
    in_peace: &[],
};

/// A thief: `generic_thief`.
pub const THIEF: Abilities = Abilities {
    mana: 100,
    movement: 100,
    classes: &[Class::Thief],
    in_fight: &[&[Skill::Backstab, Skill::Disarm, Skill::Trip]],
    in_peace: &[&[Skill::Hide, Skill::Sneak]],
};

/// A paladin: `generic_paladin`.
pub const PALADIN: Abilities = Abilities {
    mana: 100,
    movement: 100,
    classes: &[Class::Paladin],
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
    mana: 100,
    movement: 100,
    classes: &[Class::Druid],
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
    mana: 100,
    movement: 100,
    classes: &[Class::Psionicist],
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
    mana: 100,
    movement: 100,
    classes: &[Class::Ranger],
    in_fight: &[
        &[Skill::Stun],
        &[Skill::Thrust, Skill::Web, Skill::FaerieFire],
    ],
    in_peace: &[
        &[Skill::Camouflage],
        &[Skill::AcidShield, Skill::PoisonShield],
    ],
};
