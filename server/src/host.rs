//! The connections, as the server sees them. The clock is not here: whoever runs the server says when
//! a pulse begins, and what time it is then. So a test can hold it by these two alone.

use std::io;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::task::Poll;

pub mod machine;
pub mod who;

/// What brought the game to an end.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    Game,
    Request,
    Interrupted,
}

/// One answer for one arrival. The server can only ask whether it is ready.
pub struct NameReply(Receiver<Option<Vec<u8>>>);

impl NameReply {
    pub fn new(reply: Receiver<Option<Vec<u8>>>) -> Self {
        Self(reply)
    }

    pub(crate) fn poll(&self) -> Poll<Option<Vec<u8>>> {
        match self.0.try_recv() {
            Ok(name) => Poll::Ready(name),
            Err(TryRecvError::Disconnected) => Poll::Ready(None),
            Err(TryRecvError::Empty) => Poll::Pending,
        }
    }
}

pub trait Host {
    type Line: Line;
    type Visitor: who::Visitor;

    /// Take a pending alarm on this host.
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
