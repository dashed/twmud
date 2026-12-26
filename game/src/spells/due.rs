//! The hour or the round of an effect is over: what luck decides, what is read, and who fights on.

use super::saving::Saving;
use super::working::saves;
use crate::effects::lasting::Due;
use crate::effects::texts;
use crate::fight;
use crate::skills::Skill;
use crate::telling::Stage;
use crate::world::flags::Immunities;
use crate::world::live::{CharacterId, Lasting};

/// The timer of an effect goes off: `affect_event` in handler.c and `stun_event` in skills.c.
pub fn goes_off(stage: &mut impl Stage, timer: Lasting) {
    let who = timer.who();
    let saves = is_let_go(stage, who, &timer);
    let Some(ended) = stage.world_mut().effect_is_due(timer, saves) else {
        return;
    };
    texts::tell(stage, who, &ended);
    if ended.effect.due() == Due::InARound
        && let Some(attacker) = fight::attacker(stage.world(), who)
    {
        fight::begin(stage, who, attacker);
    }
}

/// Whoever is stunned may come round before its time. Whoever is charmed may stay so when its time is
/// over, and it is a little easier for them each hour.
fn is_let_go(stage: &mut impl Stage, who: CharacterId, timer: &Lasting) -> bool {
    let Some((effect, caster)) = stage.world().luck_decides(timer) else {
        return false;
    };
    let (due, bonus, of) = (effect.due(), effect.bonus, effect.of);
    match due {
        Due::InARound => saves(stage, who, Saving::Paralysis, bonus),
        Due::InAnHour => {
            let Some(spell) = Skill::from_number(of.into()) else {
                return true;
            };
            let escape = (stage.world()).escape(who, caster, spell, bonus, Immunities::CHARM);
            escape.comes(stage.random())
        }
    }
}
