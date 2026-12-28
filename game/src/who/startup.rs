//! The brief second listener at startup in the only mode in use, SHOW_OFF.
//! No command in the game opens it again.

use crate::calendar::UnixTime;
use crate::channels::log::all_gods_read;
use crate::telling::{Attention, Telling};
use crate::world::flags::PlayerFlags;
use crate::world::trust::GRUNT;

pub const OPENED: &str = "WHOD port opened.";
pub const CLOSED: &str = "WHOD port closed.";

/// Failure opening either one prevents startup.
#[derive(Debug, PartialEq, Eq)]
pub enum CannotOpen<E> {
    NoNextPort,
    Host(E),
}

/// In main.c the next port opens before the game. If the second open
/// fails, the first is released here.
///
/// # Errors
///
/// There must be a next port and both must be available.
pub fn open<P, E>(
    game: u16,
    announce: impl FnOnce(&str),
    mut listen: impl FnMut(u16) -> Result<P, E>,
) -> Result<(P, P), CannotOpen<E>> {
    let next = game.checked_add(1).ok_or(CannotOpen::NoNextPort)?;
    announce(OPENED);
    let who = listen(next).map_err(CannotOpen::Host)?;
    let game = listen(game).map_err(CannotOpen::Host)?;
    Ok((game, who))
}

/// Only a failed accept or one visitor still awaiting a name needs another try.
pub enum Arrival<L> {
    Empty,
    Again,
    Served(L),
}

enum State<L> {
    Listening,
    Delayed(L, UnixTime),
    Ending(L),
    Closing,
    Closed,
}

/// A successful poll hands over just one visitor to keep until a later second.
pub struct Listener<L>(State<L>);

impl<L> Listener<L> {
    pub fn opened() -> Self {
        Self(State::Listening)
    }

    /// Rebinding a replay must never give it another listener.
    pub fn when_closed<T>(&self) -> Option<Listener<T>> {
        match self.0 {
            State::Closed => Some(Listener(State::Closed)),
            _ => None,
        }
    }

    /// Once before normal admissions on each pass through the game loop.
    /// True exactly once, when it is time to close the listener.
    #[must_use]
    pub fn advance(&mut self, now: UnixTime, serve: impl FnOnce() -> Arrival<L>) -> bool {
        self.0 = match std::mem::replace(&mut self.0, State::Closed) {
            State::Listening => match serve() {
                Arrival::Empty => State::Closing,
                Arrival::Again => State::Listening,
                Arrival::Served(line) => State::Delayed(line, now),
            },
            State::Delayed(line, at) if now.0 > at.0 => State::Ending(line),
            waiting @ State::Delayed(..) => waiting,
            State::Ending(_) => State::Closing,
            State::Closing => return true,
            State::Closed => State::Closed,
        };
        false
    }

    /// Shutdown before the usual close. A held visitor goes with it.
    #[must_use]
    pub fn finish(&mut self) -> bool {
        !matches!(std::mem::replace(&mut self.0, State::Closed), State::Closed)
    }
}

/// The original game pauses while it asks for a name. Keep only the two
/// counts from that moment, even if somebody joins or leaves meanwhile.
pub struct Totals {
    players: usize,
    gods: usize,
}

pub fn totals(game: &impl Telling) -> Totals {
    let (mut players, mut gods) = (0usize, 0usize);
    for (who, body) in game.world().characters() {
        let Some(one) = body.player() else {
            continue;
        };
        if one.rank.invisible != 0 || game.attention(who) == Attention::Away {
            continue;
        }
        if i32::from(one.rank.trust) >= GRUNT && !one.settings.flags.has(PlayerFlags::NOWIZ) {
            gods += 1;
        } else {
            players += 1;
        }
    }
    Totals { players, gods }
}

/// whod.c has all display bits clear. A linked, visible player gets
/// one blank line. Keep the spelling of MUDNAME and the write boundaries.
pub fn serve(game: &mut impl Telling, totals: Totals, from: &[u8], mut write: impl FnMut(&[u8])) {
    let Totals { players, gods } = totals;
    let note = [b"WHO request from ".as_slice(), from, b" served."].concat();
    all_gods_read(game, &note);
    let mut header = "\n\r***  Active players on Theives World:\n\r\n\r";
    for _ in 0..players + gods {
        write(format!("{header}\n\r").as_bytes());
        header = "";
    }
    write(format!("{header}\n\rPlayers : {players}     Gods : {gods}\n\r\n\r").as_bytes());
}

#[cfg(kani)]
mod proofs {
    use std::cell::Cell;

    use super::*;

    /// No second opening after a failure, and no wrap to zero.
    #[kani::proof]
    fn both_or_neither() {
        let game: u16 = kani::any();
        let second_fails: bool = kani::any();
        let game_fails: bool = kani::any();
        let mut calls = 0u8;
        let released = Cell::new(0);
        let announced = Cell::new(false);
        let result = open(
            game,
            |_| announced.set(true),
            |port| {
                assert!(announced.get());
                calls += 1;
                let fail = if calls == 1 {
                    assert!(port > game);
                    second_fails
                } else {
                    assert_eq!(port, game);
                    game_fails
                };
                if fail {
                    Err(port)
                } else {
                    Ok((port, Held(&released)))
                }
            },
        );
        assert_eq!(announced.get(), game < u16::MAX);
        assert_eq!(released.get(), u8::from(result.is_err() && calls == 2));
        let result = result.map(|((a, _), (b, _))| (a, b));
        if game == u16::MAX {
            assert_eq!(calls, 0);
            assert_eq!(result, Err(CannotOpen::NoNextPort));
        } else if second_fails {
            assert_eq!(calls, 1);
            assert_eq!(result, Err(CannotOpen::Host(game + 1)));
        } else if game_fails {
            assert_eq!(calls, 2);
            assert_eq!(result, Err(CannotOpen::Host(game)));
        } else {
            assert_eq!(calls, 2);
            assert_eq!(result, Ok((game, game + 1)));
        }
        assert_eq!(
            released.get(),
            calls - u8::from(calls != 0 && result.is_err())
        );
        kani::cover!(calls == 0, "no next port");
        kani::cover!(calls == 1, "the first opening failed");
        kani::cover!(calls == 2 && result.is_err(), "the game failed to open");
        kani::cover!(result.is_ok(), "the game and its neighbour");
    }

    struct Held<'a>(&'a Cell<u8>);

    impl Drop for Held<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    /// One visitor at most, one release when due, one close even if
    /// shutdown comes midway. An earlier clock does not free the visitor.
    #[kani::proof]
    fn only_a_failed_accept_gets_another_turn() {
        let released = Cell::new(0);
        let mut listener = Listener::opened();
        assert!(listener.when_closed::<()>().is_none());
        let now = UnixTime(kani::any());
        let next = UnixTime(kani::any_where(|second| *second > now.0));
        let retry = kani::any();
        if retry {
            assert!(!listener.advance(now, || Arrival::Again));
        }
        let queued = kani::any();
        let offered = if queued {
            Arrival::Served(Held(&released))
        } else {
            Arrival::Empty
        };
        let mut called = false;
        assert!(!listener.advance(now, || {
            called = true;
            offered
        }));
        assert!(called);
        assert!(listener.when_closed::<()>().is_none());
        let polls = Cell::new(0);
        let no_more = || {
            polls.set(polls.get() + 1);
            Arrival::Again
        };
        assert_eq!(released.get(), 0);
        let stop: bool = kani::any();
        if stop {
            assert!(listener.finish());
        } else {
            if queued {
                let soon = UnixTime(kani::any_where(|second| *second <= now.0));
                assert!(!listener.advance(soon, no_more));
                assert!(listener.when_closed::<()>().is_none());
                assert!(!listener.advance(next, no_more));
                assert_eq!(released.get(), 0);
                assert!(listener.when_closed::<()>().is_none());
                assert!(!listener.advance(next, no_more));
                assert_eq!(released.get(), 1);
                assert!(listener.when_closed::<()>().is_none());
            }
            assert!(listener.advance(next, no_more));
        }
        assert_eq!(released.get(), u8::from(queued));
        // A replay cannot inherit an open listener or take a second visitor.
        let mut resumed = listener.when_closed::<()>().unwrap();
        assert!(!resumed.advance(next, || {
            polls.set(polls.get() + 1);
            Arrival::Again
        }));
        assert!(!resumed.finish());
        assert!(!listener.advance(next, no_more));
        assert!(!listener.finish());
        assert_eq!(polls.get(), 0);
        kani::cover!(!queued && !retry && !stop, "idle at startup");
        kani::cover!(queued && !retry && !stop, "visitor waiting at startup");
        kani::cover!(queued && retry && !stop, "retry after a failed accept");
        kani::cover!(queued && stop, "stop with a visitor");
    }
}
