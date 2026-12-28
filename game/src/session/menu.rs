//! READ_FIRST gives a connection its own spell list. A fresh read, entry or
//! departure drops it. None of this changes a save or a body in the world.

use std::sync::{Arc, Weak};

use super::{Sent, Sessions, Stage};
use crate::effects::lasting::Effect;
use crate::effects::texts::{NoText, text};
use crate::effects::{EffectId, Effects};
use crate::world::live::{Timer, World};

#[derive(Clone, Debug)]
struct SpellList {
    read: Arc<()>,
    spells: Effects,
}

/// The menu knows which read this is, even among connections with the same name.
#[derive(Clone, Debug, Default)]
pub struct MenuEffects(Option<Box<SpellList>>);

impl PartialEq for MenuEffects {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(&a.read, &b.read),
            (None, None) => true,
            _ => false,
        }
    }
}

impl Eq for MenuEffects {}

impl MenuEffects {
    pub(crate) fn begin(world: &mut World, spells: Effects) -> Self {
        if spells.list().is_empty() {
            return Self::default();
        }
        let read = Arc::new(());
        for &(which, spell) in spells.list().iter().rev() {
            let timer = MenuTimer {
                read: Arc::downgrade(&read),
                which,
                spell,
            };
            world.waits(spell.due().pulses(), Timer::Menu(timer));
        }
        Self(Some(Box::new(SpellList { read, spells })))
    }
}

/// Its label for the gods, and which read it belongs to. Only the menu has the clock.
#[derive(Debug)]
pub struct MenuTimer {
    read: Weak<()>,
    which: EffectId,
    spell: Effect,
}

impl PartialEq for MenuTimer {
    fn eq(&self, other: &Self) -> bool {
        self.read.ptr_eq(&other.read) && self.which == other.which
    }
}

impl Eq for MenuTimer {}

impl MenuTimer {
    pub(crate) fn label(&self) -> Option<&Effect> {
        self.read.upgrade().map(|_| &self.spell)
    }
}

impl Stage {
    fn waiting(&mut self) -> Option<&mut SpellList> {
        let menu = match self {
            Stage::Password { account, .. } | Stage::TakeOver(Some(account)) => &mut account.menu,
            Stage::News(player)
            | Stage::Menu(player)
            | Stage::Describing(player, ..)
            | Stage::ChangePassword(player)
            | Stage::RetypeChange(player, _)
            | Stage::Deleting(player)
            | Stage::City(player) => player.menu_effects(),
            Stage::Refused(_, super::Refusal::AfterNews(menu)) => menu,
            _ => return None,
        };
        menu.0.as_deref_mut()
    }
}

impl Sessions {
    /// An hour has passed on this read. Only its connection hears of the end.
    pub fn menu_hour(
        &mut self,
        world: &mut World,
        timer: MenuTimer,
    ) -> Option<Result<Sent, NoText>> {
        let read = timer.read.upgrade()?;
        let (to, list) = self.all.iter_mut().find_map(|(&to, session)| {
            let waiting = session.stage.waiting()?;
            Arc::ptr_eq(&read, &waiting.read).then_some((to, &mut waiting.spells))
        })?;
        match hour(list, timer.which)? {
            Next::Hour(pulses) => {
                world.waits(pulses, Timer::Menu(timer));
                None
            }
            Next::Tell(of) => Some(text(of).map(|line| Sent::text(to, [line, "\n\r"].concat()))),
        }
    }
}

#[derive(PartialEq, Eq)]
enum Next {
    Hour(i32),
    Tell(i16),
}

fn hour(list: &mut Effects, which: EffectId) -> Option<Next> {
    let over = list.passes(which, None, false)?;
    if !over.ends {
        return Some(Next::Hour(over.effect.due().pulses()));
    }
    (over.is_last_of_its_spell && over.effect.of > 0).then_some(Next::Tell(over.effect.of))
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::effects::change::Change;
    use crate::effects::lasting::Lasts;

    #[kani::proof]
    #[kani::unwind(3)]
    fn only_a_remaining_hour_waits_at_the_menu() {
        let left: i16 = kani::any();
        let flags: i32 = kani::any();
        let spell = Effect {
            of: 3,
            left,
            change: Change {
                on: 20,
                by: 3,
                flags: i64::from(flags),
            },
            lasts: Lasts::Hours,
            caster: None,
            bonus: 0,
        };
        let older: bool = kani::any();
        let same: bool = kani::any();
        let previous = older.then_some(Effect {
            of: if same { 3 } else { 1 },
            ..spell
        });
        let (mut list, which) = Effects::for_menu_proof(spell, previous);
        let got = hour(&mut list, which);
        let next = left.wrapping_sub(1);
        let charm = flags & 0x0040_0000 != 0;
        let stays = if charm { next > 0 } else { next >= 0 };
        kani::cover!(older && same && left == 1 && charm);
        kani::cover!(older && !same && !stays);
        kani::cover!(!older && !stays);
        kani::cover!(left == 1 && !charm);
        kani::cover!(left == i16::MIN);
        if stays {
            assert!(got == Some(Next::Hour(-1)));
            assert!(list.get(which).is_some_and(|effect| effect.left == next));
        } else {
            assert!(list.get(which).is_none());
            assert!(got == (!(older && same)).then_some(Next::Tell(3)));
        }
        assert!(list.list().len() == usize::from(older) + usize::from(stays));
    }
}
