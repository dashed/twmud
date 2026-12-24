//! The position of a character, from dead to mounted, and what hit points make of it.

/// From the worst to the best. The order counts: from [`Position::Sleeping`] on, a character
/// is in a position that they or a fight chose, and not one that their wounds put them in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Position {
    Dead,
    MortallyWounded,
    Incapacitated,
    Stunned,
    Sleeping,
    Resting,
    Sitting,
    Fighting,
    Standing,
    Mounted,
}

/// What decides a character's position, besides the one that they are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Condition {
    pub hit_points: i32,
    pub paralysed: bool,
    /// Whether they are on a mount. They can be, and lie stunned.
    pub mounted: bool,
}

impl Position {
    /// The position that a character in this one comes to in this condition: `update_pos` in
    /// `src/fight.c`.
    ///
    /// No position is final here. A dead character who has hit points again gets up, so what
    /// a death leads to must happen before that.
    #[must_use]
    pub fn updated(self, condition: Condition) -> Position {
        match condition.hit_points {
            ..=-11 => Position::Dead,
            -10..=-6 => Position::MortallyWounded,
            -5..=-3 => Position::Incapacitated,
            -2..=0 => Position::Stunned,
            1.. if self > Position::Stunned => self,
            1.. if condition.paralysed => Position::Stunned,
            1.. if condition.mounted => Position::Mounted,
            1.. => Position::Standing,
        }
    }
}

/// Proofs for every position, every number of hit points and every condition. Kani makes them
/// from the compiled code, without running it: see conformance/prove.sh.
#[cfg(kani)]
mod proofs {
    use super::*;

    fn any_position() -> Position {
        let all = [
            Position::Dead,
            Position::MortallyWounded,
            Position::Incapacitated,
            Position::Stunned,
            Position::Sleeping,
            Position::Resting,
            Position::Sitting,
            Position::Fighting,
            Position::Standing,
            Position::Mounted,
        ];
        let number: usize = kani::any();
        kani::assume(number < all.len());
        all[number]
    }

    /// `updated` in spec/position.spock, as what must be true of an answer.
    fn is_the_rule_of_the_spec(rule: impl Fn(Position, Condition) -> Position) {
        let from = any_position();
        let now = Condition {
            hit_points: kani::any(),
            paralysed: kani::any(),
            mounted: kani::any(),
        };
        let hit = now.hit_points;
        let to = rule(from, now);

        let down = from <= Position::Stunned;
        assert!((to == Position::Dead) == (hit < -10));
        assert!((to == Position::MortallyWounded) == (-10 <= hit && hit <= -6));
        assert!((to == Position::Incapacitated) == (-6 < hit && hit <= -3));
        if -3 < hit && hit <= 0 {
            assert!(to == Position::Stunned);
        }
        if hit > 0 && !down {
            assert!(to == from);
        }
        if hit > 0 && down {
            assert!((to == Position::Stunned) == now.paralysed);
            assert!((to == Position::Mounted) == (!now.paralysed && now.mounted));
            assert!((to == Position::Standing) == (!now.paralysed && !now.mounted));
        }

        kani::cover!(hit == i32::MIN, "the fewest hit points");
        kani::cover!(hit == i32::MAX, "the most hit points");
        kani::cover!(-3 < hit && hit <= 0, "stunned by wounds");
        kani::cover!(hit > 0 && !down, "a choice that is kept");
        kani::cover!(
            hit > 0 && down && now.paralysed && now.mounted,
            "paralysed on a mount"
        );
        kani::cover!(
            hit > 0 && down && !now.paralysed && now.mounted,
            "back on a mount"
        );
        kani::cover!(
            hit > 0 && down && !now.paralysed && !now.mounted,
            "back on their feet"
        );
    }

    #[kani::proof]
    fn the_rule_is_that_of_the_spec() {
        is_the_rule_of_the_spec(Position::updated);
    }

    /// The proof above can fail: it finds the one number in four billion that is wrong here.
    #[kani::proof]
    #[kani::should_panic]
    fn one_wrong_number_is_noticed() {
        is_the_rule_of_the_spec(|from, now| match now.hit_points {
            1_000_003 => Position::Standing,
            _ => from.updated(now),
        });
    }
}
