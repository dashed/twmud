//! Three of their own kind: the blow that gods deal the undead, a gust of wind, and a web.

use super::harm::{Near, as_felt, begin, how_near, throw_down};
use super::saving::Saving;
use super::working::{
    Fate, Magic, Source, Working, is_god, is_undead, level_of, reads, saves, show, turns_on,
};
use crate::effects::change::Change;
use crate::effects::lasting::{Effect, Form, Lasts};
use crate::fight::Means;
use crate::pulse::ROUND;
use crate::random::Random;
use crate::recovery::body;
use crate::skills::{Ability, Contest, Skill};
use crate::telling::{Act, Line, Telling, To};
use crate::world::flags::Immunities;
use crate::world::live::CharacterId;

/// `APPLY_MOVE` in structs.h.
const MOVEMENT: i8 = 14;

/// `spell_turn`. Everybody turns on the caster for it, and only the undead are hurt: the more, the
/// further the two are apart in how good they are.
pub(super) fn turn(stage: &mut impl Magic, working: &Working, target: CharacterId) {
    let caster = working.caster;
    turns_on(stage, target, caster);
    let world = stage.world();
    let traits = |who| world.character(who).map(|who| who.traits());
    let (Some(own), Some(theirs)) = (traits(caster), traits(target)) else {
        return;
    };
    if !is_undead(world, target) {
        return;
    }
    let (own, theirs) = (own.alignment, theirs.alignment);
    let sides = match (own.cmp(&theirs), theirs) {
        (std::cmp::Ordering::Greater, ..-350) => Some((own - theirs) / 50),
        (std::cmp::Ordering::Greater, -350..350) => Some((own - theirs) / 100),
        (std::cmp::Ordering::Greater, 350..) => Some((own - theirs) / 200),
        (std::cmp::Ordering::Less, -350..350) => Some((theirs - own) / 100),
        (_, 350..) if own <= -350 => Some((theirs - own) / 50),
        _ => None,
    };
    let points = match sides {
        Some(sides) => stage.random().dice(2, sides),
        None => level_of(stage.world(), caster).into(),
    };
    if saves(stage, target, Saving::Petrification, 0) {
        let act = Act::new("$n tries to turn $N!", caster).towards(target);
        stage.act(&act.hidden(), To::Room);
        reads(stage, target, "The gods smile down on you today");
    } else {
        let fate = stage.hurt(caster, target, points, Means::Skill(Skill::Turn));
        if fate == Fate::Lives {
            let own = Act::new("$n is hit with a bolt from your deity!", target);
            stage.act(&own.hidden(), To::Actor);
        }
        show(
            stage,
            "$Cg$n calls upon the gods, and they answer!",
            caster,
            true,
        );
        // The server means to tell them that the hand of a god strikes them, and names nobody who
        // could read it.
    }
    stage.world_mut().holds_back(caster, 2 * ROUND);
}

/// `spell_gust`. A strong one also throws down whoever is around.
pub(super) fn gust(stage: &mut impl Magic, working: &Working, target: CharacterId) {
    let &Working { level, caster, .. } = working;
    let sides = 20.0 * f64::from(f32::from(level) / 125.0) + 1.0;
    let points = stage.random().dice(level.into(), sides as i32);
    let contest = Contest {
        between_equals: 50,
        counts: &[Ability::Dexterity, Ability::Strength],
        armor: false,
        against: Immunities(0),
    };
    let world = stage.world();
    let Some(one) = world.contender(caster) else {
        return;
    };
    let chance = contest.chance(0, &one, world.contender(target).as_ref());
    if chance.comes(stage.random()) {
        let _: Fate = stage.hurt(caster, target, points, Means::Skill(Skill::Gust));
    }
    if level < 50 {
        return;
    }
    let all: Vec<_> = stage.world().characters().map(|(who, _)| who).collect();
    for who in all {
        match how_near(stage.world(), caster, who) {
            Some(Near::Here) => {
                // Nobody is out of their own group.
                if stage.world().are_grouped(caster, who) {
                    continue;
                }
                if is_god(stage, who) {
                    reads(stage, who, "Some puny mortal tries to hurt you.\n\r");
                } else if stage.world().may_attack(caster, who).is_ok() {
                    throw_down(stage, who);
                }
            }
            Some(Near::InTheZone) => {
                stage.tell(who, Line::Colored(b"You feel a gust of wind nearby.\n\r"));
            }
            None => (),
        }
    }
}

/// `spell_web`. As long as it lasts, the most movement that the target can have is higher by the
/// level, and for a monster by twice as much. It takes that much at once, but not from whoever has
/// more than they could have before. The help says that it lowers their movement: see "A web gives
/// movement" in compat/README.md.
pub(super) fn web(stage: &mut impl Magic, working: &Working, target: CharacterId) {
    let &Working {
        level,
        caster,
        source,
        spell,
        ..
    } = working;
    turns_on(stage, target, caster);
    if saves(stage, target, Saving::Paralysis, 2) {
        reads(stage, target, "You avoid some sticky webbing!\n\r");
        let text = "$n avoids getting encased in a sticky webbing!\n\r";
        return show(stage, text, target, true);
    }
    let by = as_felt(stage.world(), target, level.into(), Immunities::HOLD);
    let is_cast = source == Source::Spell;
    let effect = Effect {
        of: spell.number() as i16,
        left: if is_cast { 0 } else { level.into() },
        change: Change {
            on: MOVEMENT,
            by: by.into(),
            flags: 0,
        },
        lasts: match is_cast {
            true => Lasts::Mana {
                cost: 1,
                form: Form::Unchanged,
            },
            false => Lasts::Hours,
        },
        bonus: 0,
        caster: is_cast.then_some(caster),
    };
    begin(stage, target, effect, None);
    let now = stage.world().character(target).map(|one| one.energy());
    let now = now.map_or(0, |energy| i32::from(energy.movement()));
    let most = body(stage, target, stage.now()).map_or(0, |body| body.most_movement());
    let world = stage.world_mut();
    if now + by > most.into() {
        world.movement_comes_back(target, by.unsigned_abs(), most);
    } else {
        world.pay_movement(target, by);
    }
    reads(stage, target, "You are encased in a sticky webbing!\n\r");
    show(stage, "$n is encased in a sticky webbing!", target, true);
}
