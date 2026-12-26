//! How drunk, full and quenched somebody is. Only here is it written.
//!
//! ```compile_fail,E0616
//! fn sober_up(who: &mut game::world::live::Conditions) {
//!     who.drunk = 0;
//! }
//! ```

use super::{CharacterId, World};

/// From 0 to 24 each. One of -1 never changes. Every monster comes into the game with that, and gods
/// may have it. A player in the shape of a monster has their own in it, and takes them back
/// (`SwitchStuff` in magicutils.c): [`super::Newcomer::conditions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conditions {
    drunk: i8,
    full: i8,
    quenched: i8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
    Drunk,
    Full,
    /// The more, the less thirsty.
    Quenched,
}

/// What somebody feels who has come to 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[must_use = "they read it"]
pub enum Feels {
    Hungry,
    Thirsty,
    Sober,
}

impl Feels {
    pub fn words(self) -> &'static str {
        match self {
            Feels::Hungry => "You are hungry.\n\r",
            Feels::Thirsty => "You are thirsty.\n\r",
            Feels::Sober => "You are now sober.\n\r",
        }
    }
}

impl Conditions {
    pub const FOR_EVER: Conditions = Conditions::new(-1, -1, -1);

    /// As a save has them, whatever it says.
    pub const fn new(drunk: i8, full: i8, quenched: i8) -> Conditions {
        Conditions {
            drunk,
            full,
            quenched,
        }
    }

    pub fn of(&self, which: Condition) -> i8 {
        match which {
            Condition::Drunk => self.drunk,
            Condition::Full => self.full,
            Condition::Quenched => self.quenched,
        }
    }

    /// `gain_condition` in periodic.c.
    fn change(&mut self, which: Condition, by: i32) -> Option<Feels> {
        let was_drunk = self.drunk > 0;
        let (now, feels) = match which {
            Condition::Drunk => (&mut self.drunk, was_drunk.then_some(Feels::Sober)),
            Condition::Full => (&mut self.full, Some(Feels::Hungry)),
            Condition::Quenched => (&mut self.quenched, Some(Feels::Thirsty)),
        };
        if *now == -1 {
            return None;
        }
        // It goes round as the byte of the server does, for what a damaged save may have.
        *now = (i32::from(*now).wrapping_add(by) as i8).clamp(0, 24);
        feels.filter(|_| *now == 0)
    }
}

impl World {
    /// A god says how many hours they have from now on, or -1 for ever.
    pub(crate) fn has_condition(&mut self, who: CharacterId, which: Condition, hours: i8) {
        if let Some(who) = self.characters.get_mut(who) {
            match which {
                Condition::Drunk => who.conditions.drunk = hours,
                Condition::Full => who.conditions.full = hours,
                Condition::Quenched => who.conditions.quenched = hours,
            }
        }
    }

    /// So much more of it, or less, and what they feel of that. Nothing changes for who is gone.
    pub fn gain_condition(&mut self, who: CharacterId, which: Condition, by: i32) -> Option<Feels> {
        let who = self.characters.get_mut(who)?;
        who.conditions.change(which, by)
    }
}

/// For everything that a save can have, and every change.
#[cfg(kani)]
mod proofs {
    use super::*;

    fn any() -> (Condition, Conditions) {
        let which = match kani::any_where(|n: &u8| *n < 3) {
            0 => Condition::Drunk,
            1 => Condition::Full,
            _ => Condition::Quenched,
        };
        let conditions = Conditions::new(kani::any(), kani::any(), kani::any());
        (which, conditions)
    }

    #[kani::proof]
    fn what_never_changes_stays_and_the_rest_is_from_0_to_24() {
        let (which, mut conditions) = any();
        let before = conditions.of(which);
        let feels = conditions.change(which, kani::any());
        let after = conditions.of(which);
        kani::cover!(before == -1, "it never changes");
        kani::cover!(
            before < -1 && after == 24,
            "a damaged one comes to the most"
        );
        if before == -1 {
            assert!(after == -1 && feels.is_none());
        } else {
            assert!((0..=24).contains(&after));
        }
        if feels.is_some() {
            assert!(after == 0);
        }
    }

    #[kani::proof]
    fn nothing_else_changes() {
        let (which, mut conditions) = any();
        let before = conditions;
        let _ = conditions.change(which, kani::any());
        kani::cover!(conditions != before, "something changes");
        for other in [Condition::Drunk, Condition::Full, Condition::Quenched] {
            if other != which {
                assert!(conditions.of(other) == before.of(other));
            }
        }
    }

    #[kani::proof]
    fn only_the_drunk_get_sober() {
        let (_, mut conditions) = any();
        let was = conditions.of(Condition::Drunk);
        let feels = conditions.change(Condition::Drunk, kani::any());
        kani::cover!(feels == Some(Feels::Sober), "somebody gets sober");
        assert!(feels != Some(Feels::Sober) || was > 0);
    }
}
