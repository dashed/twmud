//! What happens when the timer of an effect goes off: `affect_event` in handler.c and `stun_event`
//! in skills.c.
//!
//! Whoever lets an effect begin or puts back its timer asks [`Heart`](crate::pulse::Heart) for one
//! after [`Due::pulses`], for the character and the [`EffectId`]. Nobody has to take a timer back
//! when an effect ends: it finds nothing then.

use super::{CharacterId, World};
use crate::effects::EffectId;
use crate::effects::lasting::{Caster, Due, Effect};
use crate::effects::texts::{self, NoText};
use crate::skills::Skill;
use crate::skills::shifter::{ARMS_ARE_GONE, IN_ARMS};

/// What became of an effect whose hour or round is over.
#[derive(Clone, Debug)]
pub enum Now {
    /// It goes on, and needs another timer.
    GoesOn(Due),
    Ended(Ended),
}

/// It is gone. [`texts::tell`] says so to whoever was under it, and to all others who read of it.
#[derive(Clone, Debug)]
pub struct Ended {
    /// If it was a stun, they fight on with whoever attacks them, if anybody does: `set_fighting`,
    /// even if they fight already. So they come out of hiding, too.
    pub effect: Effect,
    /// What they read first, of something that ended with it.
    pub(crate) first: Option<&'static str>,
    /// The line that they read, or that the log gets. None if another effect of the same spell
    /// follows it in the list, or after a stun.
    pub text: Option<Result<&'static str, NoText>>,
    /// Whom they followed, if it was a charm. They do so no longer, and all three sides read of
    /// that after the text.
    pub followed: Option<CharacterId>,
}

impl World {
    /// The hour or the round of an effect is over. None if it has ended before, or if whom it was
    /// on is gone.
    ///
    /// `saves` is asked at most once, and only if the effect [asks](Effect::asks).
    pub fn effect_is_due(
        &mut self,
        who: CharacterId,
        id: EffectId,
        saves: impl FnOnce(&World, &Effect) -> bool,
    ) -> Option<Now> {
        let effect = self.character(who)?.causes().effects().get(id)?;
        let zone = |who| self.room(self.room_of(who)?).map(|room| room.zone);
        let caster = effect.caster.map(|caster| self.has_theirs(caster));
        let caster = caster.and_then(|caster| {
            let is_near = zone(caster).is_some() && zone(caster) == zone(who);
            let mana = self.character(caster)?.energy().mana();
            Some((caster, Caster { mana, is_near }))
        });
        let payer = caster.map(|(_, caster)| caster);
        let saves = effect.asks(payer).is_some() && saves(self, effect);
        let due = effect.due();
        let over = self.effects_mut(who)?.passes(id, payer, saves)?;
        if let Some((caster, _)) = caster {
            self.pay_mana(caster, over.paid);
        }
        if !over.ends {
            return Some(Now::GoesOn(due));
        }
        let effect = over.effect;
        // `do_limb`, when there is no mana for it.
        let first =
            (effect.of == Skill::Limb.number() as i16 && effect.lasts.is_a_form()).then(|| {
                self.take_off(who, IN_ARMS);
                ARMS_ARE_GONE
            });
        let is_read = over.is_last_of_its_spell && due == Due::InAnHour && effect.of > 0;
        let text = is_read.then(|| texts::text(effect.of));
        let is_free = is_read && effect.charms();
        let followed = is_free.then(|| self.stop_following(who)).flatten();
        Some(Now::Ended(Ended {
            effect,
            first,
            text,
            followed,
        }))
    }
}
