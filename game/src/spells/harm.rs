//! The spells that hurt.
//!
//! There are three kinds: [`Bolts`], one after the other, each of which may miss; a [`Touch`] that
//! always hurts, though only half as much if somebody saves themselves; and a [`Storm`] for
//! everybody around.

use super::saving::Saving;
use super::working::{
    Around, Fate, Magic, Needs, Source, Working, classes_of, has_gone, is_god, level_of, reads,
    saves, show, show_actor,
};
use crate::class::{Class, Classes};
use crate::effects::change::{Change, On};
use crate::effects::lasting::{Effect, Joining, Lasts};
use crate::fight::Means;
use crate::random::Random;
use crate::skills::Skill;
use crate::telling::{Act, Telling, To};
use crate::world::code::Sector;
use crate::world::flags::{AffectFlags, Immunities};
use crate::world::live::{CharacterId, Down, World};

/// How a spell hurts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Harm {
    Bolts(Bolts),
    Touch(Touch),
    Storm(Storm),
}

/// So many dice as the spell has levels, with these sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sides {
    /// For casters of a single class.
    pub pure: i32,
    pub others: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bolts {
    pub needs: Needs,
    /// One for so many levels of the caster, at least one and at most `most`. Whoever has reached
    /// the last level of a mortal has one more. A wand has only one.
    pub one_per: u8,
    pub most: u8,
    pub sides: Sides,
    /// Helps against it: see [`Saver`](super::saving::Saver).
    pub bonus: i32,
    /// Out of a wand it is a rod that somebody has to save themselves from, and no spell.
    pub is_a_rod: bool,
    pub misses: Option<Misses>,
    pub in_water: InWater,
    /// Whoever is hit gets weak.
    pub chills: bool,
    pub charge: Charge,
}

/// What is read of a bolt that misses, by the caster, the others and the one who was lucky.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Misses {
    pub caster: &'static str,
    pub others: &'static str,
    pub victim: &'static str,
    /// Those who do not see the caster read nothing.
    pub hidden: bool,
}

/// What happens to a bolt under water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InWater {
    /// Nothing.
    Same,
    /// It does as much, but it does not look so.
    Weaker {
        caster: &'static str,
        others: &'static str,
    },
    /// Whoever would be hit is hit like everybody around, by one part in so many of it.
    Spreads { one_in: i32, seen: Seen },
    /// The same, but all bolts are one, and nobody has to be hit first.
    SpreadsAtOnce { one_in: i32, seen: Seen },
}

/// How much is left of the power, for monks to take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    Nothing,
    /// From each bolt that hits.
    OfHits,
    /// From each bolt.
    OfAll,
    /// Once, when all is over, whatever hit.
    AtTheEnd,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub needs: Needs,
    /// Before it hurts, for the others and for the one whom it is about to hurt.
    pub begins: Option<(&'static str, &'static str)>,
    pub sides: Sides,
    pub bonus: i32,
}

/// What is read of a storm in the room, and what elsewhere in the zone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub here: &'static str,
    pub near: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Storm {
    pub needs: Needs,
    /// None if it does not hurt by itself.
    pub sides: Option<Sides>,
    /// One for 60 levels of the caster, as with [`Bolts`], and at most two.
    pub comes_again: bool,
    /// It is half as strong if the one whom it was cast on saves themselves, who is the caster.
    pub may_be_halved: bool,
    pub seen: Seen,
    pub in_water: Option<Seen>,
    pub brings: Brings,
}

/// What a storm does to those whom it hurts and does not kill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brings {
    Nothing,
    Cold,
    /// It throws them down.
    Wind,
    Poison,
}

const ANYWHERE: Needs = Needs(&[]);

const fn sides(pure: i32, others: i32) -> Sides {
    Sides { pure, others }
}

const fn misses(
    caster: &'static str,
    others: &'static str,
    victim: &'static str,
) -> Option<Misses> {
    Some(Misses {
        caster,
        others,
        victim,
        hidden: false,
    })
}

const SHOCKING_GRASP: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 10,
    most: 6,
    sides: sides(5, 3),
    bonus: 0,
    is_a_rod: false,
    misses: misses(
        "You try and $CgShock$CN $N with your grasp, but you fail!",
        "$n tried to $CgShock$CN $N but failed!",
        "$n tried to $CgShock$CN you, but failed.",
    ),
    in_water: InWater::Spreads {
        one_in: 3,
        seen: Seen {
            here: "Electrical current flows around you!",
            near: "You feel a slight tingling around you!",
        },
    },
    chills: false,
    charge: Charge::Nothing,
});

const ELECTROCUTE: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 15,
    most: 5,
    sides: sides(8, 6),
    bonus: 0,
    is_a_rod: false,
    misses: misses(
        "You send out a bolt of $CgElectricity$CN, but it misses $N",
        "$n sends out a bolt of $CgElectricity$CN toward $N, but misses!",
        "A bolt of $CgElectricity$CN goes flying by!",
    ),
    in_water: InWater::Spreads {
        one_in: 3,
        seen: Seen {
            here: "Electrical current flows around you!",
            near: "You feel a slight tingling of energy!",
        },
    },
    chills: false,
    charge: Charge::OfHits,
});

const ELECTRIC_FIRE: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 20,
    most: 4,
    sides: sides(11, 9),
    bonus: 0,
    is_a_rod: false,
    misses: misses(
        "You send a bolt of $CyElectric Fire$CN right past $N!",
        "$n misses $N with $s bolt of $CyElectric Fire$CN.",
        "$n missed you with $s bolt of $CyElectric Fire$CN.",
    ),
    in_water: InWater::SpreadsAtOnce {
        one_in: 3,
        seen: Seen {
            here: "Electricity surges through the water!",
            near: "You wonder why your hair is standing up!",
        },
    },
    chills: false,
    charge: Charge::Nothing,
});

const BURNING_HANDS: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 15,
    most: 5,
    sides: sides(8, 6),
    bonus: 0,
    is_a_rod: false,
    misses: misses(
        "Your $CrBurning Hands$CN can't get a hold of $N",
        "$n reaches out with $CrBurning HAnds$CN, but misses $N",
        "$n tried to $CrBurn$CN you, but missed.",
    ),
    in_water: InWater::Weaker {
        caster: "You notice the water seems to be cooling your hands.\n\r",
        others: "You notice the water is keeping $n's hands from burning as bright.",
    },
    chills: false,
    charge: Charge::Nothing,
});

const FIRE_WIND: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 20,
    most: 4,
    sides: sides(11, 9),
    bonus: 0,
    is_a_rod: true,
    misses: misses(
        "Your $CrFire Wind$CN blows right past $N",
        "$n's $CrWind of Fire$CN blows past $N",
        "A blast of $Crhot air$CN just misses you.",
    ),
    in_water: InWater::Weaker {
        caster: "You notice the wind's flames do not seem as high.\n\r",
        others: "You notice the water attacks the fire wind's strength.",
    },
    chills: false,
    charge: Charge::Nothing,
});

const FLAMESTRIKE: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 25,
    most: 4,
    sides: sides(14, 12),
    bonus: -1,
    is_a_rod: true,
    misses: misses(
        "Your $Crflames$CN go flying by $N, missing completely.",
        "$n tried to $Crflame$CN $N, but missed.",
        "$n tried to $Crburn$CN you with their $Crflamestrike$CN.",
    ),
    in_water: InWater::Weaker {
        caster: "You notice the flames are being reduced by the water.\n\r",
        others: "The water seems to be sapping the flames' strength.",
    },
    chills: false,
    charge: Charge::OfHits,
});

const FIREBALL: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 30,
    most: 3,
    sides: sides(18, 15),
    bonus: -1,
    is_a_rod: true,
    misses: Some(Misses {
        caster: "You see your $Crfireball$CN fly by your intended target!\r\n",
        others: "$n sends a $Crfireball$CN through the room, missing $N by a mile.",
        victim: "$n's $Crfireball$CN cinges your hair as it flies by, just missing you.",
        hidden: true,
    }),
    in_water: InWater::Weaker {
        caster: "You notice your fireball does not seem as powerful as usual.\n\r",
        others: "The water seems to be sapping the fireballs' strength with each foot it moves.",
    },
    chills: false,
    charge: Charge::OfHits,
});

const CHILL_TOUCH: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 10,
    most: 6,
    sides: sides(5, 3),
    bonus: 0,
    is_a_rod: true,
    misses: misses(
        "You try and $Cbfreeze$CN $N with your touch, but miss!",
        "$n tried to $Cbfreeze$CN $N with a touch, but missed!",
        "$n tried to $Cbfreeze$CN you with a touch, but missed!",
    ),
    in_water: InWater::Same,
    chills: true,
    charge: Charge::Nothing,
});

const FROST_CLOUD: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 15,
    most: 5,
    sides: sides(8, 6),
    bonus: 0,
    is_a_rod: true,
    misses: misses(
        "You send out a $CbFrost Cloud$CN toward $N, but you miss!",
        "$n sends out a $CbFrost Cloud$CN toward $N, but $N gets away.",
        "$n tried to engulf you with a $CbFrost Cloud$CN, but you escape!",
    ),
    in_water: InWater::Same,
    chills: true,
    charge: Charge::AtTheEnd,
});

const ACID_BLAST: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 25,
    most: 3,
    sides: sides(14, 12),
    bonus: 0,
    is_a_rod: true,
    misses: misses(
        "A wave of $CrAcid$CN goes flying by $N",
        "$n just misses $N with a wave of $CrAcid$CN!",
        "$n sends a wave of $CrAcid$CN at you, but misses!",
    ),
    in_water: InWater::Same,
    chills: false,
    charge: Charge::AtTheEnd,
});

const ENERGY_DRAIN: Harm = Harm::Bolts(Bolts {
    needs: ANYWHERE,
    one_per: 20,
    most: 4,
    sides: sides(10, 8),
    bonus: -1,
    is_a_rod: true,
    misses: misses(
        "You tried to $CCdrain$CN $N's $Crenergy$CN, but you couldn't!",
        "$n tried to $CCdrain$CN $N, but failed!",
        "$n tried to $CCdrain$CN you.",
    ),
    in_water: InWater::Same,
    chills: false,
    charge: Charge::AtTheEnd,
});

const CALL_LIGHTNING: Harm = Harm::Bolts(Bolts {
    needs: Needs(&[
        (
            Around::Outdoors,
            "You must be outdoors to call on lightning.\n\r",
        ),
        (
            Around::Rain,
            "The weather is too good to allow lightning strikes.\n\r",
        ),
    ]),
    one_per: 30,
    most: 3,
    sides: sides(22, 22),
    bonus: 0,
    is_a_rod: true,
    misses: None,
    in_water: InWater::Spreads {
        one_in: 1,
        seen: WATER_TINGLES,
    },
    chills: false,
    charge: Charge::OfAll,
});

pub(super) const WATER_TINGLES: Seen = Seen {
    here: "Electrical Energy surges through the water around you!",
    near: "You feel a slight tingling of electricity in the water around you!",
};

const fn touch(pure: i32, others: i32, bonus: i32) -> Harm {
    Harm::Touch(Touch {
        needs: ANYWHERE,
        begins: None,
        sides: sides(pure, others),
        bonus,
    })
}

const HARMFUL_TOUCH: Harm = touch(5, 3, 0);
const WITHER: Harm = touch(7, 5, 0);
const RUPTURE: Harm = touch(9, 7, -1);
const IMPLODE: Harm = touch(11, 9, -1);
const DISINTEGRATE: Harm = touch(20, 16, -2);

const THORN: Harm = Harm::Touch(Touch {
    needs: Needs(&[(
        Around::Wilderness,
        "You must be in the wilderness to call upon thorns.\n\r",
    )]),
    begins: None,
    sides: sides(6, 6),
    bonus: 0,
});

const VINE: Harm = Harm::Touch(Touch {
    needs: Needs(&[(
        Around::Wilderness,
        "You must be in the wilderness to call upon vines.\n\r",
    )]),
    begins: Some((
        "Vines erupt from the ground, grasping violently at $n!",
        "Vines erupt from the ground, grasping at you!\n\r",
    )),
    sides: sides(9, 9),
    bonus: 0,
});

/// A storm like most of them.
const STORM: Storm = Storm {
    needs: ANYWHERE,
    sides: None,
    comes_again: false,
    may_be_halved: false,
    seen: Seen { here: "", near: "" },
    in_water: None,
    brings: Brings::Nothing,
};

const CHAIN_ELECTROCUTION: Harm = Harm::Storm(Storm {
    sides: Some(sides(13, 11)),
    seen: Seen {
        here: "Blinding bursts of electricity fly wildly everywhere!",
        near: "You hear the loud crackle of intense electricity nearby!",
    },
    in_water: Some(WATER_TINGLES),
    ..STORM
});

const LAVA_STORM: Harm = Harm::Storm(Storm {
    sides: Some(sides(18, 15)),
    seen: Seen {
        here: "The skies rain molten rock!",
        near: "You feel a blast of hot air as the temperature rises dramatically!",
    },
    in_water: Some(Seen {
        here: "The water hisses as lava drops from above!",
        near: "You feel the water temperature rise dramatically!",
    }),
    ..STORM
});

const ICE_STORM: Harm = Harm::Storm(Storm {
    sides: Some(sides(10, 8)),
    seen: Seen {
        here: "The air freezes as the surroundings are blasted with ice!",
        near: "You feel a blast of cold air as the temperature drops dramatically!",
    },
    brings: Brings::Cold,
    ..STORM
});

const ACID_RAIN: Harm = Harm::Storm(Storm {
    sides: Some(sides(13, 11)),
    seen: Seen {
        here: "The surroundings are blackened and scarred by a downpour of acid!",
        near: "You are nearly overwhelmed by the pungent stench of acid nearby!",
    },
    ..STORM
});

const POISON_GAS: Harm = Harm::Storm(Storm {
    seen: Seen {
        here: "A billowing green cloud of poison gas envelops the area!",
        near: "You feel nauseated as you catch the scent of poison gas!",
    },
    brings: Brings::Poison,
    ..STORM
});

const WIND_STORM: Harm = Harm::Storm(Storm {
    needs: Needs(&[(
        Around::Outdoors,
        "You must be outdoors to create a wind storm.\n\r",
    )]),
    sides: Some(sides(3, 3)),
    seen: Seen {
        here: "A windstorm quickly builds and unleashes its fury!",
        near: "You feel a sudden blast of wind!",
    },
    brings: Brings::Wind,
    ..STORM
});

const GEYSER: Harm = Harm::Storm(Storm {
    needs: Needs(&[(
        Around::Outdoors,
        "You must be outdoors to create a geyser.\n\r",
    )]),
    sides: Some(sides(12, 12)),
    comes_again: true,
    seen: Seen {
        here: "A Geyser erupts from the ground in a huge column of searing steam!",
        near: "You feel a blast of hot humid air!",
    },
    ..STORM
});

const EARTHQUAKE: Harm = Harm::Storm(Storm {
    sides: Some(sides(12, 12)),
    seen: Seen {
        here: "Debris flies as the earth cracks and heaves beneath your feet!",
        near: "You almost lose your balance as violent tremors rock you!",
    },
    ..STORM
});

const CREEPING_DOOM: Harm = Harm::Storm(Storm {
    needs: Needs(&[(
        Around::Wilderness,
        "You must be in the wilderness to call upon your insect friends.\n\r",
    )]),
    sides: Some(sides(22, 22)),
    may_be_halved: true,
    seen: Seen {
        here: "A huge swarm of voracious insects descend upon the unwary!",
        near: "You hear the buzzing of millions of insects nearby!",
    },
    ..STORM
});

/// How this spell hurts. None if it does something else.
pub const fn of(spell: Skill) -> Option<&'static Harm> {
    Some(match spell {
        Skill::ShockingGrasp => &SHOCKING_GRASP,
        Skill::Electrocute => &ELECTROCUTE,
        Skill::ElectricFire => &ELECTRIC_FIRE,
        Skill::BurningHands => &BURNING_HANDS,
        Skill::FireWind => &FIRE_WIND,
        Skill::Flamestrike => &FLAMESTRIKE,
        Skill::Fireball => &FIREBALL,
        Skill::ChillTouch => &CHILL_TOUCH,
        Skill::FrostCloud => &FROST_CLOUD,
        Skill::AcidBlast => &ACID_BLAST,
        Skill::EnergyDrain => &ENERGY_DRAIN,
        Skill::CallLightning => &CALL_LIGHTNING,
        Skill::HarmfulTouch => &HARMFUL_TOUCH,
        Skill::Wither => &WITHER,
        Skill::Rupture => &RUPTURE,
        Skill::Implode => &IMPLODE,
        Skill::Disintegrate => &DISINTEGRATE,
        Skill::Thorn => &THORN,
        Skill::Vine => &VINE,
        Skill::ChainElectrocution => &CHAIN_ELECTROCUTION,
        Skill::LavaStorm => &LAVA_STORM,
        Skill::IceStorm => &ICE_STORM,
        Skill::AcidRain => &ACID_RAIN,
        Skill::PoisonGas => &POISON_GAS,
        Skill::WindStorm => &WIND_STORM,
        Skill::Geyser => &GEYSER,
        Skill::Earthquake => &EARTHQUAKE,
        Skill::CreepingDoom => &CREEPING_DOOM,
        _ => return None,
    })
}

/// The last level that a mortal reaches: `MAX_MORT`.
pub(crate) const LAST_MORTAL: u8 = 125;

/// How often a spell strikes that does so once for `one_per` levels of its caster.
pub(super) fn strikes(level: u8, one_per: u8, most: u8) -> u8 {
    (level / one_per).clamp(1, most) + u8::from(level == LAST_MORTAL)
}

/// Bolts and touches do nothing without anybody.
pub(super) fn carry_out(
    stage: &mut impl Magic,
    working: Working,
    on: Option<CharacterId>,
    harm: &Harm,
) {
    let needs = match harm {
        Harm::Bolts(bolts) => bolts.needs,
        Harm::Touch(touch) => touch.needs,
        Harm::Storm(storm) => storm.needs,
    };
    if !needs.are_met(stage, working.caster) {
        return;
    }
    match (harm, on) {
        (Harm::Bolts(bolts), Some(victim)) => bolts.strike(stage, &working, victim),
        (Harm::Touch(touch), Some(victim)) => touch.hurt(stage, &working, victim),
        (Harm::Storm(storm), on) => storm.rage(stage, &working, on),
        (_, None) => (),
    }
}

pub(super) fn is_under_water(stage: &impl Magic, who: CharacterId) -> bool {
    let world = stage.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    room.is_some_and(|room| room.sector.known() == Some(Sector::Underwater))
}

/// `dice(level, sides)`
fn points(stage: &mut impl Magic, working: &Working, sides: Sides) -> i32 {
    let sides = match classes_of(stage.world(), working.caster).is_pure() {
        true => sides.pure,
        false => sides.others,
    };
    stage.random().dice(working.level.into(), sides)
}

impl Bolts {
    fn strike(&self, stage: &mut impl Magic, working: &Working, victim: CharacterId) {
        let &Working {
            spell,
            caster,
            source,
            ..
        } = working;
        let (count, saving) = match source {
            Source::Wand if self.is_a_rod => (1, Saving::Rod),
            Source::Wand => (1, Saving::Spell),
            _ => (
                strikes(level_of(stage.world(), caster), self.one_per, self.most),
                Saving::Spell,
            ),
        };
        if let InWater::SpreadsAtOnce { one_in, seen } = self.in_water
            && is_under_water(stage, caster)
        {
            let points = points(stage, working, self.sides) / one_in;
            strike_around(
                stage,
                caster,
                working.level,
                Means::Skill(spell),
                points,
                seen,
                Brings::Nothing,
            );
            return;
        }
        for _ in 0..count {
            let hits = !saves(stage, victim, saving, self.bonus);
            let mut fate = Fate::Lives;
            if hits {
                let points = points(stage, working, self.sides);
                // Whoever hits themselves may have fled from the water.
                fate = match (is_under_water(stage, caster), self.in_water) {
                    (true, InWater::Spreads { one_in, seen }) => {
                        strike_around(
                            stage,
                            caster,
                            working.level,
                            Means::Skill(spell),
                            points / one_in,
                            seen,
                            Brings::Nothing,
                        );
                        // They may be among those whom it killed.
                        match stage.world().character(victim) {
                            Some(_) => Fate::Lives,
                            None => Fate::Died,
                        }
                    }
                    (
                        true,
                        InWater::Weaker {
                            caster: own,
                            others,
                        },
                    ) => {
                        reads(stage, caster, own);
                        show(stage, others, caster, true);
                        stage.hurt(caster, victim, points, Means::Skill(spell))
                    }
                    _ => stage.hurt(caster, victim, points, Means::Skill(spell)),
                };
                if self.chills && fate == Fate::Lives {
                    chill(stage, working.level, victim);
                }
            } else if let Some(misses) = &self.misses {
                misses.show(stage, caster, victim);
            }
            if self.charge == Charge::OfAll || (self.charge == Charge::OfHits && hits) {
                stage.world_mut().leaves_energy(caster, victim, spell);
            }
            if fate == Fate::Died || has_gone(stage, caster) {
                break;
            }
        }
        if self.charge == Charge::AtTheEnd {
            stage.world_mut().leaves_energy(caster, victim, spell);
        }
    }
}

impl Misses {
    fn show(&self, stage: &mut impl Magic, caster: CharacterId, victim: CharacterId) {
        for (text, to) in [
            (self.caster, To::Actor),
            (self.others, To::Room),
            (self.victim, To::Other),
        ] {
            let act = Act {
                hidden: self.hidden,
                ..Act::new(text, caster).towards(victim)
            };
            stage.act(&act, to);
        }
    }
}

impl Touch {
    fn hurt(&self, stage: &mut impl Magic, working: &Working, victim: CharacterId) {
        if let Some((others, own)) = self.begins {
            show(stage, others, victim, true);
            reads(stage, victim, own);
        }
        let mut points = points(stage, working, self.sides);
        if saves(stage, victim, Saving::Spell, self.bonus) {
            points /= 2;
        }
        let _: Fate = stage.hurt(working.caster, victim, points, Means::Skill(working.spell));
    }
}

impl Storm {
    fn rage(&self, stage: &mut impl Magic, working: &Working, on: Option<CharacterId>) {
        let caster = working.caster;
        let is_wet = is_under_water(stage, caster);
        let seen = self.in_water.filter(|_| is_wet).unwrap_or(self.seen);
        let count = match self.comes_again {
            true => strikes(level_of(stage.world(), caster), 60, 2),
            false => 1,
        };
        for _ in 0..count {
            if has_gone(stage, caster) {
                break;
            }
            let mut points = self.sides.map_or(0, |sides| points(stage, working, sides));
            if self.may_be_halved && on.is_some_and(|on| saves(stage, on, Saving::Breath, 0)) {
                points /= 2;
            }
            strike_around(
                stage,
                caster,
                working.level,
                Means::Skill(working.spell),
                points,
                seen,
                self.brings,
            );
        }
    }
}

/// Hurts everybody in the room whom the caster may hurt, and lets those know who are in the same
/// zone: `area_affect`.
pub(super) fn strike_around(
    stage: &mut impl Magic,
    caster: CharacterId,
    level: u8,
    spell: Means,
    points: i32,
    seen: Seen,
    brings: Brings,
) {
    show_actor(stage, seen.here, caster);
    show(stage, seen.here, caster, true);
    // A shield may end the caster here, and whoever has it is poisoned by them all the same.
    let classes = classes_of(stage.world(), caster);
    for_all_around(stage, caster, seen.near, |stage, who| {
        if saves(stage, who, Saving::Breath, -2)
            || stage.hurt(caster, who, points, spell) == Fate::Died
        {
            return;
        }
        match brings {
            Brings::Nothing => (),
            Brings::Cold => chill(stage, level, who),
            Brings::Wind => throw_down(stage, who),
            Brings::Poison => poison(stage, level, classes, who),
        }
        stage.notices(who, caster, spell);
    });
}

/// This happens to each in the room whom somebody may hurt, one after the other as they came into the
/// game. Those elsewhere in the same zone read the text. Whoever is gone meanwhile is left out.
pub(super) fn for_all_around<S: Magic>(
    stage: &mut S,
    by: CharacterId,
    near: &'static str,
    mut happens: impl FnMut(&mut S, CharacterId),
) {
    let all: Vec<_> = stage.world().characters().map(|(who, _)| who).collect();
    for who in all {
        match how_near(stage.world(), by, who) {
            Some(Near::Here) if may_hurt(stage, by, who) => happens(stage, who),
            Some(Near::InTheZone) => show_actor(stage, near, who),
            Some(Near::Here) | None => (),
        }
    }
}

/// Where a storm finds somebody.
pub(super) enum Near {
    Here,
    /// In another room of the same zone.
    InTheZone,
}

/// None if they are far away, or if one of the two is gone since it began.
pub(super) fn how_near(world: &World, caster: CharacterId, who: CharacterId) -> Option<Near> {
    let (here, there) = (world.room_of(caster)?, world.room_of(who)?);
    if here == there {
        return Some(Near::Here);
    }
    (world.room(here)?.zone == world.room(there)?.zone).then_some(Near::InTheZone)
}

/// Whether a storm of this caster hurts somebody: `can_hurt` in utility.c. A god reads that it was
/// tried.
pub(crate) fn may_hurt(stage: &mut impl Magic, caster: CharacterId, who: CharacterId) -> bool {
    if is_god(stage, who) {
        reads(stage, who, "Some puny mortal tries to hurt you.\n\r");
        return false;
    }
    let world = stage.world();
    who != caster
        && (world.are_areas_deadly() || world.may_attack(caster, who).is_ok())
        && !world.are_together(who, caster)
}

/// Something that begins now and lasts for some hours, whoever did it.
pub(super) fn for_hours(of: Skill, hours: u8, change: Change) -> Effect {
    Effect {
        of: of.number() as i16,
        left: hours.into(),
        change,
        lasts: Lasts::Hours,
        bonus: 0,
        caster: None,
    }
}

/// They are under something from now on. With `joining` it is made one with what they are under
/// already.
pub(super) fn begin(
    stage: &mut impl Magic,
    who: CharacterId,
    effect: Effect,
    joining: Option<Joining>,
) {
    let Some(mut effects) = stage.world_mut().effects_mut(who) else {
        return;
    };
    match joining {
        Some(joining) => effects.join(effect, joining),
        None => effects.begin(effect),
    };
}

/// The cold takes the strength of whoever does not save themselves: `cold_effect`.
fn chill(stage: &mut impl Magic, level: u8, who: CharacterId) {
    if saves(stage, who, Saving::Spell, 0) {
        return;
    }
    reads(stage, who, "$CBYou are frozen by the biting cold!$CN\n\r");
    show(
        stage,
        "$CB$n's strength is sapped by the biting cold!$CN",
        who,
        true,
    );
    let weaker = Change {
        on: On::Strength.number(),
        by: -3,
        flags: 0,
    };
    begin(stage, who, for_hours(Skill::Weakness, level, weaker), None);
}

/// `wind_effect`
pub(super) fn throw_down(stage: &mut impl Magic, who: CharacterId) {
    if saves(stage, who, Saving::Paralysis, 0) {
        return;
    }
    reads(
        stage,
        who,
        "$CMYou're knocked to the ground by a blast of wind!\n\r$CN",
    );
    show(
        stage,
        "$CM$n is knocked to the ground by a blast of wind!$CN",
        who,
        true,
    );
    stage.world_mut().goes_down(who, Down::Sitting);
}

/// How much poison takes in an hour from somebody who is not immune.
fn venom(level: u8, classes: Classes) -> i32 {
    let most = i32::from(LAST_MORTAL / 4);
    let by_level = (f64::from(level) / f64::from(LAST_MORTAL)).sqrt();
    let venom = (f64::from(most) * by_level) as i32;
    match (classes.set.has(Class::Cleric), classes.is_pure()) {
        (true, true) => venom * 5,
        (true, false) => venom * 2,
        (false, _) => venom,
    }
}

/// What is left of so many points for somebody who may be immune against this:
/// `ApplyImmuneToDamage`.
pub(super) fn as_felt(world: &World, who: CharacterId, points: i32, against: Immunities) -> i32 {
    let immunity = world.flags_of(who).unwrap_or_default().immunity;
    if immunity.immune.has(against) {
        points / 4
    } else if immunity.resistant.has(against) {
        points / 2
    } else if immunity.susceptible.has(against) {
        points * 2
    } else {
        points
    }
}

/// Poison of whoever has these classes runs through somebody, as strong as this level makes it, if nothing
/// saves them: `poison_effect`.
pub fn poison(stage: &mut impl Magic, level: u8, classes: Classes, who: CharacterId) {
    if saves(stage, who, Saving::Paralysis, 4) {
        return;
    }
    let flags = stage.world().flags_of(who).unwrap_or_default();
    let venom = venom(level, classes);
    let venom = as_felt(stage.world(), who, venom, Immunities::POISON);
    reads(
        stage,
        who,
        "$CrDeadly poison runs through your body!$CN\n\r",
    );
    show(stage, "$Cr$n is poisoned!$CN", who, true);
    let drains = Change {
        on: On::Poison.number(),
        by: venom.into(),
        flags: AffectFlags::POISON.0.cast_signed(),
    };
    let average = Joining {
        half_the_time: true,
        half_the_strength: false,
    };
    let effect = for_hours(Skill::Poison, level / 50 + 1, drains);
    begin(stage, who, effect, Some(average));
    let is_paralysed = flags.affected.has(AffectFlags::PARALYSIS);
    let is_immune = flags.immunity.immune.has(Immunities::POISON);
    if is_immune || is_paralysed || saves(stage, who, Saving::Paralysis, 5) {
        return;
    }
    let numbers = stage.world().numbers_of(who).unwrap_or_default();
    let weakness = 20 - i32::from(numbers.constitution);
    if stage.random().percent() < weakness.max(1) {
        reads(stage, who, "$CRThe poison overcomes you!$CN");
        let stiff = Change {
            on: On::Nothing.number(),
            by: 0,
            flags: AffectFlags::PARALYSIS.0.cast_signed(),
        };
        let effect = for_hours(Skill::Paralyze, 1, stiff);
        begin(stage, who, effect, Some(Joining::default()));
        show(stage, "$CR$n is paralyzed by the poison!$CN", who, true);
        stage.world_mut().stun(who);
    }
}
