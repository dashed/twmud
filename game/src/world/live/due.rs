//! What happens when the timer of an effect goes off: `affect_event` in handler.c and `stun_event`
//! in skills.c.
//!
//! An effect that goes on has the same timer again, and nobody has to take one back when an effect
//! ends: it finds nothing then.

use super::{CharacterId, Lasting, Timer, World};
use crate::effects::lasting::{Caster, Due, Effect};
use crate::effects::texts::{self, NoText};
use crate::skills::Skill;
use crate::skills::shifter::{ARMS_ARE_GONE, IN_ARMS};

/// An effect is gone, with its last hour or round. [`texts::tell`] says so to whoever was under it, and to all others who read of it.
#[derive(Clone, Debug)]
pub struct Ended {
    /// If it was a stun, they fight on with whoever attacks them, if anybody does: `set_fighting`,
    /// even if they fight already. So they come out of hiding, too.
    pub effect: Effect,
    /// What they read first, of something that ended with it.
    pub first: Option<&'static str>,
    /// The line that they read, or that the log gets. None if another effect of the same spell
    /// follows it in the list, or after a stun.
    pub text: Option<Result<&'static str, NoText>>,
    /// Whom they followed, if it was a charm. They do so no longer, and all three sides read of
    /// that after the text.
    pub followed: Option<CharacterId>,
}

impl World {
    /// The effect and who cast it, if luck decides whether it ends with this hour or this round:
    /// [`Effect::asks`].
    pub fn luck_decides(&self, timer: &Lasting) -> Option<(&Effect, CharacterId)> {
        let (effect, caster) = self.effect_of(timer)?;
        let (who, caster) = caster?;
        effect.asks(Some(caster)).map(|_| (effect, who))
    }

    /// What a timer is for, and who cast it, if they are still there.
    fn effect_of(&self, timer: &Lasting) -> Option<(&Effect, Option<(CharacterId, Caster)>)> {
        let who = timer.who();
        let effect = self
            .character(who)?
            .causes()
            .effects()
            .get(timer.effect())?;
        let zone = |who| self.room(self.room_of(who)?).map(|room| room.zone);
        let caster = effect.caster.map(|caster| self.has_theirs(caster));
        let caster = caster.and_then(|caster| {
            let is_near = zone(caster).is_some() && zone(caster) == zone(who);
            let mana = self.character(caster)?.energy().mana();
            Some((caster, Caster { mana, is_near }))
        });
        Some((effect, caster))
    }

    /// The hour or the round of an effect is over. None if it goes on into another one, or has ended
    /// before, or if whom it was on is gone.
    ///
    /// `saves` is what luck said, and counts only if [it decides](World::luck_decides).
    pub fn effect_is_due(&mut self, timer: Lasting, saves: bool) -> Option<Ended> {
        let (who, id) = (timer.who(), timer.effect());
        let (effect, caster) = self.effect_of(&timer)?;
        let payer = caster.map(|(_, caster)| caster);
        let due = effect.due();
        let over = self.effects_mut(who)?.passes(id, payer, saves)?;
        if let Some((caster, _)) = caster {
            self.pay_mana(caster, over.paid);
        }
        if !over.ends {
            self.waits(due.pulses(), Timer::Effect(timer));
            return None;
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
        Some(Ended {
            effect,
            first,
            text,
            followed,
        })
    }
}
