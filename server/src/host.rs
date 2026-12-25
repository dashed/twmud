//! What the server takes from the machine while it runs: the time, the beat of its pulses, and the
//! connections. Nothing else here asks the machine for any of it, so a test can hold the server by
//! this alone.

use std::io;

use game::calendar::UnixTime;

pub mod machine;

pub trait Host {
    type Line: Line;

    /// Waits until the next pulse begins, and says when that is. None: the server is to end.
    fn pulse(&mut self) -> Option<UnixTime>;

    /// Somebody who has connected, and from where. The server lets in one in each pulse.
    ///
    /// # Errors
    ///
    /// Nobody can be let in now, such as when too many files are open. Whoever has connected waits.
    fn accept(&mut self) -> io::Result<Option<(Self::Line, Vec<u8>)>>;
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
