//! Which of the things that are of use a monster does: `best_ability` in engine.c.

use crate::random::Random;

pub(super) use rules::merit::Merit;

#[cfg(kani)]
mod proofs;

/// The place of the best one. A uniform draw gives each tied entry the same chance.
/// An empty table returns `None` without a draw.
pub(super) fn best(merits: &[Merit], random: &mut impl Random) -> Option<usize> {
    let count = rules::merit::best_count(merits);
    if count == 0 {
        return None;
    }
    let drawn = random.number(0, count as i32 - 1);
    rules::merit::best_at(merits, drawn as usize)
}
