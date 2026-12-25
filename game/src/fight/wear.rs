//! What a blow does to the things of whoever it hits: `DamageStuff` in scrap.c.

use savefile::Slot;

use super::means::{Breath, Means, Strike};
use crate::random::Random;
use crate::skills::Skill;
use crate::world::live::{CharacterId, ItemId, World};

/// What may break now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtRisk {
    /// This one, which somebody wears where the blow hits.
    One(ItemId),
    /// Whatever somebody wears or carries.
    All(Element),
}

/// What burns, melts or strikes everything that somebody has: `GetItemDamageType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Fire,
    Lightning,
    Acid,
}

impl Element {
    fn of(with: Means) -> Option<Element> {
        match with {
            Means::Breath(Breath::Fire) => Some(Element::Fire),
            Means::Breath(Breath::Lightning) => Some(Element::Lightning),
            Means::Breath(Breath::Acid) => Some(Element::Acid),
            Means::Skill(skill) => match skill {
                Skill::BurningHands
                | Skill::FireWind
                | Skill::Flamestrike
                | Skill::Fireball
                | Skill::LavaStorm => Some(Element::Fire),
                Skill::CallLightning
                | Skill::ShockingGrasp
                | Skill::Electrocute
                | Skill::ElectricFire
                | Skill::ChainElectrocution => Some(Element::Lightning),
                Skill::AcidBlast | Skill::AcidRain => Some(Element::Acid),
                // TODO(#20): the auras of fire and acid, which are no skills here yet.
                _ => None,
            },
            _ => None,
        }
    }
}

/// Fewer blows than one in four harm more than the skin.
const OFTEN: i32 = 25;

/// Whether this much damage is a risk for something that somebody has. It draws for that also if they
/// have nothing.
pub fn at_risk(
    world: &World,
    random: &mut impl Random,
    who: CharacterId,
    with: Means,
    damage: i32,
) -> Option<AtRisk> {
    if damage <= 0 || random.percent() >= OFTEN {
        return None;
    }
    let strike = match with {
        Means::Strike(Strike::Impale) => return None,
        Means::Strike(strike) => strike,
        _ => return Element::of(with).map(AtRisk::All),
    };
    // From the neck to what the hands hold.
    let place = random.number(Slot::FirstNeck as i32, Slot::Held as i32);
    let place = usize::try_from(place).ok().and_then(Slot::from_number)?;
    let item = world.worn(who, place)?;
    (damage > withstood(strike)?).then_some(AtRisk::One(item))
}

/// A blow that does no more than this breaks nothing. None if one of this kind never does.
fn withstood(strike: Strike) -> Option<i32> {
    match strike {
        Strike::Crush => Some(5),
        Strike::Pound | Strike::Smash | Strike::Smite => Some(10),
        Strike::Bite => Some(15),
        Strike::Hit | Strike::Claw => Some(20),
        Strike::Slash => Some(30),
        Strike::Pierce
        | Strike::Whip
        | Strike::Sting
        | Strike::Cleave
        | Strike::Stab
        | Strike::Impale => None,
    }
}
