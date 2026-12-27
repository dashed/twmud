//! What a monster seeks all over the world, from one of its turns to the next: `struct wraith_hunt` behind the
//! `act_ptr` of a wraith.

use super::{CharacterId, World};

/// The special work left for the next turn of a monster. In the
/// server all of it lives in the same act_ptr, one use at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Duty {
    #[default]
    Free,
    Ring(Search),
    Bakery(Delivery),
}

/// Which part of the rounds the delivery elf is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    New,
    Resting,
    Gathering,
    ToBaker,
    ToDump,
    ToGate,
    ToHome,
}

impl World {
    /// Each elf starts from scratch. No save carries its rounds.
    pub fn delivery_of(&self, who: CharacterId) -> Option<Delivery> {
        Some(match self.character(who)?.duty {
            Duty::Bakery(job) => job,
            _ => Delivery::New,
        })
    }

    pub(crate) fn next_delivery(&mut self, who: CharacterId, job: Delivery) {
        if let Some(who) = self.characters.get_mut(who) {
            who.duty = Duty::Bakery(job);
        }
    }
}

/// It seeks one of the things that have a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Search {
    /// The how manieth of those that it sees, from 1 on. Once one of the others is gone, or a new one there,
    /// it may be another thing.
    pub nth: i32,
    /// Whoever has it.
    pub asked: Asked,
}

/// So often it has asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Never,
    Once,
    Twice,
}

impl World {
    /// None if it seeks nothing.
    pub fn search_of(&self, who: CharacterId) -> Option<Search> {
        match self.character(who)?.duty {
            Duty::Ring(search) => Some(search),
            _ => None,
        }
    }

    /// It seeks this from now on, or nothing.
    pub fn searches(&mut self, who: CharacterId, search: Option<Search>) {
        if let Some(who) = self.characters.get_mut(who) {
            who.duty = search.map_or(Duty::Free, Duty::Ring);
        }
    }
}

impl World {
    /// Ringwraith in spec_mobs.c counts only once, and again on a miss.
    pub(crate) fn has_counted_rings(&self) -> bool {
        self.one_rings.is_some()
    }

    pub(crate) fn counts_rings(&mut self, visible: usize) {
        self.one_rings = Some(estimate(visible));
    }

    /// The estimate grows only when a wraith chooses a fresh number.
    pub(crate) fn seeks_one_ring(
        &mut self,
        who: CharacterId,
        random: &mut impl crate::random::Random,
    ) -> Option<Search> {
        if let Some(search) = self.search_of(who) {
            return Some(search);
        }
        let limit = self.one_rings?;
        self.one_rings = Some(limit.saturating_add(1));
        let search = Search {
            nth: random.number(1, limit),
            asked: Asked::Never,
        };
        self.searches(who, Some(search));
        Some(search)
    }
}

/// get_obj_vis_world with "999.one ring" updates the count only when
/// it fails to find a 999th match. The caller starts at one.
fn estimate(visible: usize) -> i32 {
    if visible >= 999 {
        1
    } else {
        visible as i32 + 1
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    fn one_beyond_the_visible_rings() {
        let n: usize = kani::any();
        let limit = estimate(n);
        assert!(limit >= 1 && limit <= 999);
        if n < 999 {
            assert!(limit as usize == n + 1);
        } else {
            assert!(limit == 1);
        }
        kani::cover!(n == 0 && limit == 1, "none at all");
        kani::cover!(n == 1 && limit == 2, "one ring and two choices");
        kani::cover!(limit == 999, "the last count");
        kani::cover!(n == 999 && limit == 1, "the 999th match leaves one");
    }
}
