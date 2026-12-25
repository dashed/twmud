//! Which of the things that are of use a monster does: `best_ability` in engine.c.

use std::num::NonZeroU8;

use crate::random::Random;

#[cfg(kani)]
mod proofs;

/// How good something is to do now, if it is of use at all. The greater one is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Merit {
    /// This counts first.
    worth: NonZeroU8,
    /// Then that which takes a higher level to learn.
    level: u8,
}

impl Merit {
    /// None if it is of no use.
    pub fn new(worth: i32, level: u8) -> Option<Merit> {
        let worth = NonZeroU8::new(worth.clamp(0, u8::MAX.into()) as u8)?;
        Some(Merit { worth, level })
    }
}

/// The place of the best one. If there are several, each has the same chance. None if there is none, and
/// then nothing is drawn.
pub(super) fn best(merits: &[Merit], random: &mut impl Random) -> Option<usize> {
    let most = merits.iter().max()?;
    let count = merits.iter().filter(|merit| *merit == most).count();
    let drawn = random.number(0, count as i32 - 1);
    let mut best = (0..merits.len()).filter(|place| merits[*place] == *most);
    best.nth(drawn as usize)
}
