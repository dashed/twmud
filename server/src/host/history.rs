//! Host events for the Rust server. Replaying a game uses the same
//! `Server` and an inert host. Neither a listener nor a resolver is opened.

use std::io::{self, Write};
use std::task::Poll;

use game::random::generators::Generators;
use machine::recording::fingerprint;

use super::{Host, Line, Moment, NameReply, Read, who};
use wire::{Seat, Tag};

pub mod branch;
mod replay;
mod watch;
mod wire;

pub(crate) use replay::Returning;
pub use replay::{Difference, Finish, Playback, Step};
pub use wire::{Cut, Recorded};

const ABSENT: u64 = 0;
use machine::recording::host::PRESENT;
const LOST: u64 = 2;
const GONE: u64 = u64::MAX;

const DRAW_STAMP: usize = size_of::<u64>();

/// Preserve the random generators without retaining a growing list of draws.
fn draws(random: &Generators) -> [u8; DRAW_STAMP] {
    let both = random.library.state().chain(random.second.state());
    fingerprint(both.flat_map(u32::to_le_bytes)).to_le_bytes()
}

/// What was offered and how much the client took are separate observations.
fn offered(bytes: &[u8]) -> [u8; 16] {
    let mut stamp = [0; 16];
    stamp[..8].copy_from_slice(&(bytes.len() as u64).to_le_bytes());
    stamp[8..].copy_from_slice(&fingerprint(bytes.iter().copied()).to_le_bytes());
    stamp
}

/// Compare the normal generator state and, only on an exceptional
/// turn, the result of each attempt to install a player's save.
fn check_turn(
    note: &mut impl FnMut(Tag, u64, &[u8]),
    tag: Tag,
    value: u64,
    random: &Generators,
    mut saves: Vec<u8>,
) {
    let state = draws(random);
    if saves.is_empty() {
        note(tag, value, &state);
    } else {
        saves.extend_from_slice(&state);
        note(tag, value, &saves);
    }
}

fn observe(moment: Moment<'_>, mut note: impl FnMut(Tag, u64, &[u8])) {
    match moment {
        Moment::Started(at, random) => note(Tag::Started, at.0 as u64, &draws(random)),
        Moment::BeforeWait(at) => note(Tag::Before, at.0 as u64, &[]),
        Moment::Shown(bytes) => note(Tag::Show, 0, &offered(bytes)),
        Moment::Begin(at) => {
            let n = at.subsec_micros();
            let bytes = n.to_le_bytes();
            note(Tag::Begin, at.as_secs(), if n == 0 { &[] } else { &bytes });
        }
        Moment::Settled(random, saves) => check_turn(&mut note, Tag::Settled, 0, random, saves),
        Moment::Last(random, saves) => check_turn(&mut note, Tag::Last, 0, random, saves),
        Moment::Stop(why) => note(Tag::Stop, why as u64, &[]),
        Moment::Ended(how, random, saves) => {
            let again = how == game::gods::shutdown::End::StartsAgain;
            check_turn(&mut note, Tag::Ended, u64::from(again), random, saves);
        }
    }
}

/// Wrap only a recording. With recording off, the usual host is unchanged.
pub struct Capturing<H> {
    live: H,
    book: Recorded,
    seat: Seat,
}

pub fn record<H: Host>(
    live: H,
    file: impl Write + 'static,
) -> io::Result<(Capturing<H>, Recorded)> {
    let log = Recorded::start(file)?;
    let host = Capturing {
        live,
        book: log.clone(),
        seat: Seat::HOST,
    };
    Ok((host, log))
}

fn arrived<T>(book: &Recorded, tag: Tag, result: &io::Result<Option<(T, Vec<u8>)>>) -> Seat {
    match result {
        Ok(None) => book.note(tag, Seat::HOST, ABSENT, &[]),
        Ok(Some((_, address))) => book.note(tag, Seat::HOST, PRESENT, address),
        Err(why) => book.note(tag, Seat::HOST, LOST, why.to_string().as_bytes()),
    }
}

impl<H: Host> Host for Capturing<H> {
    type Line = Capturing<H::Line>;
    type Visitor = H::Visitor;

    fn alarm(&mut self) -> bool {
        let heard = self.live.alarm();
        if heard {
            self.book.note(Tag::Alarm, Seat::HOST, 0, &[]);
        }
        heard
    }

    fn observes(&mut self, moment: Moment<'_>) {
        observe(moment, |tag, value, bytes| {
            self.book.note(tag, Seat::HOST, value, bytes);
        });
    }

    fn accept_who(&mut self, pass: who::Pass) -> io::Result<Option<(Self::Visitor, Vec<u8>)>> {
        let visitor = self.live.accept_who(pass);
        arrived(&self.book, Tag::Visitor, &visitor);
        visitor
    }

    fn close_who(&mut self, pass: who::Pass) {
        self.book.note(Tag::Close, Seat::HOST, 0, &[]);
        self.live.close_who(pass);
    }

    fn accept(&mut self) -> io::Result<Option<(Self::Line, Vec<u8>)>> {
        let opened = self.live.accept();
        let seat = arrived(&self.book, Tag::Arrival, &opened);
        Ok(opened?.map(|(live, address)| {
            let line = Capturing {
                live,
                book: self.book.clone(),
                seat,
            };
            (line, address)
        }))
    }

    fn lookup(&mut self, address: &[u8]) -> Option<NameReply> {
        let pending = self.live.lookup(address);
        let seat = self
            .book
            .note(Tag::Name, Seat::HOST, u64::from(pending.is_some()), address);
        let pending = pending?;
        let book = self.book.clone();
        Some(NameReply::from_poll(move || {
            let answer = pending.poll();
            match &answer {
                Poll::Pending => book.note(Tag::Reply, seat, ABSENT, &[]),
                Poll::Ready(None) => book.note(Tag::Reply, seat, LOST, &[]),
                Poll::Ready(Some(name)) => book.note(Tag::Reply, seat, PRESENT, name),
            };
            answer
        }))
    }

    fn crashes(&mut self) {
        self.live.crashes();
    }
}

impl<L: Line> Line for Capturing<L> {
    fn acted(&mut self) {
        self.live.acted();
        self.book.note(Tag::Command, self.seat, 0, &[]);
    }

    fn read(&mut self, most: usize) -> Read {
        let got = self.live.read(most);
        let (amount, data) = match &got {
            Read::Bytes(bytes) => (most as u64, bytes.as_slice()),
            Read::Nothing => (most as u64, &[][..]),
            Read::Gone => (GONE, &[][..]),
        };
        self.book.note(Tag::Read, self.seat, amount, data);
        got
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let result = self.live.write(bytes);
        let taken = result.as_ref().map_or(GONE, |&count| count as u64);
        self.book
            .note(Tag::Write, self.seat, taken, &offered(bytes));
        result
    }
}
