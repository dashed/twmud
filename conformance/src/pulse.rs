//! The main loop without the rest of the game: what it asks the game for in each pulse, and the
//! timers. The C++ server's is here, through `drive/pulse.c`, and `game::pulse` in [`rust`].

use std::path::Path;

use crate::drive::{Program, numbers};

pub mod rust;

/// What the game has to do next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// A timer goes off.
    Fired(Fired),
    /// A part of the pulse, with its pulse of the hour, or with a player and what they typed.
    Part(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fired {
    pub timer: u32,
    /// The pulse of the hour in which it does.
    pub pulse: i64,
    /// What the game is told as the time: the pulse again, or for a timer of the clock the Unix
    /// time.
    pub told: i64,
}

/// The loop of a server with two players, 1 and 2. A timer is known by a number, which is new for
/// each request.
pub trait Heart {
    /// A server has just started, at this pulse of the hour. It says which timers go off, and
    /// with `parts` also what else is done in a pulse.
    fn start(&mut self, pulse: i64, unix: i64, parts: bool);
    /// Ask for a timer at this pulse of the hour, which may be any number.
    fn queue(&mut self, timer: u32, pulse: i64);
    /// Ask for one at a Unix time.
    fn clock(&mut self, timer: u32, unix: i64);
    /// The one that has just gone off is wanted again, as this one.
    fn again(&mut self, timer: u32, pulse: i64);
    /// Take back a request that waits.
    fn cancel(&mut self, timer: u32);
    /// What this timer is for leaves the game. The timer waited until now.
    fn leaves(&mut self, timer: u32);
    /// Those that wait for a pulse, from this one on, and those that wait for a time, in the order
    /// in which they will go off.
    fn waiting(&mut self) -> [Vec<u32>; 2];
    /// The same as one list, with those for what has left the game, if the loop still has them.
    fn kept(&mut self) -> Vec<u32> {
        self.waiting().concat()
    }
    /// A player types this.
    fn types(&mut self, player: u8, line: u32);
    /// A player has to wait before their next command.
    fn delay(&mut self, player: u8, pulses: i32);
    /// The client of a player reads what it is sent, or does not.
    fn reads(&mut self, player: u8, does: bool);
    /// The next pulse begins, at this time. The game is asked for something, and may do all of
    /// the above until it calls [`Heart::go`].
    fn beat(&mut self, unix: i64) -> Option<Asked>;
    /// The game has done what it was asked for last. The next thing, or `None` when the pulse is
    /// over.
    fn go(&mut self) -> Option<Asked>;
}

/// `game_loop` in main.c, with the timers of events.c.
pub struct Cpp(Program);

impl Cpp {
    /// `program` is `drive/pulse.c`, built.
    pub fn new(program: &Path) -> Cpp {
        Cpp(Program::new(program))
    }

    /// How many labels a spell takes that starts its timer, and starts it again so many times.
    pub fn labels(&mut self, times: u32) -> i64 {
        numbers(&self.0.ask(&format!("renew {times}")))[0]
    }

    /// A spell ends in its own turn, and goes on all the same. How often its memory was given back
    /// in that turn, how often after it, and how many timers wait then.
    pub fn ends(&mut self) -> Vec<i64> {
        numbers(&self.0.ask("ends"))
    }

    /// The game writes a million bytes to a player whose client reads them only after that. How many
    /// came, and how often the game was told that something was wrong.
    pub fn flood(&mut self, player: u8) -> [i64; 2] {
        let answer = numbers(&self.0.ask(&format!("flood {player}")));
        answer.try_into().expect("two numbers")
    }

    /// How many names the server looks up when somebody connects to the game and when somebody
    /// connects to the who list; and the same after a god has used `slownames`.
    /// One more caller finds a full game. Their lookup count comes last,
    /// followed by the number of bytes written and each byte they received.
    pub fn callers(&mut self) -> Vec<i64> {
        numbers(&self.0.ask("callers"))
    }

    fn next(&mut self, command: &str) -> Option<Asked> {
        let answer = self.0.ask(command);
        if answer == "over" {
            return None;
        }
        if let Some(fired) = answer.strip_prefix("fired ") {
            let &[timer, pulse, told] = &numbers(fired)[..] else {
                panic!("{command:?}: {answer:?}");
            };
            let timer = timer as u32;
            return Some(Asked::Fired(Fired { timer, pulse, told }));
        }
        let part = answer
            .strip_prefix("phase ")
            .or(answer.strip_prefix("player "));
        let part = part.unwrap_or_else(|| panic!("{command:?}: {answer:?}"));
        Some(Asked::Part(part.to_owned()))
    }
}

impl Heart for Cpp {
    fn start(&mut self, pulse: i64, unix: i64, parts: bool) {
        self.0.tell(&format!("start {pulse} {unix}"));
        self.0.tell(&format!("phases {}", i32::from(parts)));
    }

    fn queue(&mut self, timer: u32, pulse: i64) {
        self.0.tell(&format!("queue {timer} {pulse}"));
    }

    fn clock(&mut self, timer: u32, unix: i64) {
        self.0.tell(&format!("clock {timer} {unix}"));
    }

    fn again(&mut self, timer: u32, pulse: i64) {
        self.0.tell(&format!("again {timer} {pulse}"));
    }

    fn cancel(&mut self, timer: u32) {
        self.0.tell(&format!("cancel {timer}"));
    }

    /// Whoever leaves takes back all timers for them: `extract_char` and others.
    fn leaves(&mut self, timer: u32) {
        self.cancel(timer);
    }

    fn waiting(&mut self) -> [Vec<u32>; 2] {
        let answer = self.0.ask("waiting");
        let (pulses, times) = answer.split_once('/').expect("two lists");
        [pulses, times].map(|list| numbers(list).into_iter().map(|n| n as u32).collect())
    }

    fn types(&mut self, player: u8, line: u32) {
        self.0.tell(&format!("type {player} {line}"));
    }

    fn delay(&mut self, player: u8, pulses: i32) {
        self.0.tell(&format!("delay {player} {pulses}"));
    }

    fn reads(&mut self, player: u8, does: bool) {
        let verb = if does { "reads" } else { "stops" };
        self.0.tell(&format!("{verb} {player}"));
    }

    fn beat(&mut self, unix: i64) -> Option<Asked> {
        self.next(&format!("beat {unix}"))
    }

    fn go(&mut self) -> Option<Asked> {
        self.next("go")
    }
}
