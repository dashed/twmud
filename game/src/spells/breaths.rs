//! The breath of a dragon, and of whoever has learnt one of its powers.

use super::harm::{Brings, Seen, WATER_TINGLES, is_under_water, strike_around};
use super::working::{Magic, Source, Working, also, is_god, show};
use crate::commands::first_that_counts;
use crate::effects::race;
use crate::fight::{Breath, Means};
use crate::peace::Peace;
use crate::pulse::ROUND;
use crate::random::Random;
use crate::skills::Skill;
use crate::telling::{Act, Telling, To};
use crate::world::flags::{AffectFlags, MoreAffectFlags};
use crate::world::live::CharacterId;

#[cfg(kani)]
mod proofs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Weapon {
    breath: Breath,
    word: &'static str,
    flag: MoreAffectFlags,
    cost: i16,
}

/// From weakest to strongest, as in bweapons in act.offensive.c.
const WEAPONS: [Weapon; 5] = [
    Weapon {
        breath: Breath::PoisonGas,
        word: "poisongas",
        flag: MoreAffectFlags::POISONGAS_BREATH,
        cost: 10,
    },
    Weapon {
        breath: Breath::Frost,
        word: "frost",
        flag: MoreAffectFlags::FROST_BREATH,
        cost: 20,
    },
    Weapon {
        breath: Breath::Lightning,
        word: "lightning",
        flag: MoreAffectFlags::LIGHTNING_BREATH,
        cost: 30,
    },
    Weapon {
        breath: Breath::Acid,
        word: "acid",
        flag: MoreAffectFlags::ACID_BREATH,
        cost: 40,
    },
    Weapon {
        breath: Breath::Fire,
        word: "fire",
        flag: MoreAffectFlags::FIRE_BREATH,
        cost: 50,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cannot {
    NoBreath,
    Charmed,
    NoSuchWord,
    Unknown(&'static str),
}

/// A dragon uses its level. Others must have the power they name. A weaker one can take
/// its place for lack of mana, even if they have only the stronger one. With less than ten
/// they only cough.
fn choice(
    dragon: bool,
    level: u8,
    flags: MoreAffectFlags,
    charmed: bool,
    word: &[u8],
    mana: i16,
) -> Result<Option<Weapon>, Cannot> {
    if !dragon && !WEAPONS.iter().any(|one| flags.has(one.flag)) {
        return Err(Cannot::NoBreath);
    }
    if charmed {
        return Err(Cannot::Charmed);
    }
    let highest = if dragon {
        usize::from(level / 10).min(WEAPONS.len() - 1)
    } else {
        let Some(at) = WEAPONS.iter().position(|one| one.word.as_bytes() == word) else {
            return Err(Cannot::NoSuchWord);
        };
        if !flags.has(WEAPONS[at].flag) {
            return Err(Cannot::Unknown(WEAPONS[at].word));
        }
        at
    };
    Ok(WEAPONS[..=highest]
        .iter()
        .rev()
        .copied()
        .find(|one| mana >= one.cost))
}

/// do_breath in act.offensive.c. The monster procedure calls this with an empty word.
pub(crate) fn breathe(stage: &mut impl Magic, who: CharacterId, argument: &[u8]) {
    if stage.is_peaceful_around(who) {
        return stage.tell(who, "That wouldn't be nice at all.\n\r");
    }
    let world = stage.world();
    let Some(is) = world.character(who) else {
        return;
    };
    let flags = world.flags_of(who).unwrap_or_default();
    let (word, _) = first_that_counts(argument);
    let weapon = match choice(
        is.traits().race == race::DRAGON,
        world.level_of(who),
        flags.more,
        flags.affected.has(AffectFlags::CHARM),
        &word,
        is.energy().mana(),
    ) {
        Err(Cannot::NoBreath) => {
            return stage.tell(
                who,
                "You aren't a dragon. Try not brushing for a while if you want killer breath.\n\r",
            );
        }
        Err(Cannot::Charmed) => return stage.tell(who, "You are too indecisive to do it.\n\r"),
        Err(Cannot::NoSuchWord) => {
            return stage.tell(
                who,
                "You must specify either: poisongas, frost, lightning, acid, fire\r\n",
            );
        }
        Err(Cannot::Unknown(name)) => {
            let text = format!("You cannot use {name} breathweapons you do not understand\r\n");
            return stage.tell(who, &text);
        }
        Ok(weapon) => weapon,
    };
    both(
        stage,
        who,
        "You rear back and inhale...",
        "$n rears back and inhales...",
    );
    if let Some(weapon) = weapon {
        flee_before(stage, who);
        if stage.world().character(who).is_none() {
            return;
        }
        both(stage, who, "You breath...", "$n breathes...");
        harm(stage, who, weapon.breath);
        stage.world_mut().pay_mana(who, weapon.cost.into());
    } else {
        both(
            stage,
            who,
            "You breath... cough and sputter...",
            "$n breathes... coughs and sputters...",
        );
    }
    stage.world_mut().holds_back(who, 2 * ROUND);
}

fn both(stage: &mut impl Magic, who: CharacterId, own: &'static str, others: &'static str) {
    stage.act(&Act::new(own, who).hidden(), To::Actor);
    show(stage, others, who, true);
}

/// People in spec_breath.c keeps the order at the start. Somebody who has left in the
/// meantime misses their turn, and whoever has just come has none.
fn flee_before(stage: &mut impl Magic, who: CharacterId) {
    let Some(room) = stage.world().room_of(who) else {
        return;
    };
    let there: Vec<_> = stage.world().people(room).collect();
    for other in there {
        if other != who
            && stage.world().room_of(other) == Some(room)
            && !is_god(stage, other)
            && stage.world().is_awake(other)
        {
            let _ = stage.flees(other);
        }
    }
}

/// breath_damage and the five spells in magic.c. The gas is the ordinary poison gas
/// spell, including the number that a monster program hears.
fn harm(stage: &mut impl Magic, caster: CharacterId, breath: Breath) {
    stage.file_log(crate::actions::Action::Breathed(caster, breath));
    let level = stage.world().level_of(caster);
    let seen = match breath {
        Breath::PoisonGas => {
            // spell_poison_gas_breath calls spell_poison_gas itself, without a second do_spell.
            let gas = Working {
                spell: Skill::PoisonGas,
                level,
                source: Source::Spell,
                caster,
                on: None,
            };
            also(stage, gas, gas.spell, caster);
            return;
        }
        Breath::Frost => Seen {
            here: "$CCNumbing $CBfrost $CCblasts $CBeveryone $CCand $CBeverything!$CN",
            near: "You feel a blast of cold air as the temperature drops dramatically!",
        },
        Breath::Lightning if is_under_water(stage, caster) => WATER_TINGLES,
        Breath::Lightning => Seen {
            here: "$CWBlinding $CCbursts $CWof $CCelectricity $CWhit $CCeveryone $CWand $CCeverything!$CN",
            near: "You hear the loud crackle of intense electricity nearby!",
        },
        Breath::Acid => Seen {
            here: "$CGScorching $CCacid $CGburns $CCeveryone $CGand $CCeverything!$CN",
            near: "You are nearly overwhelmed by the pungent stench of acid nearby!",
        },
        Breath::Fire if is_under_water(stage, caster) => Seen {
            here: "The water begins to boil from the heat scorching everyone and everything!",
            near: "You feel the water temperature rise dramatically!",
        },
        Breath::Fire => Seen {
            here: "$CRSearing $CYflames $CRscorch $CYeveryone $CRand $CYeverything!$CN",
            near: "You feel a blast of hot air as the temperature rises dramatically!",
        },
    };
    let mut points = stage.random().dice(level.into(), level.into());
    if stage
        .world()
        .character(caster)
        .is_some_and(|one| one.is_player())
    {
        points /= 2;
    }
    strike_around(
        stage,
        caster,
        level,
        Means::Breath(breath),
        points,
        seen,
        Brings::Nothing,
    );
}
