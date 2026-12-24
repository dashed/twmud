//! Where the game's random numbers come from. The game draws none itself: whoever runs it hands
//! in a source, and the same source gives the same game.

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
        (0..count).map(|_| self.number(1, sides)).sum()
    }
}
