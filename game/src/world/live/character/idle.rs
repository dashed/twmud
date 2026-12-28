//! The two advances in `check_idling` in comm.c. The messages, save and move
//! come between them. The waiting body has its own clock even in the store.

use super::{CharacterId, World};

#[derive(Debug, Default)]
pub(super) struct Hours(i32);

impl Hours {
    fn clear(&mut self) {
        self.0 = 0;
    }

    fn begins(&mut self, stored: bool) -> bool {
        self.0 = self.0.wrapping_add(1);
        self.0 > 8 && !stored
    }

    fn ends(&mut self) -> bool {
        self.0 = self.0.wrapping_add(1);
        self.0 > 27
    }
}

impl World {
    /// The number seen in `who` and `stat`.
    pub fn hours_idle(&self, who: CharacterId) -> i32 {
        self.character(who).map_or(0, |is| is.idle.0)
    }

    /// Only `@set timer` supplies a number. It may be negative.
    pub(crate) fn is_idle_for(&mut self, who: CharacterId, hours: i32) {
        if let Some(is) = self.characters.get_mut(who) {
            is.idle = Hours(hours);
        }
    }

    pub(crate) fn clear_idle(&mut self, who: CharacterId) {
        if let Some(is) = self.characters.get_mut(who) {
            is.idle.clear();
        }
    }

    /// Whether to go away. Count the hour even if they must stay put.
    pub(crate) fn starts_idle_hour(&mut self, who: CharacterId, stored: bool) -> bool {
        self.characters
            .get_mut(who)
            .is_some_and(|is| is.idle.begins(stored))
    }

    /// Whether they have waited long enough to learn.
    pub(crate) fn finishes_idle_hour(&mut self, who: CharacterId) -> bool {
        self.characters
            .get_mut(who)
            .is_some_and(|is| is.idle.ends())
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// One hour from any signed value. The room and the old number
    /// cannot carry a partial wait across a reset.
    #[kani::proof]
    fn idle_hours_start_again() {
        let before: i32 = kani::any();
        let stored: bool = kani::any();
        let mut clock = Hours(before);
        let away = clock.begins(stored);
        let first = (i64::from(before) + 1) as i32;
        assert_eq!(away, first > 8 && !stored);
        assert_eq!(clock.0, first);
        kani::cover!(stored && before == 37 && !away);
        if away {
            let learns = clock.ends();
            let last = (i64::from(first) + 1) as i32;
            assert_eq!(clock.0, last);
            assert_eq!(learns, last > 27);
            kani::cover!(before == 25 && !learns);
            kani::cover!(before == 26 && learns);
        }
        let mut back = Hours(before);
        back.clear();
        assert_eq!(back.0, 0);
        assert!(!back.begins(stored));
        assert_eq!(back.0, 1);
        kani::cover!(before == 18 && !stored && away);
    }
}
