//! The connections, as the server sees them. The clock is not here: whoever runs the server says when
//! a pulse begins, and what time it is then. So a test can hold it by these two alone.

use std::io;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::task::Poll;

pub mod history;
pub mod machine;
pub mod who;

use game::calendar::UnixTime;
use game::gods::shutdown::End;
use game::random::generators::Generators;

/// Why the game ended. Each reason has one value in recordings.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u64)]
pub enum Closing {
    Game = 0,
    Request = 1,
    Interrupted = 2,
}

impl Closing {
    pub(crate) fn recorded(value: u64) -> Option<Self> {
        [Self::Game, Self::Request, Self::Interrupted]
            .into_iter()
            .find(|why| *why as u64 == value)
    }
}

/// Moments at which the whole server agrees on the clock or its state.
/// The caller never asks the game to reveal a player's text here.
pub enum Moment<'a> {
    Started(UnixTime, &'a Generators),
    BeforeWait(UnixTime),
    Shown(&'a [u8]),
    Begin(std::time::Duration),
    Settled(&'a Generators, Vec<u8>),
    Last(&'a Generators, Vec<u8>),
    Stop(Closing),
    Ended(End, &'a Generators, Vec<u8>),
}

type Answer = Poll<Option<Vec<u8>>>;

/// One answer for one arrival. The server can only ask whether it is ready.
pub struct NameReply(Box<dyn Fn() -> Answer>);

impl NameReply {
    pub fn new(reply: Receiver<Option<Vec<u8>>>) -> Self {
        Self::from_poll(move || match reply.try_recv() {
            Ok(name) => Poll::Ready(name),
            Err(TryRecvError::Disconnected) => Poll::Ready(None),
            Err(TryRecvError::Empty) => Poll::Pending,
        })
    }

    fn from_poll(poll: impl Fn() -> Answer + 'static) -> Self {
        Self(Box::new(poll))
    }

    pub(crate) fn poll(&self) -> Answer {
        (self.0)()
    }
}

pub trait Host {
    type Line: Line;
    type Visitor: who::Visitor;

    fn observes(&mut self, _: Moment<'_>) {}

    /// Take a pending alarm on this host. A replay has only the ones
    /// that arrived in the recorded game.
    fn alarm(&mut self) -> bool;

    /// A check of the temporary listener before the game waits.
    ///
    /// # Errors
    ///
    /// A failed accept leaves it open for the next pass.
    fn accept_who(&mut self, pass: who::Pass) -> io::Result<Option<(Self::Visitor, Vec<u8>)>>;

    fn close_who(&mut self, pass: who::Pass);

    /// Somebody who has connected, and from where. The server lets in one in each pulse.
    ///
    /// # Errors
    ///
    /// Nobody can be let in now, such as when too many files are open. Whoever has connected waits.
    fn accept(&mut self) -> io::Result<Option<(Self::Line, Vec<u8>)>>;

    /// Asks once without waiting. None if nobody can ask now.
    fn lookup(&mut self, address: &[u8]) -> Option<NameReply>;

    /// The game is broken, and everybody is about to be saved. That may take a minute, and no longer.
    fn crashes(&mut self) {}
}

/// The connection of one client. It ends when this is dropped.
pub trait Line {
    /// One actual game command has returned. A raw read or a menu reply
    /// does not tell us that a player took a turn.
    fn acted(&mut self) {}

    /// What has come, at most so many bytes. It never waits.
    fn read(&mut self, most: usize) -> Read;

    /// Hands over what the client takes now, and says how much that was. It never waits.
    ///
    /// # Errors
    ///
    /// The connection is gone.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    Bytes(Vec<u8>),
    /// Nothing has come since the last time.
    Nothing,
    /// The client has closed the connection, or it broke.
    Gone,
}
