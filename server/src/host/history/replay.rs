use std::io;
use std::task::Poll;

use game::calendar::UnixTime;
use game::gods::shutdown::End;

use super::watch::Window;
use super::{ABSENT, Cut, GONE, Host, LOST, Line, Moment, NameReply, PRESENT, Read, Seat, Tag};
use super::{observe, offered, who, wire::ReadBack};
use crate::options::Options;
use crate::server::Server;

/// Only a replay resumed between whole turns can change the host.
pub(crate) struct Returning(());

struct Past {
    book: ReadBack,
    seat: Seat,
    showing: Window,
}

// The visitor has one possible reply. The actual bytes are checked at
// Moment::Shown, before they can be handed to any visitor.
struct Visitor;

impl who::Visitor for Visitor {
    fn send(&mut self, _: &[u8]) {}
}

impl Past {
    fn arrived(&self, tag: Tag) -> io::Result<Option<(Seat, Vec<u8>)>> {
        match self.book.take(tag, Seat::HOST) {
            Some((_, ABSENT, data)) if data.is_empty() => Ok(None),
            Some((seat, PRESENT, address)) => Ok(Some((seat, address))),
            Some((_, LOST, detail)) => Err(io::Error::other(
                String::from_utf8_lossy(&detail).into_owned(),
            )),
            _ => {
                self.book.fail("invalid arrival");
                Ok(None)
            }
        }
    }
}

impl Host for Past {
    type Line = Self;
    type Visitor = Visitor;

    fn alarm(&mut self) -> bool {
        if !matches!(self.book.peek(), Ok((Tag::Alarm, _))) {
            return false;
        }
        self.book.compare(Tag::Alarm, Seat::HOST, 0, &[]);
        self.book.status().is_ok()
    }

    fn observes(&mut self, moment: Moment<'_>) {
        observe(moment, |tag, value, data| {
            self.book.compare(tag, Seat::HOST, value, data);
        });
    }

    fn accept_who(&mut self, _: who::Pass) -> io::Result<Option<(Visitor, Vec<u8>)>> {
        Ok(self
            .arrived(Tag::Visitor)?
            .map(|(_, address)| (Visitor, address)))
    }

    fn close_who(&mut self, _: who::Pass) {
        self.book.compare(Tag::Close, Seat::HOST, 0, &[]);
    }

    fn accept(&mut self) -> io::Result<Option<(Self, Vec<u8>)>> {
        Ok(self.arrived(Tag::Arrival)?.map(|(seat, address)| {
            (
                Self {
                    seat,
                    showing: self.showing.opened(),
                    book: self.book.clone(),
                },
                address,
            )
        }))
    }

    fn lookup(&mut self, address: &[u8]) -> Option<NameReply> {
        let (seat, available, asked) = self.book.take(Tag::Name, Seat::HOST)?;
        if address != asked || available > 1 {
            self.book.fail("a different name was requested");
            return None;
        }
        if available == 0 {
            return None;
        }
        let book = self.book.clone();
        Some(NameReply::from_poll(move || {
            match book.take(Tag::Reply, seat) {
                Some((_, ABSENT, data)) if data.is_empty() => Poll::Pending,
                Some((_, LOST, data)) if data.is_empty() => Poll::Ready(None),
                Some((_, PRESENT, name)) => Poll::Ready(Some(name)),
                _ => {
                    book.fail("invalid name reply");
                    Poll::Ready(None)
                }
            }
        }))
    }
}

impl Line for Past {
    fn acted(&mut self) {
        self.book.compare(Tag::Command, self.seat, 0, &[]);
    }

    fn read(&mut self, most: usize) -> Read {
        match self.book.take(Tag::Read, self.seat) {
            Some((_, GONE, data)) if data.is_empty() => Read::Gone,
            Some((_, size, data)) if size == most as u64 && data.len() <= most => {
                if data.is_empty() {
                    Read::Nothing
                } else {
                    Read::Bytes(data)
                }
            }
            _ => {
                self.book.fail("a different read was requested");
                Read::Nothing
            }
        }
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some((_, taken, stamp)) = self.book.take(Tag::Write, self.seat)
            && stamp == offered(bytes)
        {
            if taken == GONE {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if taken <= bytes.len() as u64 {
                self.showing.sent(&bytes[..taken as usize]);
                return Ok(taken as usize);
            }
        }
        self.book.fail("the game wrote something else");
        Ok(0)
    }
}

/// The only game here is the one built on the caller's separate copy of
/// the starting world. The clock comes from the stream and never sleeps.
pub struct Playback {
    server: Server<Past>,
    book: ReadBack,
}

/// Reaching the point where a branch was put aside must not cause
/// shutdown, a logout, an auction settlement or an extra save.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finish {
    Ended(End),
    Parked(Cut),
}

/// As in replay_ends, the acknowledgement includes the pulse at which
/// play differed. A recording that cannot be opened is at pulse zero.
#[derive(Debug)]
pub struct Difference {
    pulse: u64,
    detail: String,
}

impl From<String> for Difference {
    fn from(detail: String) -> Self {
        Self { pulse: 0, detail }
    }
}

impl std::fmt::Display for Difference {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "diverged {} {}", self.pulse, self.detail)
    }
}

pub enum Step {
    Settled(Cut),
    Stopping,
    Ended(Finish),
}

impl Playback {
    pub fn start(file: impl io::Read + 'static, options: &Options<()>) -> Result<Self, String> {
        Self::begin(file, options, Window::default())
    }

    /// Show only bytes accepted by the original clients.
    pub fn watch(
        file: impl io::Read + 'static,
        options: &Options<()>,
        viewer: impl io::Write + 'static,
    ) -> Result<Self, String> {
        Self::begin(file, options, Window::watch(viewer))
    }

    fn begin(
        file: impl io::Read + 'static,
        options: &Options<()>,
        showing: Window,
    ) -> Result<Self, String> {
        let book = ReadBack::open(file)?;
        let (Tag::Started, start) = book.peek()? else {
            return Err("the recording has no starting clock".into());
        };
        showing.starts(start);
        let host = Past {
            showing,
            book: book.clone(),
            seat: Seat::HOST,
        };
        let now = UnixTime(start as i64);
        let server = Server::begin(host, options, now)?;
        book.status()?;
        Ok(Self { server, book })
    }

    pub fn cut(&self) -> Result<Cut, String> {
        self.book.cut()
    }

    pub fn step(&mut self) -> Result<Step, String> {
        match self.book.peek()? {
            (Tag::Before, now) if !self.server.is_over() => {
                self.server.before_wait(UnixTime(now as i64));
                let at = self.book.next_pulse()?;
                self.server.host.showing.begins(at);
                self.server.pulse_at(at);
                self.book.status()?;
                if self.server.is_over() {
                    Ok(Step::Stopping)
                } else {
                    self.cut().map(Step::Settled)
                }
            }
            (Tag::Stop, value) => {
                let why = crate::host::Closing::recorded(value).ok_or("unknown stop reason")?;
                let ended = self.server.ends(why);
                self.book.finished()?;
                Ok(Step::Ended(Finish::Ended(ended)))
            }
            (Tag::Parked, _) => {
                let here = self.cut()?;
                self.book
                    .compare(Tag::Parked, Seat::HOST, here.pulses(), &[]);
                self.book.finished()?;
                Ok(Step::Ended(Finish::Parked(here)))
            }
            _ => Err("the game ended at another pulse".into()),
        }
    }

    fn through(&mut self, pulses: u64) -> Result<(), String> {
        while self.cut()?.pulses() < pulses {
            // Leave shutdown and a parked ending for a later finish.
            if matches!(self.book.peek()?.0, Tag::Stop | Tag::Parked)
                || !matches!(self.step()?, Step::Settled(_))
            {
                return Err("the game ended before the chosen turn".into());
            }
        }
        Ok(())
    }

    /// Pause before the first host operation of this pulse. At a stop
    /// the world is still running and shutdown saves have not run.
    pub fn before(&mut self, pulse: std::num::NonZeroU64) -> Result<(), Difference> {
        self.pause(pulse).map_err(|why| self.difference(why))
    }

    fn difference(&self, detail: String) -> Difference {
        Difference {
            pulse: self.book.pulse(),
            detail,
        }
    }

    fn pause(&mut self, pulse: std::num::NonZeroU64) -> Result<(), String> {
        let target = pulse.get() - 1;
        self.through(target)?;
        if self.cut()?.pulses() != target || self.book.peek()?.0 != Tag::Before {
            return Err("that pulse is not in this recording".into());
        }
        Ok(())
    }

    /// Stop exactly between pulses. Never run shutdown saves for a
    /// checkpoint, and never trust a recording that stops too soon.
    pub fn to(&mut self, target: Cut) -> Result<(), String> {
        self.through(target.pulses())?;
        if self.cut()? != target {
            return Err("the recording does not reach that boundary".into());
        }
        Ok(())
    }

    pub(super) fn resume<H: Host>(
        self,
        at: Cut,
        host: H,
        mut link: impl FnMut(Seat, game::client::PartialWrite) -> Result<H::Line, String>,
    ) -> Result<Server<H>, String> {
        if self.cut()? != at {
            return Err("the chosen turn was not reached".into());
        }
        self.server
            .resume(Returning(()), host, |past, tail| link(past.seat, tail))
    }

    pub fn finish(mut self) -> Result<Finish, Difference> {
        loop {
            if let Step::Ended(ended) = self.step().map_err(|why| self.difference(why))? {
                return Ok(ended);
            }
        }
    }
}
