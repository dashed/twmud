//! The random numbers of the C++ server, through `drive/random.c`, and those that a test has
//! prepared. They answer to the same trait as those of the Rust server.

use std::path::Path;

use game::calendar::UnixTime;
use game::random::Random;

use crate::drive::{Program, numbers};
use crate::world::Seeded;

pub struct Cpp(Program);

impl Cpp {
    /// `program` is `drive/random.c`, built.
    pub fn new(program: &Path) -> Cpp {
        Cpp(Program::new(program))
    }

    /// The first generator starts with this number, and the second one with this time.
    pub fn seed(&mut self, library: u32, second: UnixTime) {
        self.0.tell(&format!("seed {library} {}", second.0));
    }

    /// The next numbers of the C library.
    pub fn library(&mut self, count: usize) -> Vec<u32> {
        self.many("library", count)
    }

    /// The stream used by the comparison drivers on macOS, from its first draw.
    pub fn for_drivers(&mut self, seed: u32, count: usize) -> Vec<u32> {
        self.many(&format!("drivers {seed}"), count)
    }

    /// The next numbers of the generator in xrand.c.
    pub fn second(&mut self, count: usize) -> Vec<u32> {
        self.many("second", count)
    }

    fn many(&mut self, which: &str, count: usize) -> Vec<u32> {
        let answer = numbers(&self.0.ask(&format!("{which} {count}")));
        answer.into_iter().map(|n| n.try_into().unwrap()).collect()
    }

    fn one(&mut self, command: &str) -> i32 {
        self.0.ask(command).parse().unwrap()
    }
}

impl Random for Cpp {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        self.one(&format!("number {from} {to}"))
    }

    fn dice(&mut self, count: i32, sides: i32) -> i32 {
        self.one(&format!("dice {count} {sides}"))
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        self.one(&format!("range {from} {to}"))
    }

    fn percent(&mut self) -> i32 {
        self.one("percent")
    }
}

/// Random numbers that a test has prepared: `number` takes the rest of each, as in the server.
///
/// Whoever asks for more has found a mistake of the test, and reads how many there were. The last
/// one or a 0 again and again would be no answer, as the game may wait for another one for ever. A
/// test that does not know how many are needed says from which seed they go [on](Prepared::then).
pub struct Prepared {
    given: std::vec::IntoIter<i64>,
    then: Option<Seeded>,
    /// From where to where each draw went.
    pub asked: Vec<(i32, i32)>,
}

impl Prepared {
    /// So many draws, and there is no end to them.
    const MOST: usize = 1_000_000;

    pub fn new(numbers: &[i64]) -> Prepared {
        Prepared {
            given: Vec::from(numbers).into_iter(),
            then: None,
            asked: Vec::new(),
        }
    }

    pub fn then(self, seed: u64) -> Prepared {
        Prepared {
            then: Some(Seeded::new(seed)),
            ..self
        }
    }
}

impl Random for Prepared {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        let before = self.asked.len();
        assert!(before < Prepared::MOST, "{before} draws, and no end");
        self.asked.push((from, to));
        let count = i64::from(to) - i64::from(from) + 1;
        match (self.given.next(), &mut self.then) {
            (Some(number), _) => from + (number % count) as i32,
            (None, Some(seeded)) => seeded.number(from, to),
            (None, None) => {
                panic!("one from {from} to {to} is wanted, and only {before} were prepared")
            }
        }
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        panic!("none was prepared for the other generator, from {from} to {to}")
    }
}
