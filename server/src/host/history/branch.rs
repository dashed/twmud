//! Prepare an independent game from the same complete starting files.
//! The live game owns every connection through the entire replay. Only a
//! successful directory exchange transfers play. No process is forked.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::rc::{Rc, Weak};
use std::time::Duration;

use game::calendar::UnixTime;
use game::client::{Client, PartialWrite, Standing};
use game::gods::shutdown::End;
use game::pulse::recording::{Budget, Claim, Present};
use machine::install::timeline::{Candidate, Origin, Part};
use machine::recording::{
    Exchanged, To,
    launch::History,
    operator::{Control, Released, Request},
};

use super::{Capturing, Cut, Host, Line, NameReply, Playback, Read, Recorded, Seat, record, who};
use crate::host::machine::{Clock, Running, drive, seconds};
use crate::options::Options;
use crate::server::Server;

type Contact<L> = RefCell<Option<Wire<L>>>;

/// A short write belongs to this physical connection, even if the
/// next thing it hears is from the host or a different game.
struct Wire<L> {
    line: L,
    notice: Client,
}

impl<L: Line> Wire<L> {
    fn announce(held: Rc<Contact<L>>, text: &str, due: &mut Vec<Weak<Contact<L>>>) {
        let mut link = held.borrow_mut();
        let Some(client) = link.as_mut() else {
            return;
        };
        if client.notice.backlog().saturating_add(text.len()) > Client::MOST_UNREAD {
            *link = None;
            return;
        }
        client.notice.tell(text.as_bytes());
        let contact = Rc::downgrade(&held);
        if Self::waiting(&mut link, false) && !due.iter().any(|old| old.ptr_eq(&contact)) {
            due.push(contact);
        }
    }

    /// The timeout counts pulses, never orders. A parked line
    /// keeps no game or client alive just to receive a notice.
    fn waiting(held: &mut Option<Self>, pulse: bool) -> bool {
        let Some(client) = held.as_mut() else {
            return false;
        };
        if crate::server::reminder(&mut client.line, &mut client.notice) {
            if !pulse && client.notice.is_behind() {
                return true;
            }
            match client.notice.standing() {
                Standing::UpToDate => return false,
                Standing::Behind(_) => return true,
                Standing::GivenUp => {}
            }
        }
        *held = None;
        false
    }
}

/// While the old present is parked it must neither read nor close a line
/// active in the new present. A real disconnect, however, applies to both.
struct Link<L> {
    held: Rc<Contact<L>>,
    active: Rc<Cell<bool>>,
    tail: PartialWrite,
}

impl<L> Link<L> {
    fn park(&mut self, unread: &[u8]) {
        let mut held = self.held.borrow_mut();
        if let Some(client) = held.as_mut()
            && !self.tail.hand_over(unread, &mut client.notice)
        {
            *held = None;
        }
    }
}

impl<L> Drop for Link<L> {
    fn drop(&mut self) {
        if self.active.get() {
            drop(self.held.borrow_mut().take());
        }
    }
}

impl<L: Line> Line for Link<L> {
    fn read(&mut self, most: usize) -> Read {
        self.held
            .borrow_mut()
            .as_mut()
            .map_or(Read::Gone, |client| client.line.read(most))
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut held = self.held.borrow_mut();
        let client = held.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        self.tail
            .offer(&client.notice, bytes, |part| client.line.write(part))
    }

    fn acted(&mut self) {
        if let Some(client) = self.held.borrow_mut().as_mut() {
            client.line.acted();
        }
    }
}

struct Listening<H> {
    host: Rc<RefCell<H>>,
    active: Rc<Cell<bool>>,
}

impl<H: Host> Host for Listening<H> {
    type Line = Link<H::Line>;
    type Visitor = H::Visitor;

    fn alarm(&mut self) -> bool {
        self.host.borrow_mut().alarm()
    }

    fn accept_who(&mut self, pass: who::Pass) -> io::Result<Option<(Self::Visitor, Vec<u8>)>> {
        self.host.borrow_mut().accept_who(pass)
    }

    fn close_who(&mut self, pass: who::Pass) {
        self.host.borrow_mut().close_who(pass);
    }

    fn accept(&mut self) -> io::Result<Option<(Self::Line, Vec<u8>)>> {
        let opened = self.host.borrow_mut().accept()?;
        Ok(opened.map(|(line, address)| {
            let client = Link {
                tail: PartialWrite::default(),
                held: Rc::new(RefCell::new(Some(Wire {
                    line,
                    notice: Client::default(),
                }))),
                active: Rc::clone(&self.active),
            };
            (client, address)
        }))
    }

    fn lookup(&mut self, address: &[u8]) -> Option<NameReply> {
        self.host.borrow_mut().lookup(address)
    }

    fn crashes(&mut self) {
        self.host.borrow_mut().crashes();
    }
}

/// Each flush ends at a block boundary. A rewind shares all prior
/// blocks and starts appending to a separate list.
struct Block {
    _held: Claim,
    bytes: Vec<u8>,
}

#[derive(Clone)]
struct Memory {
    room: Budget,
    blocks: Rc<RefCell<Vec<Rc<Block>>>>,
}

impl Write for Memory {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        let held = self
            .room
            .claim(bytes.len())
            .ok_or_else(|| io::Error::other("no room for another turn in the rewind history"))?;
        let mut data = Vec::new();
        data.try_reserve_exact(bytes.len())
            .map_err(io::Error::other)?;
        data.extend_from_slice(bytes);
        let mut blocks = self.blocks.borrow_mut();
        blocks.try_reserve(1).map_err(io::Error::other)?;
        blocks.push(Rc::new(Block {
            _held: held,
            bytes: data,
        }));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Memory {
    fn empty(bytes: usize) -> Self {
        Self {
            room: Budget::new(bytes),
            blocks: Rc::default(),
        }
    }

    fn prefix(&self, cut: Cut) -> Result<Self, String> {
        let mut count = usize::try_from(cut.bytes()).map_err(|why| why.to_string())?;
        let mut kept = Vec::new();
        for block in self.blocks.borrow().iter() {
            count = count
                .checked_sub(block.bytes.len())
                .ok_or("that moment splits a recorded event")?;
            kept.try_reserve(1).map_err(|why| why.to_string())?;
            kept.push(Rc::clone(block));
            if count == 0 {
                return Ok(Self {
                    room: self.room.clone(),
                    blocks: Rc::new(RefCell::new(kept)),
                });
            }
        }
        Err("the recording ended before the chosen turn".into())
    }

    fn read(&self) -> Pages {
        Pages {
            at: 0,
            offset: 0,
            tape: self.clone(),
        }
    }
}

struct Pages {
    at: usize,
    offset: usize,
    tape: Memory,
}

impl io::Read for Pages {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let blocks = self.tape.blocks.borrow();
        let Some(block) = blocks.get(self.at) else {
            return Ok(0);
        };
        let rest = &block.bytes[self.offset..];
        let n = buffer.len().min(rest.len());
        buffer[..n].copy_from_slice(&rest[..n]);
        self.offset += n;
        if self.offset == block.bytes.len() {
            self.at += 1;
            self.offset = 0;
        }
        Ok(n)
    }
}

pub type Prefix = Box<dyn io::Read>;

#[derive(Clone)]
enum Tape {
    Memory(Memory),
    Archive(Rc<RefCell<Part>>),
}

impl Write for Tape {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Self::Memory(blocks) => blocks.write(bytes),
            Self::Archive(archive) => archive.borrow_mut().write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Memory(blocks) => blocks.flush(),
            Self::Archive(archive) => archive.borrow_mut().flush(),
        }
    }
}

impl Tape {
    fn prefix(&self, at: Cut) -> Result<Self, String> {
        match self {
            Self::Memory(blocks) => Ok(Self::Memory(blocks.prefix(at)?)),
            Self::Archive(archive) => {
                let fresh = archive
                    .borrow()
                    .prefix(at.bytes())
                    .map_err(|why| why.to_string())?;
                Ok(Self::Archive(Rc::new(RefCell::new(fresh))))
            }
        }
    }

    fn read(&self) -> Result<Prefix, String> {
        match self {
            Self::Memory(blocks) => Ok(Box::new(blocks.read())),
            Self::Archive(archive) => Ok(Box::new(
                archive.borrow().open().map_err(|why| why.to_string())?,
            )),
        }
    }

    /// A replay has already prepared its copy. An undo resumes another
    /// part and must take a fresh prefix, excluding its final marker.
    fn ready(&self, at: Cut) -> Result<Option<Part>, String> {
        if let Self::Archive(archive) = self
            && !archive.borrow().pending()
        {
            return archive
                .borrow()
                .prefix(at.bytes())
                .map(Some)
                .map_err(|why| why.to_string());
        }
        Ok(None)
    }

    fn publish(&self, prepared: Option<Part>) -> io::Result<()> {
        if let Self::Archive(archive) = self {
            let mut active = archive.borrow_mut();
            if let Some(copy) = prepared {
                *active = copy;
            }
            return active.publish();
        }
        Ok(())
    }

    fn parked(&self, at: Cut) -> io::Result<()> {
        if let Self::Archive(archive) = self {
            return archive.borrow_mut().parked(at.bytes(), at.marker());
        }
        Ok(())
    }
}

/// All four results are about a switch that has already happened.
#[must_use]
pub struct Changed {
    pub files: Exchanged,
    pub previous: io::Result<()>,
    pub current: io::Result<()>,
}

/// A label is specific to one retained moment of one game, even if a
/// different branch reaches the same pulse and the same byte count.
#[derive(Clone)]
pub struct When(Rc<()>, Cut);

impl When {
    pub fn cut(&self) -> Cut {
        self.1
    }
}

struct Snapshot<L> {
    when: When,
    at: Cut,
    clock: Duration,
    contacts: BTreeMap<Seat, (Weak<Contact<L>>, PartialWrite)>,
}

struct Playing<H: Host> {
    folder: machine::install::timeline::Folder,
    server: Server<Capturing<Listening<H>>>,
    tape: Tape,
    clock: Duration,
}

/// A reminder is sent by the host after it has moved the game and
/// its files together. These messages are outside the played commands.
struct Switched<L> {
    receipt: Exchanged,
    old: (Tape, Cut),
    live: (Tape, Option<Part>),
    previous: Vec<Rc<Contact<L>>>,
    entered: Vec<Rc<Contact<L>>>,
    message: String,
}

impl<L: Line> Switched<L> {
    fn announce(self, due: &mut Vec<Weak<Contact<L>>>) -> Changed {
        let previous = self.old.0.parked(self.old.1);
        let current = self.live.0.publish(self.live.1);
        let late = format!("\r\n*** {} ***\r\n", machine::recording::TOO_LATE);
        // The game put aside still owns its later arrivals. As in
        // freeze, warn them, then leave the line alone until undo.
        for older in self.previous {
            if !self.entered.iter().any(|kept| Rc::ptr_eq(kept, &older)) {
                Wire::announce(older, &late, due);
            }
        }
        let text = format!("\r\n*** {} ***\r\n", self.message);
        for entered in self.entered {
            Wire::announce(entered, &text, due);
        }
        Changed {
            files: self.receipt,
            previous,
            current,
        }
    }
}

fn since(at: UnixTime) -> Duration {
    Duration::from_secs(at.0.max(0) as u64)
}

impl<H: Host> Playing<H> {
    fn publish(
        from: &mut Self,
        to: &mut Self,
        prepared: Option<Candidate>,
    ) -> Result<Switched<H::Line>, String> {
        let before = from.server.host.book.cut()?;
        let after = to.server.host.book.cut()?;
        let old = (from.tape.clone(), before);
        let live = (to.tape.clone(), to.tape.ready(after)?);
        let previous = from
            .server
            .lines_at_rest()?
            .map(|one| Rc::clone(&one.live.held))
            .collect();
        let entered = to
            .server
            .lines_at_rest()?
            .map(|one| Rc::clone(&one.live.held))
            .collect();
        let elapsed = from.clock.saturating_sub(to.clock);
        let change = if prepared.is_some() {
            To::Ago(elapsed)
        } else {
            To::Undo
        };
        let message = change.players(elapsed);
        let exchanged = from
            .server
            .game
            .files
            .exchange(
                &mut to.server.game.files,
                &from.folder,
                &to.folder,
                prepared.map(|copy| (copy, seconds(from.clock))),
            )
            .map_err(|why| why.to_string())?;
        // Nothing moves to the wire on a failed publication.
        from.server
            .pass_on_messages(|line, unread| line.live.park(unread));
        from.server.host.live.active.set(false);
        to.server.host.live.active.set(true);
        Ok(Switched {
            receipt: exchanged,
            old,
            live,
            previous,
            entered,
            message,
        })
    }
}

/// The caller supplies the clocks. Every reconstructed game runs
/// from the same first files, frozen before the original boot.
pub struct Turns<H: Host> {
    host: Rc<RefCell<H>>,
    first: Options<()>,
    origin: Origin,
    games: Present<Playing<H>>,
    retained: Vec<Snapshot<H::Line>>,
    /// One queue per physical contact, including later arrivals
    /// that will hear the game again only after an undo.
    due: Vec<Weak<Contact<H::Line>>>,
    since: usize,
    orders_started: bool,
}

impl<H: Host> Turns<H> {
    pub fn capture(
        host: H,
        first: Options<()>,
        start: UnixTime,
        history: History,
    ) -> Result<Self, String> {
        let tape = match history {
            History::Memory(bytes) => Tape::Memory(Memory::empty(bytes.get())),
            History::Archive(path) => {
                let file = crate::files::new_recording(&path)?;
                Tape::Archive(Rc::new(RefCell::new(file)))
            }
        };
        let host = Rc::new(RefCell::new(host));
        let live = Listening {
            host: Rc::clone(&host),
            active: Rc::new(Cell::new(true)),
        };
        let (recorder, progress) = record(live, tape.clone()).map_err(|why| why.to_string())?;
        let folder =
            machine::install::timeline::Folder::hold(&first.lib).map_err(|why| why.to_string())?;
        let origin = Origin::capture(&first.lib).map_err(|why| why.to_string())?;
        let game = Server::begin(recorder, &first, start)?;
        progress.status()?;
        Ok(Self {
            host,
            first,
            origin,
            games: Present::first(Playing {
                folder,
                server: game,
                tape,
                clock: since(start),
            }),
            retained: Vec::new(),
            due: Vec::new(),
            since: 0,
            orders_started: false,
        })
    }

    pub fn clock(&self) -> UnixTime {
        seconds(self.games.now().clock)
    }

    pub fn pulse(&mut self, before: UnixTime, now: Duration) {
        let here = self.games.play();
        if here.server.is_over() {
            return;
        }
        here.server.before_wait(before);
        self.advance(now);
    }

    fn advance(&mut self, now: Duration) {
        self.due.retain(|one| {
            one.upgrade()
                .is_some_and(|held| Wire::waiting(&mut held.borrow_mut(), true))
        });
        let here = self.games.play();
        here.server.pulse_at(now);
        here.clock = now;
        if here.server.host.book.stopped() {
            let _ = self.let_go_of_history("recording stopped");
        }
    }

    /// Keep a full input prefix until nothing can use it again. The
    /// supervisor asks for this last, after all moments and the undo.
    /// A failed in-memory recording already made every mark unusable.
    fn let_go_of_history(&mut self, why: &'static str) -> Option<usize> {
        let here = self.games.now();
        let Tape::Memory(tape) = &here.tape else {
            return None;
        };
        let held = std::mem::take(&mut *tape.blocks.borrow_mut());
        if held.is_empty() {
            return None;
        }
        let room = tape.room.clone();
        here.server.host.book.stop(why);
        self.retained.clear();
        self.since = 0;
        self.games.discard_undo();
        Some(room.release(held))
    }

    /// A loss of the history must be visible to the caller. Playing and
    /// saving the ordinary game never depend on the recorder.
    pub fn bytes_left(&self) -> Result<Option<usize>, String> {
        let playing = self.games.now();
        playing.server.host.book.status()?;
        Ok(match &playing.tape {
            Tape::Memory(blocks) => Some(blocks.room.left()),
            Tape::Archive(_) => None,
        })
    }

    pub fn keep(&mut self) -> Result<When, String> {
        let current = self.games.now();
        let at = current.server.host.book.cut()?;
        if self.retained.last().is_some_and(|last| last.at == at) {
            return Err("this turn is already kept".into());
        }
        let contacts = current
            .server
            .lines_at_rest()?
            .map(|connection| {
                let line = &connection.live;
                (
                    connection.seat,
                    (Rc::downgrade(&line.held), line.tail.returning()),
                )
            })
            .collect();
        let when = When(Rc::new(()), at);
        self.retained.push(Snapshot {
            when: when.clone(),
            at,
            clock: current.clock,
            contacts,
        });
        self.thin();
        Ok(when)
    }

    fn times(&self) -> Vec<Duration> {
        self.retained.iter().map(|one| one.clock).collect()
    }

    pub fn nearest(&self, ago: Duration) -> Result<When, String> {
        let i = machine::recording::nearest(&self.times(), self.games.now().clock, ago)?;
        Ok(self.retained[i].when.clone())
    }

    fn thin(&mut self) {
        let times = self.times();
        for index in machine::recording::crowded(&times, self.games.now().clock)
            .into_iter()
            .rev()
        {
            self.discard(index);
        }
    }

    fn discard(&mut self, index: usize) {
        self.retained.remove(index);
        if index < self.since {
            self.since -= 1;
        }
    }

    /// As in the original supervisor, discard moments oldest first,
    /// then the undo. Neither operation removes a former present's files.
    pub fn discard_oldest(&mut self) -> bool {
        if self.retained.is_empty() {
            return self.games.discard_undo();
        }
        self.discard(0);
        true
    }

    pub fn rewind(&mut self, when: &When) -> Result<Changed, String> {
        let i = self
            .retained
            .iter()
            .position(|mark| Rc::ptr_eq(&mark.when.0, &when.0))
            .ok_or("that moment is no longer available")?;
        let snapshot = &self.retained[i];
        let mut options = self.first.clone();
        let prepared = self.origin.prepare().map_err(|why| why.to_string())?;
        options.lib = prepared.path().to_owned();
        let old = std::iter::once(self.games.now()).chain(self.games.before());
        for existing in old {
            existing
                .server
                .game
                .files
                .separate(&options.lib)
                .map_err(|why| why.to_string())?;
        }

        // Every fallible reconstruction step operates on the new copy.
        // The labels that survive a switch are on both timelines.
        let tape = self.games.now().tape.prefix(snapshot.at)?;
        let mut playback = Playback::start(tape.read()?, &options)?;
        playback.to(snapshot.at)?;
        let book = Recorded::resume(tape.clone(), snapshot.at);
        let active = Rc::new(Cell::new(false));
        let live = Listening {
            host: Rc::clone(&self.host),
            active: Rc::clone(&active),
        };
        let recorder = Capturing {
            live,
            book: book.clone(),
            seat: Seat::HOST,
        };
        let mut contacts = snapshot.contacts.clone();
        let game = playback.resume(snapshot.at, recorder, |seat| {
            let (old, tail) = contacts.remove(&seat).ok_or("a connection was not there")?;
            let held = old.upgrade().unwrap_or_default();
            let live = Link {
                held,
                tail,
                active: Rc::clone(&active),
            };
            Ok(Capturing {
                live,
                book: book.clone(),
                seat,
            })
        })?;
        if !contacts.is_empty() {
            return Err("a recorded connection is missing".into());
        }
        let next = Playing {
            folder: prepared.folder(),
            server: game,
            tape,
            clock: snapshot.clock,
        };
        let exchanged = self
            .games
            .rewind(next, |from, to| Playing::publish(from, to, Some(prepared)))?;
        self.retained.truncate(i);
        self.since = self.retained.len();
        Ok(exchanged.announce(&mut self.due))
    }

    pub fn undo(&mut self) -> Result<Option<Changed>, String> {
        let done = self
            .games
            .undo(|from, to| Playing::publish(from, to, None))?;
        if done.is_some() {
            self.retained.truncate(self.since);
        }
        Ok(done.map(|change| change.announce(&mut self.due)))
    }

    /// The caller can check the final stream without writing any files.
    pub fn finish(mut self, why: crate::host::Closing) -> (End, Result<Prefix, String>) {
        let active = self.games.play();
        let end = active.server.ends(why);
        let result = active
            .server
            .host
            .book
            .finished()
            .and_then(|()| active.tape.read());
        (end, result)
    }
}

impl Changed {
    /// Publication cannot be undone by returning a flush error. Report
    /// the change, then all the outstanding filesystem problems with it.
    fn report(self, mut response: String) -> String {
        use std::fmt::Write as _;
        for (what, done) in [
            ("the live files", self.files.published),
            ("the files put aside", self.files.parked),
            ("the previous recording", self.previous),
            ("the new recording", self.current),
        ] {
            if let Err(why) = done {
                let _ = write!(response, "\ncould not finish {what}: {why}");
            }
        }
        response
    }
}

impl<H: Host> Turns<H> {
    /// Between pulses, after all commands in the last pulse took effect.
    /// Even a lost acknowledgement cannot keep the old clock in charge.
    pub fn take_order(
        &mut self,
        control: &mut Control,
        moved: impl FnOnce(Duration),
    ) -> io::Result<()> {
        // The supervisor queues its first copy before launch. The
        // visitor can still own the listener after a complete pulse.
        // Leave that request queued until the first resumable turn.
        if !self.orders_started {
            if self.games.now().server.ready_to_resume().is_err() {
                return Ok(());
            }
            self.orders_started = true;
        }
        control.poll(|request| match request {
            Request::Keep => self.keep().map(|_| String::new()),
            Request::Shed if self.discard_oldest() => Ok(Released::Moment.answer()),
            Request::Shed => self
                .let_go_of_history("the memory ceiling ended rewinding for this game")
                .map(|bytes| Released::History(bytes).answer())
                .ok_or_else(|| "no copies left".into()),
            Request::List => {
                let _ = self.bytes_left()?;
                Ok(self.describe())
            }
            Request::Change(to) => {
                let was = self.games.now().clock;
                let changed = match to {
                    To::Undo => self.undo()?.ok_or("there is no rewind to undo")?,
                    To::Ago(ago) => self.rewind(&self.nearest(ago)?)?,
                };
                moved(self.games.now().clock);
                let elapsed = was.saturating_sub(self.games.now().clock);
                Ok(changed.report(to.supervisor(elapsed)))
            }
        })
    }

    fn describe(&self) -> String {
        use std::fmt::Write as _;
        let mut text = machine::recording::heading(self.retained.len());
        let now = self.games.now().clock;
        for stamp in self.times().into_iter().rev() {
            let age = machine::recording::format_ago(now.saturating_sub(stamp));
            let _ = writeln!(text, "{age:>14} ago");
        }
        if self.games.before().is_some() {
            text.push_str("  undo last rewind\n");
        }
        text
    }
}

struct Controlled<H: Host> {
    game: Turns<H>,
    control: Option<Control>,
}

impl<H: Host> Running for Controlled<H> {
    fn live(&mut self) -> &mut Server<impl Host> {
        &mut self.game.games.play().server
    }

    fn between(&mut self, clock: &mut Clock) {
        if let Some(control) = &mut self.control
            && let Err(error) = self.game.take_order(control, |at| clock.resumes(at))
        {
            let _ = writeln!(io::stderr(), "time travel stopped: {error}");
            self.control = None;
        }
    }

    fn advance(&mut self, now: Duration) {
        self.game.advance(now);
    }
}

impl<H: Host> Turns<H> {
    pub fn plays(self, control: Control, clock: Clock, patience: Duration) -> Result<End, String> {
        drive(
            Controlled {
                game: self,
                control: Some(control),
            },
            clock,
            patience,
        )
    }
}
