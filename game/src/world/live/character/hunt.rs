//! Who follows a trail, and for how much longer: `hunt_info` and `persist`.
//!
//! A hunt ends when they are there, when they lose the trail or their patience, and when the one
//! whom they hunt is no more. Each turn takes some of their patience, so each hunt has an end.

use super::super::super::number::Direction;
use super::super::trail::{Goal, Quarry, Range, Trail};
use super::{CharacterId, World};

/// The trail that somebody follows. Only the functions of the [`World`] below begin, follow and end
/// it:
///
/// ```compile_fail,E0616
/// use game::world::live::Hunt;
/// fn go_on_for_ever(hunt: &mut Hunt) {
///     hunt.patience = i16::MAX;
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunt {
    trail: Trail,
    /// So many turns are left.
    patience: i16,
}

/// What whoever hunts sees of the trail. But for the last of these, they hunt no more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "nobody goes anywhere by it"]
pub enum Trace {
    /// They are there already.
    Found,
    Lost,
    /// The trail goes on this way, to there.
    Leads(Direction, Goal),
}

impl Hunt {
    pub fn trail(&self) -> &Trail {
        &self.trail
    }

    pub fn patience(&self) -> i16 {
        self.patience
    }

    fn goes_on(self) -> Option<Hunt> {
        (self.patience > 0).then(|| Hunt {
            patience: self.patience - 1,
            ..self
        })
    }
}

impl World {
    /// None if they do not hunt, or are gone.
    pub fn hunt_of(&self, who: CharacterId) -> Option<&Hunt> {
        self.character(who)?.hunt.as_ref()
    }

    /// They follow a trail from where they are, for so many turns, in the place of any other. False, and
    /// they hunt nobody, if there is none, or if they are there already.
    pub fn begins_to_hunt(
        &mut self,
        who: CharacterId,
        quarry: Quarry,
        range: Range,
        patience: i16,
    ) -> bool {
        let here = self.room_of(who);
        let trail = here.and_then(|here| Trail::find(self, here, quarry, range));
        let Some(is) = self.characters.get_mut(who) else {
            return false;
        };
        is.hunt = trail.map(|trail| Hunt { trail, patience });
        is.hunt.is_some()
    }

    /// Whoever hunts goes on for so many turns from now on.
    pub fn is_patient(&mut self, who: CharacterId, patience: i16) {
        let hunt = self
            .characters
            .get_mut(who)
            .and_then(|who| who.hunt.as_mut());
        if let Some(hunt) = hunt {
            hunt.patience = patience;
        }
    }

    pub fn stops_hunting(&mut self, who: CharacterId) {
        if let Some(who) = self.characters.get_mut(who) {
            who.hunt = None;
        }
    }

    /// Whoever hunts them gives up.
    pub(super) fn is_hunted_no_more(&mut self, whom: CharacterId) {
        self.for_everybody(|who| who.hunts_no_more(whom));
    }

    /// A turn of theirs begins, which takes some of their patience. False if they do not hunt, or if none
    /// was left: then they hunt no more.
    #[must_use = "whoever hunts no more goes nowhere"]
    pub fn hunts_on(&mut self, who: CharacterId) -> bool {
        let Some(is) = self.characters.get_mut(who) else {
            return false;
        };
        is.hunt = is.hunt.take().and_then(Hunt::goes_on);
        is.hunt.is_some()
    }

    /// They look where the trail goes on from where they are: `track`. None if they do not hunt.
    pub fn looks_for_the_trail(&mut self, who: CharacterId) -> Option<Trace> {
        let here = self.room_of(who);
        let mut hunt = self.characters.get_mut(who)?.hunt.take()?;
        let goal = hunt.trail.goal();
        let Some(here) = here else {
            return Some(Trace::Lost);
        };
        if goal.is_in(self, here) {
            return Some(Trace::Found);
        }
        let Some(go) = hunt.trail.next(self, here) else {
            return Some(Trace::Lost);
        };
        self.characters.get_mut(who)?.hunt = Some(hunt);
        Some(Trace::Leads(go, goal))
    }
}

impl super::Character {
    /// Whoever leaves the world leaves no trail.
    pub(super) fn hunts_no_more(&mut self, whom: CharacterId) {
        let is_them = |hunt: &Hunt| hunt.trail.goal().quarry == Quarry::Somebody(whom);
        if self.hunt.as_ref().is_some_and(is_them) {
            self.hunt = None;
        }
    }
}
