//! What makes somebody what they are like: their own numbers and flags, what they are under, and
//! what they wear. What counts in play is worked out from these each time, so it is always what
//! they say. Only here is anything of that written.

use super::super::{CharacterId, ItemId, Place, World};
use crate::effects::change::{Change, Flags};
use crate::effects::cuts::Dispelled;
use crate::effects::lasting::{Effect, Joining};
use crate::effects::numbers::Numbers;
use crate::effects::worn::worn;
use crate::effects::{Besides, EffectId, Effects};
use crate::slot::Slot;

/// What somebody has of their own, and what they are under. What they wear is in the
/// [`World`](super::World).
///
/// Nobody else can write their own numbers, or what they are under but through [`EffectsMut`]:
///
/// ```compile_fail,E0616
/// use game::{effects::numbers::Numbers, world::live::Causes};
/// fn grow(causes: &mut Causes, own: Numbers) {
///     causes.own = own;
/// }
/// ```
/// ```compile_fail,E0596
/// use game::{effects::EffectId, world::live::Causes};
/// fn end(causes: &mut Causes, id: EffectId) {
///     causes.effects().end(id);
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Causes {
    own: Numbers,
    own_flags: Flags,
    effects: Effects,
}

impl Causes {
    /// `own_flags` are those that the race of a player gives, or the record of a monster.
    pub fn new(own: Numbers, own_flags: Flags, effects: Effects) -> Causes {
        Causes {
            own,
            own_flags,
            effects,
        }
    }

    /// Their own numbers, without anything that lasts for a while only.
    pub fn own(&self) -> &Numbers {
        &self.own
    }

    /// What the race of a player gives, or the record of a monster.
    pub fn own_flags(&self) -> Flags {
        self.own_flags
    }

    pub fn effects(&self) -> &Effects {
        &self.effects
    }
}

/// Changes what somebody is under.
#[derive(Debug)]
pub struct EffectsMut<'a> {
    causes: &'a mut Causes,
    worn: Vec<Change>,
}

impl World {
    /// All that the worn items change, each where it is worn.
    pub fn worn_changes(&self, character: CharacterId) -> Vec<Change> {
        let items = Slot::ALL.into_iter().filter_map(|slot| {
            let item = self.item(self.worn(character, slot)?)?;
            Some(worn(item, slot.number()))
        });
        items.flatten().collect()
    }

    /// The flags that somebody has now. None if they are gone.
    pub fn flags_of(&self, character: CharacterId) -> Option<Flags> {
        let causes = self.character(character)?.causes();
        let worn = self.worn_changes(character);
        Some(causes.effects.flags(Besides {
            own: causes.own_flags,
            worn: &worn,
        }))
    }

    /// The numbers that count for somebody now. None if they are gone.
    pub fn numbers_of(&self, character: CharacterId) -> Option<Numbers> {
        let causes = self.character(character)?.causes();
        let changes = causes.effects.changes();
        Some(
            causes
                .own
                .changed(changes.chain(self.worn_changes(character))),
        )
    }

    /// To change what somebody is under. None if they are gone.
    pub fn effects_mut(&mut self, character: CharacterId) -> Option<EffectsMut<'_>> {
        let worn = self.worn_changes(character);
        let causes = &mut self.characters.get_mut(character)?.causes;
        Some(EffectsMut { causes, worn })
    }

    /// An item is put on: whoever wears it has the flags that it gives.
    pub(in super::super) fn gives_flags(&mut self, item: ItemId, place: Place) {
        let Place::Worn(who, slot) = place else {
            return;
        };
        if let (Some(item), Some(who)) = (self.things.get(item), self.characters.get_mut(who)) {
            who.causes.effects.put_on(worn(item, slot.number()));
        }
    }

    /// They follow somebody now, but are not in that one's group, nor in one of their own, until
    /// they are taken into it: `add_follower` in spell_parser.c.
    pub(in super::super) fn leaves_group(&mut self, character: CharacterId) {
        if let Some(character) = self.characters.get_mut(character) {
            character.causes.effects.leave_group();
        }
    }

    /// They follow nobody any more, so nobody has charmed them.
    pub(in super::super) fn free(&mut self, character: CharacterId) {
        if let Some(character) = self.characters.get_mut(character) {
            character.causes.effects.free();
        }
    }
}

impl EffectsMut<'_> {
    pub fn begin(&mut self, effect: Effect) -> EffectId {
        self.causes.effects.begin(effect)
    }

    pub fn join(&mut self, effect: Effect, joining: Joining) -> EffectId {
        self.causes.effects.join(effect, joining)
    }

    pub fn end(&mut self, id: EffectId) -> bool {
        self.causes.effects.end(id)
    }

    pub fn end_all_of(&mut self, of: i16) {
        self.causes.effects.end_all_of(of);
    }

    pub fn end_all(&mut self) {
        self.causes.effects.end_all();
    }

    pub(in super::super) fn passed(&mut self, id: EffectId, now: Effect) {
        self.causes.effects.passed(id, now);
    }

    pub fn slap(&mut self) {
        self.causes.effects.slap();
    }

    pub fn set(&mut self, flags: Flags) {
        self.causes.effects.set(flags);
    }

    pub fn clear(&mut self, flags: Flags) {
        self.causes.effects.clear(flags);
    }

    /// They were saved.
    pub fn saved(&mut self) {
        self.causes.effects.saved(&self.worn);
    }

    pub fn appear(&mut self) {
        self.causes.effects.appear();
    }

    pub fn show_themselves(&mut self) -> Vec<&'static str> {
        self.with(Effects::show_themselves)
    }

    pub fn wake_up(&mut self) {
        self.with(Effects::wake_up);
    }

    pub fn calm_down(&mut self) -> bool {
        self.with(Effects::calm_down)
    }

    pub fn reveal(&mut self) -> bool {
        self.with(Effects::reveal)
    }

    pub fn dispel(&mut self, resists: impl FnMut(&Effects) -> bool) -> Dispelled {
        self.with(|effects, besides| effects.dispel(besides, resists))
    }

    fn with<T>(&mut self, change: impl FnOnce(&mut Effects, Besides) -> T) -> T {
        let besides = Besides {
            own: self.causes.own_flags,
            worn: &self.worn,
        };
        change(&mut self.causes.effects, besides)
    }
}
