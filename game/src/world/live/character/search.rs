//! What a monster remembers between turns. The wraith keeps its record
//! even when it has no ring in sight. No save carries this work.

use super::{CharacterId, World};
use crate::world::number::ItemNumber;

/// The special work left for the next turn of a monster. In the
/// server all of it lives in the same act_ptr, one use at a time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Duty {
    #[default]
    Free,
    Ring(Option<Search>),
    Bakery(Delivery),
    /// The kind requested by the teacher. None means an empty list.
    Lesson(Option<ItemNumber>),
    Orc(Box<super::lattimore::Memory>),
    Nudges(Nudge),
}

impl Duty {
    /// The number on the stat sheet. Once the wraith has a
    /// record it keeps the record even between searches.
    fn number(&self, keeper: bool, index: impl FnOnce(ItemNumber) -> Option<usize>) -> Option<i32> {
        match self {
            Self::Free => Some(i32::from(keeper)),
            Self::Ring(_) | Self::Orc(_) => None,
            Self::Bakery(job) => Some(*job as i32),
            Self::Nudges(part) => Some(*part as i32),
            Self::Lesson(None) => Some(-1),
            Self::Lesson(Some(item)) => i32::try_from(index(*item)?).ok(),
        }
    }
}

impl World {
    pub(crate) fn duty_number(&self, who: CharacterId, keeper: bool) -> Option<i32> {
        let duty = &self.character(who)?.duty;
        if let Duty::Free = duty
            && let Some(n) = self.gate_turns(who)
        {
            return Some(i32::from(n));
        }
        duty.number(keeper, |item| self.item_kinds().place(item))
    }
}

/// The two steps after he starts following somebody.
/// Until then his record is free and the sheet shows zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum Nudge {
    Following = 1,
    Leaving = 2,
}

impl World {
    pub(crate) fn nudging(&self, who: CharacterId) -> Option<Nudge> {
        match self.character(who)?.duty {
            Duty::Nudges(part) => Some(part),
            _ => None,
        }
    }
    pub(crate) fn nudges(&mut self, who: CharacterId, next: Option<Nudge>) {
        if let Some(is) = self.characters.get_mut(who) {
            is.duty = next.map_or(Duty::Free, Duty::Nudges);
        }
    }
}

/// Which part of the rounds the delivery elf is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Delivery {
    New = 0,
    Resting = 1,
    Gathering = 2,
    ToBaker = 3,
    ToDump = 4,
    ToGate = 5,
    ToHome = 6,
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
            Duty::Ring(search) => search,
            _ => None,
        }
    }

    /// It seeks this from now on, or nothing.
    pub fn searches(&mut self, who: CharacterId, search: Option<Search>) {
        if let Some(who) = self.characters.get_mut(who) {
            who.duty = Duty::Ring(search);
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
    #[kani::unwind(9)]
    fn old_numbers_and_no_addresses() {
        let keeper: bool = kani::any();
        let wanted = ItemNumber(kani::any());
        let rank: usize = kani::any();
        let index = |which| if which == wanted { Some(rank) } else { None };
        let shown = |duty: Duty| duty.number(keeper, index);
        assert!(shown(Duty::Free) == Some(if keeper { 1 } else { 0 }));
        let search = Search {
            nth: kani::any(),
            asked: Asked::Once,
        };
        assert!(shown(Duty::Ring(Some(search))).is_none());
        assert!(shown(Duty::Ring(None)).is_none());
        assert!(shown(Duty::Lesson(None)) == Some(-1));
        let answer = shown(Duty::Lesson(Some(wanted)));
        if rank <= i32::MAX as usize {
            assert!(answer == Some(rank as i32));
        } else {
            assert!(answer.is_none());
        }
        use Delivery::*;
        for (job, n) in [
            (New, 0),
            (Resting, 1),
            (Gathering, 2),
            (ToBaker, 3),
            (ToDump, 4),
            (ToGate, 5),
            (ToHome, 6),
        ] {
            assert!(shown(Duty::Bakery(job)) == Some(n));
        }
        kani::cover!(
            wanted.0 == 2231 && answer == Some(2),
            "a place in the table differs from the item number"
        );
        kani::cover!(answer == Some(0), "the first item");
        kani::cover!(answer.is_none(), "an index too large for the number");
    }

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
