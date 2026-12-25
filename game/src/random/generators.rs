//! The two generators of the C++ server. They are here so that a game in Rust can be compared
//! with one in C++ from the first draw to the last, and so that a seed is all that it takes to
//! play a game again.
//!
//! Neither is hard to foresee for somebody who sees many of its numbers.

use super::Random;
use crate::calendar::UnixTime;

/// Both generators, as the server has them when it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generators {
    pub library: Library,
    pub second: MitchellMoore,
    asked: Option<Vec<Asked>>,
}

/// A number that somebody has asked for, between these two, and what they got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    pub between: (i32, i32),
    pub given: Given,
}

/// What a generator gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    /// Bits of the library, of which one number between the bounds is made.
    Bits(u32),
    /// A number of the second one between the bounds.
    Number(i32),
}

impl Generators {
    pub fn new(library: Library, second: MitchellMoore) -> Generators {
        Generators {
            library,
            second,
            asked: None,
        }
    }

    /// What a server that starts at this time has: `main` in main.c.
    pub fn at(start: UnixTime) -> Generators {
        Generators::new(Library::seeded(start.0 as u32), MitchellMoore::at(start))
    }

    /// They keep all that is asked of them from now on, for whoever compares two servers.
    pub fn keeping_all(self) -> Generators {
        Generators {
            asked: Some(Vec::new()),
            ..self
        }
    }

    /// All that was asked, if they keep it.
    pub fn asked(&self) -> &[Asked] {
        self.asked.as_deref().unwrap_or_default()
    }

    fn keeps(&mut self, between: (i32, i32), given: Given) {
        if let Some(asked) = &mut self.asked {
            asked.push(Asked { between, given });
        }
    }
}

impl Random for Generators {
    /// If `to` is below `from`, it does what the C++ server does: nothing is drawn if it is just
    /// below, and the numbers go up from `from` if it is further down.
    fn number(&mut self, from: i32, to: i32) -> i32 {
        let Some(span) = span(from, to) else {
            return from;
        };
        let drawn = self.library.draw();
        self.keeps((from, to), Given::Bits(drawn));
        within(from, span, drawn)
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        let Some((size, mask)) = masked(from, to) else {
            return from;
        };
        loop {
            let number = self.second.draw() & mask;
            if number < size {
                let number = from.wrapping_add(number as i32);
                self.keeps((from, to), Given::Number(number));
                return number;
            }
        }
    }
}

/// How many numbers `number` chooses from, or none if it has no choice.
fn span(from: i32, to: i32) -> Option<u32> {
    let span = to.wrapping_sub(from).wrapping_add(1).unsigned_abs();
    (span > 0).then_some(span)
}

/// The number that a draw of 31 bits stands for.
fn within(from: i32, span: u32, drawn: u32) -> i32 {
    from.wrapping_add((drawn % span) as i32)
}

/// How many numbers `number_range` chooses from, and the bits of a draw that it looks at, or
/// nothing if it has no choice. The C++ server never comes back from more than 2^30 numbers, which
/// nothing in it asks for.
fn masked(from: i32, to: i32) -> Option<(u32, u32)> {
    let size = to.wrapping_sub(from).wrapping_add(1);
    (size > 1).then(|| (size as u32, (size as u32).next_power_of_two() - 1))
}

/// `random()` of the GNU C library, seeded with `srandom()`: each number is the sum of the one 3
/// before and the one 31 before, without its lowest bit.
///
/// Other C libraries have other numbers. A C++ server on a Mac never had these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    last: [u32; Library::KEPT],
    /// The oldest of them.
    at: usize,
}

impl Library {
    const KEPT: usize = 31;
    const NEARER: usize = 3;

    pub fn seeded(seed: u32) -> Library {
        let mut last = [0; Library::KEPT];
        // The seed as a signed number, and never 0.
        let mut word = seed.max(1) as i32;
        for kept in &mut last {
            *kept = word as u32;
            word = next_word(word);
        }
        let mut library = Library {
            last,
            // The first sum is of the numbers 0 and 3, and takes the place of number 3.
            at: Library::NEARER,
        };
        for _ in 0..10 * Library::KEPT {
            library.draw();
        }
        library
    }

    /// The next number, of 31 bits.
    pub fn draw(&mut self) -> u32 {
        let before = (self.at + Library::KEPT - Library::NEARER) % Library::KEPT;
        self.last[self.at] = self.last[self.at].wrapping_add(self.last[before]);
        let drawn = self.last[self.at] >> 1;
        self.at = (self.at + 1) % Library::KEPT;
        drawn
    }
}

/// 16807 times the word, modulo 2^31 - 1, in the way of the library. For a word below 0 that is
/// not quite the remainder, so it is not worked out in another way here.
fn next_word(word: i32) -> i32 {
    let (high, low) = (word / 127_773, word % 127_773);
    let next = 16_807 * low - 2_836 * high;
    if next < 0 { next + i32::MAX } else { next }
}

/// The generator in xrand.c, from Mitchell and Moore in Knuth's second volume: each number is the
/// sum of the one 55 before and the one 24 before, modulo 2^30, without its lowest 6 bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MitchellMoore {
    last: [u32; MitchellMoore::KEPT],
    /// The oldest of them.
    at: usize,
}

impl MitchellMoore {
    const KEPT: usize = 55;
    const NEARER: usize = 24;
    const BITS: u32 = (1 << 30) - 1;

    /// Seeded with a time: `init_mm`.
    pub fn at(start: UnixTime) -> MitchellMoore {
        let mut last = [0; MitchellMoore::KEPT];
        last[0] = start.0 as u32 & MitchellMoore::BITS;
        last[1] = 1;
        for i in 2..last.len() {
            last[i] = (last[i - 1] + last[i - 2]) & MitchellMoore::BITS;
        }
        MitchellMoore { last, at: 0 }
    }

    /// All that it is, in the order in which xrand.c keeps it (`rgiState`), for whoever compares the two.
    pub fn state(&self) -> impl Iterator<Item = u32> {
        let places = [self.at, self.nearer()].map(|place| place as u32);
        places.into_iter().chain(self.last)
    }

    fn nearer(&self) -> usize {
        (self.at + MitchellMoore::KEPT - MitchellMoore::NEARER) % MitchellMoore::KEPT
    }

    /// The next number, of 24 bits: `number_mm`.
    pub fn draw(&mut self) -> u32 {
        let next = (self.last[self.at] + self.last[self.nearer()]) & MitchellMoore::BITS;
        self.last[self.at] = next;
        self.at = (self.at + 1) % MitchellMoore::KEPT;
        next >> 6
    }
}

/// What a draw is turned into. The streams themselves are compared with the C library and with
/// xrand.c in conformance/tests/suite/random.rs.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// A draw of 31 bits.
    fn drawn() -> u32 {
        let drawn: u32 = kani::any();
        kani::assume(drawn < 1 << 31);
        drawn
    }

    /// `rule` gives a number between the two, whatever is drawn.
    fn stays_between(rule: impl Fn(i32, u32, u32) -> i32) {
        let (from, to): (i32, i32) = (kani::any(), kani::any());
        kani::assume(from <= to && to.checked_sub(from).is_some());
        let number = rule(from, span(from, to).unwrap(), drawn());
        assert!(from <= number && number <= to);
        kani::cover!(from == to, "only one number");
        kani::cover!(from < number && number == to, "the highest");
        kani::cover!(from < to && number == from, "the lowest");
        kani::cover!(from == i32::MIN && number < from + 9, "the lowest of all");
        kani::cover!(to == i32::MAX && number == to, "the highest of all");
    }

    #[kani::proof]
    #[kani::solver(cadical)]
    fn a_number_is_between_its_bounds() {
        stays_between(within);
    }

    #[kani::proof]
    #[kani::should_panic]
    #[kani::solver(cadical)]
    fn one_too_many_is_noticed() {
        stays_between(|from, span, drawn| within(from, span.saturating_add(1), drawn));
    }

    /// Every number between the two can come.
    #[kani::proof]
    fn every_number_can_come() {
        let (from, to, wanted): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
        kani::assume(from <= wanted && wanted <= to);
        kani::assume(to.checked_sub(from).is_some());
        let drawn = (wanted - from) as u32;
        assert!(drawn < 1 << 31);
        assert!(within(from, span(from, to).unwrap(), drawn) == wanted);
        kani::cover!(wanted == to && from < to, "the highest");
    }

    /// `number_range` looks at enough bits for every number, and at so few that at least every
    /// second draw will do.
    #[kani::proof]
    fn the_second_generator_finds_a_number() {
        let (from, to): (i32, i32) = (kani::any(), kani::any());
        let more = i64::from(to) - i64::from(from);
        // The C++ server cannot work out less with its numbers of 32 bits.
        kani::assume(more >= i32::MIN.into());
        match masked(from, to) {
            None => {
                assert!(more <= 0 || more >= i64::from(i32::MAX));
            }
            Some((size, mask)) => {
                assert!(i64::from(size) == more + 1);
                assert!(size - 1 <= mask && mask / 2 < size);
                assert!(mask & (mask + 1) == 0);
            }
        }
        kani::cover!(from < to && masked(from, to).is_none(), "too many numbers");
        kani::cover!(
            masked(from, to).is_some_and(|(size, _)| size == 1 << 30),
            "as many as the C++ server can choose from"
        );
    }
}
