//! The shields of fire, ice and the like that somebody has around them: `DoDamage` in fight.c.
//!
//! They burn whom their owner strikes, and not whoever strikes the owner. Each acts once in five
//! blows.

use rules::blows::{Wards, resisted};
use rules::flags::{AffectFlags, Immunities, MoreAffectFlags};

use super::words::Said;
use super::{Means, Scene, shown};
use crate::effects::change::Flags;
use crate::random::Random;
use crate::sight::is_immortal;
use crate::skills::Skill;
use crate::telling::{Act, Telling, To};
use crate::world::code::Sector;
use crate::world::live::{CharacterId, World};

/// One of these shields.
struct Shield {
    /// Whoever has this flag has the shield.
    flag: Flags,
    harm: Immunities,
    /// Water makes some weaker and others stronger, and there are other texts for that.
    in_water: Option<InWater>,
    said: Said,
    does: Does,
}

struct InWater {
    how: Water,
    said: Said,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Water {
    /// It has half its power before anything protects from it.
    Weakens,
    /// It does half as much in the end.
    Thins,
    /// It does twice as much in the end.
    Doubles,
}

/// What a shield does with its power.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    /// It adds to the blow, and wears what they have on as this does.
    Hurts(Skill),
    /// The same, and once in ten times they are poisoned.
    Poisons,
    /// The same, and half of it is for the owner.
    TakesLife,
    TakesMana,
    TakesMovement,
}

const fn first(affected: AffectFlags) -> Flags {
    Flags {
        affected,
        ..Flags::NONE
    }
}

const fn second(more: MoreAffectFlags) -> Flags {
    Flags {
        more,
        ..Flags::NONE
    }
}

/// In the order in which they act.
const SHIELDS: [Shield; 9] = [
    Shield {
        flag: first(AffectFlags::FIRESHIELD),
        harm: Immunities::FIRE,
        in_water: Some(InWater {
            how: Water::Weakens,
            said: Said {
                actor: "$CrYour shield of fire activates, but you notice the water seems to limit its potency.$CN",
                other: "$Cr$n shield of fire engulfs you, luckily the water seems to reduce its's effectiveness.$CN",
                room: "$Cr$n's fireshield envelops $N.$CN",
            },
        }),
        said: Said {
            actor: "$CrYour shield of fire activates.$CN",
            other: "$Cr$n shield of fire engulfs you!$CN",
            room: "$Cr$n's fireshield envelops $N.$CN",
        },
        does: Does::Hurts(Skill::FireShield),
    },
    Shield {
        flag: second(MoreAffectFlags::ELECSHIELD),
        harm: Immunities::ELEC,
        in_water: Some(InWater {
            how: Water::Doubles,
            said: Said {
                actor: "$CyYour shield of electricity activates, you notice the water seems to intensify its potency.$CN",
                other: "$Cy$n shield of electricity engulfs you, the water seems to intensify its potency.$CN",
                room: "$Cy$n's elecshield envelops $N.$CN",
            },
        }),
        said: Said {
            actor: "$CyYour shield of electricity activates.$CN",
            other: "$Cy$n shield of electricity engulfs you!$CN",
            room: "$Cy$n's elecshield envelops $N.$CN",
        },
        does: Does::Hurts(Skill::ElectricShield),
    },
    Shield {
        flag: second(MoreAffectFlags::COLDSHIELD),
        harm: Immunities::COLD,
        in_water: Some(InWater {
            how: Water::Doubles,
            said: Said {
                actor: "$CcYour shield of cold activates, you notice the water seems to intensify its potency.$CN",
                other: "$Cc$n shield of cold engulfs you, the water seems to increase its's effectiveness.$CN",
                room: "$Cc$n's coldshield envelops $N.$CN",
            },
        }),
        said: Said {
            actor: "$CcYour shield of cold activates.$CN",
            other: "$Cc$n shield of cold engulfs you!$CN",
            room: "$Cc$n's coldshield envelops $N.$CN",
        },
        does: Does::Hurts(Skill::ColdShield),
    },
    Shield {
        flag: second(MoreAffectFlags::POISONSHIELD),
        harm: Immunities::POISON,
        in_water: None,
        said: Said {
            actor: "$CgYour shield of poison activates.$CN",
            other: "$Cg$n shield of poison engulfs you!$CN",
            room: "$Cg$n's poisonshield envelops $N.$CN",
        },
        does: Does::Poisons,
    },
    Shield {
        flag: second(MoreAffectFlags::ENERGYSHIELD),
        harm: Immunities::ENERGY,
        in_water: None,
        said: Said {
            actor: "$CrYour shield of energy activates.$CN",
            other: "$Cr$n shield of energy engulfs you!$CN",
            room: "$Cr$n's energyshield envelops $N.$CN",
        },
        does: Does::Hurts(Skill::EnergyShield),
    },
    Shield {
        flag: second(MoreAffectFlags::ACIDSHIELD),
        harm: Immunities::ACID,
        in_water: Some(InWater {
            how: Water::Thins,
            said: Said {
                actor: "$CbYour shield of acid activates, but you notice the water seems to limit its potency.$CN",
                other: "$Cb$n shield of acid engulfs you, luckily the water seems to reduce its's effectiveness.$CN",
                room: "$Cb$n's acidshield envelops $N.$CN",
            },
        }),
        said: Said {
            actor: "$CbYour shield of acid activates.$CN",
            other: "$Cb$n shield of acid engulfs you!$CN",
            room: "$Cb$n's acidshield envelops $N.$CN",
        },
        does: Does::Hurts(Skill::AcidShield),
    },
    Shield {
        flag: second(MoreAffectFlags::VAMPSHIELD),
        harm: Immunities::DRAIN,
        in_water: None,
        said: Said {
            actor: "$CrYour shield of vampires  activates.$CN",
            other: "$Cr$n shield of vampires engulfs you!$CN",
            room: "$Cr$n's vampshield envelops $N.$CN",
        },
        does: Does::TakesLife,
    },
    Shield {
        flag: second(MoreAffectFlags::MANASHIELD),
        harm: Immunities::DRAIN,
        in_water: None,
        said: Said {
            actor: "$CwYour shield of mana activates.$CN",
            other: "$Cw$n shield of mana engulfs you!$CN",
            room: "$Cw$n's manashield envelops $N.$CN",
        },
        does: Does::TakesMana,
    },
    Shield {
        flag: second(MoreAffectFlags::MOVESHIELD),
        harm: Immunities::HOLD,
        in_water: None,
        said: Said {
            actor: "$CyYour shield of movement activates.$CN",
            other: "$Cy$n shield of movement engulfs you!$CN",
            room: "$Cy$n's moveshield envelops $N.$CN",
        },
        does: Does::TakesMovement,
    },
];

/// Each shield of whoever strikes gets its chance. Says how much the blow does with them.
pub(super) fn act(scene: &mut impl Scene, by: CharacterId, who: CharacterId, blow: i32) -> i32 {
    let world = scene.world();
    let room = world.room_of(by);
    if room != world.room_of(who) {
        return blow;
    }
    let sector = room.and_then(|room| world.room(room)).map(|is| is.sector);
    let under_water = sector == Some(Sector::Underwater.into());
    let mut blow = blow;
    for shield in &SHIELDS {
        // It is drawn for everybody, whether they have the shield or not.
        let acts = scene.random().number(1, 5) == 3;
        let flags = scene.world().flags_of(by);
        if acts && flags.is_some_and(|flags| flags.with(shield.flag) == flags) {
            shield.acts(scene, by, who, under_water, &mut blow);
        }
    }
    blow
}

impl Shield {
    fn acts(
        &self,
        scene: &mut impl Scene,
        by: CharacterId,
        who: CharacterId,
        under_water: bool,
        blow: &mut i32,
    ) {
        let wet = self.in_water.as_ref().filter(|_| under_water);
        let how = wet.map(|wet| wet.how);
        let power = self.power(scene, by, who, how);
        let means = match self.does {
            Does::Hurts(spell) => Some(spell),
            Does::Poisons => {
                if scene.random().number(1, 10) == 4 {
                    // As strong as whoever is struck, and not as whoever has the shield.
                    let level = level_of(scene.world(), who);
                    scene.poisons(level, by, who);
                }
                Some(Skill::PoisonShield)
            }
            Does::TakesLife => Some(Skill::VampireShield),
            Does::TakesMana | Does::TakesMovement => None,
        };
        let world = scene.world();
        let is_god =
            (world.character(who)).is_some_and(|is| is_immortal(is, &scene.world().rank(who)));
        if let Some(means) = means {
            scene.wears(who, Means::Skill(means), power);
            if !is_god {
                *blow = blow.saturating_add(power);
            }
        }

        let said = wet.map_or(self.said, |wet| wet.said);
        let act = |text| Act::new(text, by).towards(who);
        scene.act(&act(said.other.into()), To::Other);
        scene.act(&act(said.room.into()), To::Room);
        let number = match self.does {
            Does::TakesMovement => None,
            // Of a shield of fire under water they read what the whole blow does.
            _ if how == Some(Water::Weakens) => Some(*blow),
            _ => Some(power),
        };
        let mine = match number {
            Some(number) => shown(scene, by, said.actor.into(), number),
            None => said.actor.into(),
        };
        scene.act(&act(mine), To::Actor);

        let most = scene.most(by);
        match self.does {
            Does::Hurts(_) | Does::Poisons => {}
            Does::TakesLife if power > 0 => {
                let text = "$CrA stream of power enters you through your shield of vampires.$CN";
                scene.act(&act(text.into()), To::Actor);
                scene.world_mut().heal(by, power / 2, most.hit_points);
            }
            Does::TakesLife => {}
            Does::TakesMana if !is_god => {
                let text = "$CwYour magical energies are replenished by your manashield.$CN";
                scene.act(&act(text.into()), To::Actor);
                let world = scene.world_mut();
                world.drain_mana(by, who, power, most.mana);
            }
            Does::TakesMovement if !is_god => {
                let text = "$CyYour movement is replenished by your moveshield.$CN";
                scene.act(&act(text.into()), To::Actor);
                let world = scene.world_mut();
                world.drain_movement(by, who, power, most.movement);
            }
            Does::TakesMana | Does::TakesMovement => {}
        }
    }

    /// How strong it is this time, after all that protects from it.
    fn power(
        &self,
        scene: &mut impl Scene,
        by: CharacterId,
        who: CharacterId,
        water: Option<Water>,
    ) -> i32 {
        let level = level_of(scene.world(), by);
        let sides = match self.does {
            Does::TakesMovement => 1,
            _ => 3,
        };
        let mut power = scene.random().dice(level.into(), sides);
        if water == Some(Water::Weakens) {
            power /= 2;
        }
        if let Some(flags) = scene.world().flags_of(who) {
            let wards = Wards {
                sanctuary: flags.affected.has(AffectFlags::SANCTUARY),
                tolerance: flags.more.has(MoreAffectFlags::TOLERANCE),
            };
            power = resisted(wards.soften_shield(power), self.harm, &flags.immunity);
        }
        match water {
            Some(Water::Thins) => power / 2,
            Some(Water::Doubles) => power * 2,
            Some(Water::Weakens) | None => power,
        }
    }
}

fn level_of(world: &World, who: CharacterId) -> u8 {
    (world.character(who)).map_or(0, |is| is.life().level())
}
