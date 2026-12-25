//! Random numbers that are inputs of a proof: `chance.h`. Both sides get the same ones, and say between
//! which two they asked for each. So they are the same only if they draw as often, in the same order.

use game::random::Random;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Chance<const DRAWS: usize> {
    so_many: i32,
    draws: [i32; DRAWS],
    from: [i32; DRAWS],
    to: [i32; DRAWS],
    /// 1 where `number_range` was asked, which has a generator of its own.
    second: [i32; DRAWS],
}

impl<const DRAWS: usize> Chance<DRAWS> {
    /// Any numbers from 1 to MOST, as nothing that is proved with it asks for less or for more.
    pub fn up_to(most: i32) -> Chance<DRAWS> {
        let draws: [i32; DRAWS] = kani::any();
        for drawn in draws {
            kani::assume(1 <= drawn && drawn <= most);
        }
        Chance {
            so_many: 0,
            draws,
            from: [0; DRAWS],
            to: [0; DRAWS],
            second: [0; DRAWS],
        }
    }

    fn draw(&mut self, from: i32, to: i32, second: i32) -> i32 {
        let at = self.so_many as usize;
        assert!(at < DRAWS, "more draws than there are");
        self.so_many += 1;
        (self.from[at], self.to[at], self.second[at]) = (from, to, second);
        self.draws[at]
    }

    /// The one that is drawn after so many others.
    pub fn drawn(&self, at: usize) -> i32 {
        self.draws[at]
    }

    pub fn so_many(&self) -> i32 {
        self.so_many
    }
}

/// Number by number, as a comparison of whole arrays is a loop over their bytes.
impl<const DRAWS: usize> PartialEq for Chance<DRAWS> {
    fn eq(&self, other: &Self) -> bool {
        let of = |chance: &Self, at| {
            let asked = (chance.from[at], chance.to[at], chance.second[at]);
            (chance.draws[at], asked)
        };
        self.so_many == other.so_many && (0..DRAWS).all(|at| of(self, at) == of(other, at))
    }
}

impl<const DRAWS: usize> Random for Chance<DRAWS> {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        self.draw(from, to, 0)
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        if to <= from {
            return from;
        }
        self.draw(from, to, 1)
    }
}
