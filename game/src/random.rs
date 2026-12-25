//! Where the game's random numbers come from. The game draws none itself: whoever runs it hands
//! in a source, and the same source gives the same game.
//!
//! The C++ server has two generators, and what comes from which is part of the game: a draw from
//! one moves on only that one. [`generators`] has both, with the same numbers from the same seeds.
//!
//! | In the C++ server | Here |
//! |---|---|
//! | `number`, `dice`: `random` of the C library | [`Random::number`], [`Random::dice`] |
//! | `number_range`, `percent`: `number_mm` in xrand.c | [`Random::number_range`], [`Random::percent`] |

pub mod generators;

/// The game has one source of random numbers, which all draw from that do something in it. Whoever
/// has the game has it too, so nobody draws from another.
pub trait Chances {
    fn random(&mut self) -> &mut impl Random;
}

/// A source of random numbers. Which draws are made, in what order and between which bounds is
/// the game's to decide, and must be as in the C++ server: each draw moves its generator on, for
/// everything that comes after.
pub trait Random {
    /// A number from `from` to `to`, with both of them: `number` in util_num.c.
    fn number(&mut self, from: i32, to: i32) -> i32;

    /// The sum of `count` dice with this many sides, drawn one after the other: `dice` in
    /// util_num.c. Dice without sides give 0, and nothing is drawn.
    fn dice(&mut self, count: i32, sides: i32) -> i32 {
        if sides <= 0 {
            return 0;
        }
        (0..count).fold(0, |sum: i32, _| sum.wrapping_add(self.number(1, sides)))
    }

    /// A number from `from` to `to` as well, from the other generator that the server has:
    /// `number_range` in xrand.c. It gives `from` if `to` is not above it, and draws nothing.
    fn number_range(&mut self, from: i32, to: i32) -> i32;

    /// A number from 1 to 100 from the other generator: `percent` in utility.c.
    fn percent(&mut self) -> i32 {
        self.number_range(1, 100)
    }
}
