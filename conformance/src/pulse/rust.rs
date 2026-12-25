//! `game::pulse` and `game::client`, in a game that does nothing but what the tests ask for. It
//! answers in the same words as the C++ loop, so what the two say can be compared as it is.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use game::calendar::{EPOCH, UnixTime};
use game::client::{Client, Standing};
use game::pulse::timers::{Due, Timer};
use game::pulse::{Event, Heart as Real, PULSES_IN_AN_HOUR, Phase};

use super::{Asked, Fired, Heart};

/// A mistake that a game around `game::pulse` could make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mistake {
    None,
    /// Of two timers that are due together, the second goes off first.
    TiesSwapped,
    /// A timer that is taken back goes off all the same.
    CancelledFires,
}

/// The loop of the Rust server.
pub struct Rust {
    heart: Real<u32>,
    parts: bool,
    mistake: Mistake,
    known: BTreeMap<u32, Timer>,
    /// The timers for what has left the game.
    gone: BTreeSet<u32>,
    /// The first of two, after the second: only by [`Mistake::TiesSwapped`].
    held_back: Option<(Due, u32)>,
    players: [Option<Player>; 2],
    /// Which part of the pulse the players are at, and who is next.
    turn: Option<(Phase, Turn)>,
}

/// Whose turn it is within a part of the pulse. The newest connection comes first.
#[derive(Clone, Copy)]
enum Turn {
    Next(u8),
    /// What was sent has been said, and now it shows whether the client is given up.
    Sent(u8),
}

struct Player {
    client: Client,
    /// Something new was read since the last prompt.
    prompt: bool,
}

impl Rust {
    pub fn new(mistake: Mistake) -> Rust {
        Rust {
            heart: Real::start(EPOCH),
            parts: false,
            mistake,
            known: BTreeMap::new(),
            gone: BTreeSet::new(),
            held_back: None,
            players: [None, None],
            turn: None,
        }
    }

    fn pulse(&self) -> i64 {
        self.heart.tick().of_the_hour().number().into()
    }

    fn remember(&mut self, number: u32, timer: Timer) {
        assert_eq!(self.known.insert(number, timer), None, "timer {number}");
    }

    fn player(&mut self, who: u8) -> &mut Player {
        self.players[usize::from(who) - 1]
            .as_mut()
            .expect("a player with a line")
    }

    fn next(&mut self) -> Option<Asked> {
        loop {
            if let Some((phase, turn)) = self.turn {
                if let Some(part) = self.for_players(phase, turn)
                    && self.parts
                {
                    return Some(Asked::Part(part));
                }
                continue;
            }
            let gone = &self.gone;
            let event = match self.held_back.take() {
                Some((due, what)) => Event::Timer { due, what },
                None => self.heart.advance(|timer| !gone.contains(timer))?,
            };
            match event {
                Event::Timer { due, what } => return Some(self.fires(due, what)),
                Event::Phase(
                    phase @ (Phase::Input
                    | Phase::Commands
                    | Phase::Output
                    | Phase::Changes
                    | Phase::Prompts),
                ) => self.turn = Some((phase, Turn::Next(2))),
                Event::Phase(phase) if self.parts => {
                    if phase == Phase::MonstersRecover {
                        self.something_happens();
                    }
                    return Some(Asked::Part(format!("{phase:?} {}", self.pulse())));
                }
                Event::Phase(_) => {}
            }
        }
    }

    /// Whatever the world does, there is always something to tell to everybody.
    fn something_happens(&mut self) {
        for player in self.players.iter_mut().flatten() {
            player.client.tell(b"text");
        }
    }

    fn fires(&mut self, due: Due, timer: u32) -> Asked {
        let mut fired = (due, timer);
        let next = self
            .heart
            .timers()
            .waiting()
            .next()
            .map(|(timer, what)| (timer.due(), *what));
        if self.mistake == Mistake::TiesSwapped
            && let Some(next) = next.filter(|next| next.0 == due)
        {
            self.heart.cancel(self.known[&next.1]);
            self.held_back = Some(fired);
            fired = next;
        }
        let (due, timer) = fired;
        let pulse = self.pulse();
        let told = match due {
            Due::Pulse(tick) => tick.of_the_hour().number().into(),
            Due::Time(_) => self.heart.now().0,
        };
        Asked::Fired(Fired { timer, pulse, told })
    }

    /// What is done for one player in this part of the pulse, if anything.
    fn for_players(&mut self, phase: Phase, turn: Turn) -> Option<String> {
        let (Turn::Next(who) | Turn::Sent(who)) = turn;
        self.turn = (who > 1).then(|| (phase, Turn::Next(who - 1)));
        let place = usize::from(who) - 1;
        let player = self.players[place].as_mut()?;
        let client = &mut player.client;
        let what = match (phase, turn) {
            (Phase::Changes, Turn::Next(_)) => {
                self.turn = Some((phase, Turn::Sent(who)));
                "0".to_owned()
            }
            (_, Turn::Sent(_)) => {
                if client.standing() != Standing::GivenUp {
                    return None;
                }
                self.players[place] = None;
                return Some(format!("Closed {who} 0"));
            }
            (Phase::Commands, _) => {
                let line = client.turn()?;
                player.prompt = true;
                String::from_utf8(line.to_vec()).unwrap()
            }
            // There is always something to read here, and whoever is behind gets no more for now.
            (Phase::Output, _) if client.send(|text| text) => {
                client.took(client.unread().len());
                player.prompt = true;
                "0".to_owned()
            }
            (Phase::Prompts, _) if player.prompt && !client.is_behind() => {
                player.prompt = false;
                "0".to_owned()
            }
            (Phase::Output | Phase::Prompts, _) => return None,
            _ => "0".to_owned(),
        };
        Some(format!("{phase:?} {who} {what}"))
    }
}

impl Heart for Rust {
    fn start(&mut self, pulse: i64, unix: i64, parts: bool) {
        *self = Rust::new(self.mistake);
        // The driver takes any pulse with any time. An hour later the clock may be set as one likes.
        for _ in 0..i64::from(PULSES_IN_AN_HOUR) + pulse {
            self.heart.begin(UnixTime(unix));
            while self.heart.advance(|_| true).is_some() {}
        }
        self.parts = parts;
        self.players = [(); 2].map(|()| {
            let mut client = Client::new();
            client.tell(b"text");
            Some(Player {
                client,
                prompt: false,
            })
        });
    }

    fn queue(&mut self, timer: u32, pulse: i64) {
        let ahead = pulse - self.pulse();
        let ahead = ahead.try_into().expect("a number for next_pulse");
        let known = self.heart.in_pulses(ahead, timer);
        self.remember(timer, known);
    }

    fn clock(&mut self, timer: u32, unix: i64) {
        let seconds = u32::try_from(unix - self.heart.now().0)
            .ok()
            .and_then(NonZeroU32::new);
        let known = self
            .heart
            .in_seconds(seconds.expect("a time to come"), timer);
        self.remember(timer, known);
    }

    fn again(&mut self, timer: u32, pulse: i64) {
        self.queue(timer, pulse);
    }

    fn cancel(&mut self, timer: u32) {
        if self.mistake == Mistake::CancelledFires {
            return;
        }
        if self.held_back.take_if(|held| held.1 == timer).is_none() {
            assert_eq!(self.heart.cancel(self.known[&timer]), Some(timer));
        }
    }

    fn leaves(&mut self, timer: u32) {
        self.gone.insert(timer);
    }

    fn waiting(&mut self) -> [Vec<u32>; 2] {
        let there = |timer: &&u32| !self.gone.contains(timer);
        let all = || self.heart.timers().waiting();
        let of = |pulses: bool| {
            let these = all().filter(|(timer, _)| matches!(timer.due(), Due::Pulse(_)) == pulses);
            these
                .map(|(_, timer)| timer)
                .filter(there)
                .copied()
                .collect()
        };
        [of(true), of(false)]
    }

    fn kept(&mut self) -> Vec<u32> {
        self.heart
            .timers()
            .waiting()
            .map(|(_, timer)| *timer)
            .collect()
    }

    fn types(&mut self, player: u8, line: u32) {
        let line = crate::typed::line(line.to_string().as_bytes());
        self.player(player).client.typed(line).expect("room for it");
    }

    fn delay(&mut self, player: u8, pulses: i32) {
        self.player(player).client.wait(pulses);
    }

    fn reads(&mut self, player: u8, does: bool) {
        let client = &mut self.player(player).client;
        if does {
            client.took(client.unread().len());
        } else {
            // This is on its way, and there is more to read as always.
            client.tell(b"?");
            client.send(|text| text);
            client.tell(b"text");
        }
    }

    fn beat(&mut self, unix: i64) -> Option<Asked> {
        self.heart.begin(UnixTime(unix));
        self.next()
    }

    fn go(&mut self) -> Option<Asked> {
        self.next()
    }
}
