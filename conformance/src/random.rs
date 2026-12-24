//! The random numbers of the C++ server, through `drive/random.c`. They answer to the same trait as
//! those of the Rust server.

use std::path::Path;

use game::calendar::UnixTime;
use game::random::Random;

use crate::drive::{Program, numbers};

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
