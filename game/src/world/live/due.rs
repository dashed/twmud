//! What happens when the timer of an effect goes off: `affect_event` in handler.c and `stun_event`
//! in skills.c.
//!
//! Whoever lets an effect begin or puts back its timer asks [`Heart`](crate::pulse::Heart) for one
//! after [`Due::pulses`], for the character and the [`EffectId`]. Nobody has to take a timer back
//! when an effect ends: it finds nothing then.

use std::borrow::Cow;

use super::{CharacterId, World};
use crate::effects::lasting::{Caster, Due, Effect, Passed};
use crate::effects::{EffectId, texts};

/// What became of an effect whose hour or round is over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Now {
    /// It goes on, and needs another timer.
    GoesOn(Due),
    Ended(Ended),
}

/// It is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    /// If it was a stun, they fight on with whoever attacks them, if anybody does: `set_fighting`,
    /// even if they fight already. So they come out of hiding, too.
    pub effect: Effect,
    /// The line that they read. None if another effect of the same spell follows it in the list, or
    /// after a stun.
    pub text: Option<Cow<'static, str>>,
    /// Whom they followed, if it was a charm. They do so no longer, and all three sides read of
    /// that after the text.
    pub followed: Option<CharacterId>,
}

impl World {
    /// The hour or the round of an effect is over. None if it has ended before, or if whom it was
    /// on is gone.
    ///
    /// `saves` is asked at most once: whether they shake off a charm that would end otherwise, or
    /// come round from a stun before its time, with the effect as it is then.
    pub fn effect_is_due(
        &mut self,
        who: CharacterId,
        id: EffectId,
        saves: impl FnOnce(&World, &Effect) -> bool,
    ) -> Option<Now> {
        let mut effect = *self.character(who)?.causes().effects().get(id)?;
        let zone = |who| self.room(self.room_of(who)?).map(|room| room.zone);
        let caster = effect.caster.and_then(|caster| {
            let is_near = zone(caster).is_some() && zone(caster) == zone(who);
            let mana = self.character(caster)?.energy().mana();
            Some((caster, Caster { mana, is_near }))
        });
        let asked = effect;
        let saves = |bonus| saves(self, &Effect { bonus, ..asked });
        let due = effect.due();
        let Passed { paid, ends } = match due {
            Due::InAnHour => effect.hour(caster.map(|(_, caster)| caster), saves),
            Due::InARound => effect.round(caster.map(|(_, caster)| caster), saves),
        };
        if let Some((caster, _)) = caster {
            self.pay_mana(caster, paid);
        }
        if !ends {
            self.effects_mut(who)?.passed(id, effect);
            return Some(Now::GoesOn(due));
        }
        let effects = self.character(who)?.causes().effects();
        let is_last = effects.is_last_of_its_spell(id);
        self.effects_mut(who)?.end(id);
        let is_read = is_last && due == Due::InAnHour && effect.of > 0;
        let text = if is_read {
            texts::text(effect.of)
        } else {
            None
        };
        let is_free = is_read && effect.charms();
        let followed = is_free.then(|| self.stop_following(who)).flatten();
        Some(Now::Ended(Ended {
            effect,
            text,
            followed,
        }))
    }
}
