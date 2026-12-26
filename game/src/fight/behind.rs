//! To stab somebody from behind: what comes of it, by the numbers. The rest is in `aims`.

use super::Blow;
use crate::random::Random;
use crate::skills::Skill;

/// How two people stand before the stab.
#[derive(Clone, Copy, Debug)]
pub struct Stab {
    /// Whoever stabs goes around somebody in the middle of a fight.
    pub circles: bool,
    /// Whoever stabs has learned how.
    pub has_learned: bool,
    /// About the other one.
    pub is_awake: bool,
    pub is_busy: bool,
    pub sees_them: bool,
}

impl Stab {
    /// The blow that it comes to, and what that costs of movement. None at all if whoever is circled
    /// has seen it coming: the more attack them, the easier. `is_safe` says whether they escape this
    /// skill with so many levels more than they have.
    pub fn comes_to(
        &self,
        attackers: i32,
        mut is_safe: impl FnMut(Skill, i32) -> bool,
    ) -> Option<(Blow, i32)> {
        if self.circles && is_safe(Skill::Circle, 2 + attackers) {
            return None;
        }
        let busy = if self.is_busy { 4 } else { 0 };
        let unseen = if self.sees_them { 0 } else { 4 };
        let goes_in =
            self.has_learned && !(self.is_awake && is_safe(Skill::Backstab, busy - unseen));
        Some(match goes_in {
            true => (Blow::Backstab, 10),
            false => (Blow::Plain, 5),
        })
    }
}

/// Whether somebody whom so many attack turns on whoever stabbed them: the fewer, the likelier.
pub fn infuriates(attackers: i32, random: &mut impl Random) -> bool {
    random.number(1, 99) <= 100 / attackers.max(1)
}
