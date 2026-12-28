//! One launcher and one game. Only the launcher starts a conversation.
//! Never wait for the other end in the game loop, even if a large list
//! takes several pulses to write.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use super::To;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request {
    Keep,
    Shed,
    List,
    Change(To),
}

impl Request {
    /// The public client can ask only to see or change time.
    pub fn from_client(words: &str) -> Result<Self, String> {
        let mut words = words.split_whitespace();
        match (words.next(), words.next(), words.next()) {
            (Some("list"), None, None) => Ok(Self::List),
            (Some("undo"), None, None) => Ok(Self::Change(To::Undo)),
            (Some("ago"), Some(seconds), None) => {
                let seconds = seconds.parse().map_err(|_| "not a number of seconds")?;
                Ok(Self::Change(To::Ago(Duration::from_secs(seconds))))
            }
            _ => Err("unknown request".into()),
        }
    }

    fn text(self) -> String {
        match self {
            Self::Keep => "keep".into(),
            Self::Shed => "shed".into(),
            Self::List => "list".into(),
            Self::Change(To::Undo) => "undo".into(),
            Self::Change(To::Ago(age)) => format!("ago {}", age.as_secs()),
        }
    }
}

pub type Reply = Result<String, String>;

/// A label or undo can be replaced when room returns. The input from
/// the beginning of the game, once gone, cannot be recovered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Released {
    Moment,
    History(usize),
}

impl Released {
    pub fn answer(self) -> String {
        match self {
            Self::Moment => String::new(),
            Self::History(n) => n.to_string(),
        }
    }

    pub fn read(text: &str) -> Option<Self> {
        if text.is_empty() {
            Some(Self::Moment)
        } else {
            text.parse().ok().map(Self::History)
        }
    }
}

struct Pipe {
    socket: UnixStream,
    input: Vec<u8>,
    output: Vec<u8>,
}

impl Pipe {
    fn open(socket: UnixStream) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            input: Vec::new(),
            output: Vec::new(),
        })
    }

    fn put(&mut self, text: String) -> io::Result<()> {
        if !self.output.is_empty() || text.contains('\0') || text.len() >= u16::MAX as usize {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.output = text.into_bytes();
        self.output.push(0);
        self.advance()
    }

    fn advance(&mut self) -> io::Result<()> {
        if !self.output.is_empty() {
            match self.socket.write(&self.output) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(done) => {
                    self.output.drain(..done);
                }
                Err(e) if later(&e) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn poll(&mut self) -> io::Result<Option<String>> {
        self.advance()?;
        if !self.output.is_empty() {
            return Ok(None);
        }
        let mut chunk = [0; 4096];
        let n = match self.socket.read(&mut chunk) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => n,
            Err(e) if later(&e) => return Ok(None),
            Err(e) => return Err(e),
        };
        self.input.extend_from_slice(&chunk[..n]);
        if self.input.len() > u16::MAX as usize {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if self.input.last() != Some(&0) {
            return Ok(None);
        }
        self.input.pop();
        String::from_utf8(std::mem::take(&mut self.input))
            .map(Some)
            .map_err(io::Error::other)
    }
}

fn later(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

/// The supervisor keeps this end. A second request cannot overtake the
/// first, or mistake a late reply for its own.
pub struct Remote(Pipe, bool);

impl Remote {
    pub fn pair() -> io::Result<(Self, UnixStream)> {
        let (here, game) = UnixStream::pair()?;
        Ok((Self(Pipe::open(here)?, false), game))
    }

    pub fn ask(&mut self, order: Request) -> io::Result<()> {
        if self.1 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.0.put(order.text())?;
        self.1 = true;
        Ok(())
    }

    pub fn reply(&mut self) -> io::Result<Option<Reply>> {
        if !self.1 {
            return Ok(None);
        }
        let Some(text) = self.0.poll()? else {
            return Ok(None);
        };
        self.1 = false;
        match text.split_once(' ') {
            Some(("ok", result)) => Ok(Some(Ok(result.into()))),
            Some(("no", reason)) => Ok(Some(Err(reason.into()))),
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

/// The game can handle at most one order between two pulses.
pub struct Control(Pipe);

impl Control {
    pub fn inherited() -> io::Result<Self> {
        use std::os::fd::AsFd;
        let socket = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
        socket.peer_addr()?;
        Self::open(socket)
    }

    pub fn open(socket: UnixStream) -> io::Result<Self> {
        Pipe::open(socket).map(Self)
    }

    pub fn poll(&mut self, answer: impl FnOnce(Request) -> Reply) -> io::Result<()> {
        let Some(text) = self.0.poll()? else {
            return Ok(());
        };
        let request = match text.as_str() {
            "keep" => Ok(Request::Keep),
            "shed" => Ok(Request::Shed),
            _ => Request::from_client(&text),
        };
        self.0.put(match request.and_then(answer) {
            Ok(text) => format!("ok {text}"),
            Err(text) => format!("no {text}"),
        })
    }
}
