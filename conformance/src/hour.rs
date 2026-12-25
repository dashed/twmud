//! One hour of the game, for a test in which no other may begin: everybody gets hungry then, and
//! heals.
//!
//! A server ends the hour in which it starts when the clock says so, which can be in its first pulse.
//! So the clock of these servers is set to the beginning of an hour, and their pulses are as long as
//! those of the game. Then no hour begins in the 75 seconds after the first start.

use std::cell::OnceCell;
use std::time::{Duration, Instant};

use crate::calendar::{EPOCH, HOUR};
use crate::compile::Build;
use crate::playable::now;
use crate::server::{Server, World, tail};

/// Microseconds. Shorter ones would end the hour before the clock does.
const PULSE: u32 = 250_000;
/// The clock of a server counts whole seconds, and so can be ahead by nearly one.
const LASTS: Duration = Duration::from_secs(HOUR as u64 - 1);
const TRIES: usize = 3;

pub struct Hour {
    began: i32,
    /// When the first server started.
    since: OnceCell<Instant>,
}

impl Hour {
    /// What `plays` gives. If a machine with too much to do needed more than the hour for it, it
    /// `plays` again, in a new one. So what an hour changes may be compared in what this gives, but
    /// not within `plays`.
    pub fn of<T>(plays: impl Fn(&Hour) -> T) -> T {
        for _ in 0..TRIES {
            let hour = Hour {
                began: began(now()),
                since: OnceCell::new(),
            };
            let played = plays(&hour);
            if hour.goes_on() {
                return played;
            }
        }
        panic!("{TRIES} times an hour of the game went by before all had played");
    }

    /// When it began, in Unix time: the `logon` of the saves for its servers. With a later one
    /// somebody would come before they had left, and with an earlier one they could have healed.
    pub fn began(&self) -> i32 {
        self.began
    }

    /// Starts a [watched](World::watch) server in this hour, and waits until it takes connections.
    /// A second one goes on where the first is by now.
    pub fn start<'w>(&self, world: &'w World) -> Server<'w> {
        let mut server = world.launch(Build::Normal, |command| {
            let passed = self.since.get_or_init(Instant::now).elapsed().as_secs();
            World::hurry(command, PULSE);
            world.watch(command, Build::Normal);
            command.env("PACE_TIME", (self.began as u64 + passed).to_string());
        });
        assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
        server
    }

    fn goes_on(&self) -> bool {
        self.since.get().is_none_or(|since| since.elapsed() < LASTS)
    }
}

/// The beginning of the hour of the game that is going on at a Unix time.
fn began(at: i32) -> i32 {
    at - (i64::from(at) - EPOCH).rem_euclid(HOUR) as i32
}
