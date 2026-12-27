//! Buying one practice from the statue in Fountain Square.

use super::{CharacterId, Progress, Who, World};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Practice {
    TooLittle,
    EnoughAlready,
    Bought,
}

impl Practice {
    pub(crate) const MILLIONS: i64 = 1;

    fn buy(progress: &mut Progress, left: &mut i8) -> Self {
        let cost = Self::MILLIONS * 1_000_000;
        let experience = progress.experience();
        if experience < cost {
            return Self::TooLittle;
        }
        if *left > 30 {
            return Self::EnoughAlready;
        }
        progress.is_robbed(experience - cost);
        *left += 1;
        Self::Bought
    }
}

impl World {
    /// Only a player in their own body can spend experience here.
    pub(crate) fn buys_practice(&mut self, who: CharacterId) -> Option<Practice> {
        let is = self.characters.get_mut(who)?;
        let Who::Player(_, player) = &mut is.who else {
            return None;
        };
        Some(Practice::buy(
            &mut is.life.progress,
            &mut player.learned.practices,
        ))
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// This includes every old value from a file, also below zero.
    #[kani::proof]
    fn both_or_neither_for_one_practice() {
        let experience: i64 = kani::any();
        let levels = kani::any();
        let mut progress = Progress::new(experience, levels);
        let before = progress;
        let first: i8 = kani::any();
        let mut left = first;
        let answer = Practice::buy(&mut progress, &mut left);
        if experience >= 1_000_000 && first <= 30 {
            assert!(answer == Practice::Bought);
            assert!(progress.experience() == experience - 1_000_000);
            assert!(progress.levels() == levels);
            assert!(i16::from(left) - i16::from(first) == 1);
        } else {
            let why = if experience < 1_000_000 {
                Practice::TooLittle
            } else {
                Practice::EnoughAlready
            };
            assert!(answer == why);
            assert!(progress == before && left == first);
        }
        kani::cover!(
            answer == Practice::Bought && progress.experience() == 0 && left == 31,
            "the last one with the last point"
        );
        kani::cover!(answer == Practice::EnoughAlready && first == 31, "has 31");
        kani::cover!(
            answer == Practice::TooLittle && experience == 999_999 && first > 30,
            "the price comes first"
        );
        kani::cover!(
            left < 0 && answer == Practice::Bought,
            "negative count in an old file"
        );
    }
}
