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
