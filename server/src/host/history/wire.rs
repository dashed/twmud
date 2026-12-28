//! A single writer or reader. No frame is a continuation by itself.
//! Keep the first error. Later successful I/O cannot complete that history.

use std::cell::RefCell;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::rc::Rc;

use game::client::Client;
use game::pulse::recording::{Boundary, Event, Order};
use machine::recording::Format;

// Explicit tags are part of the format. A line number is its opening
// event within this part. The time of a moment is a signed Unix second.
macro_rules! tags {
    ($($tag:ident = $code:literal),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub(super) enum Tag { $($tag = $code),+ }

        impl Tag {
            fn parse(code: u8) -> io::Result<Self> {
                match code {
                    $($code => Ok(Self::$tag),)+
                    _ => Err(invalid("unknown host event")),
                }
            }
        }
    };
}

tags! {
    Started = b'S', Before = b'B', Begin = b'P', Settled = b'F', Last = b'L', Stop = b'X', Ended = b'E',
    Visitor = b'V', Show = b'W', Close = b'C', Arrival = b'A', Name = b'N', Reply = b'H',
    Read = b'R', Write = b'O', Command = b'D', Alarm = b'!',
}

impl Tag {
    fn event(self) -> Event {
        match self {
            Tag::Started => Event::Start,
            Tag::Before => Event::BeforeWait,
            Tag::Begin => Event::Begin,
            Tag::Settled => Event::Settled,
            Tag::Last => Event::Last,
            Tag::Stop => Event::Stop,
            Tag::Ended => Event::Ended,
            Tag::Command => Event::Command,
            Tag::Alarm
            | Tag::Visitor
            | Tag::Show
            | Tag::Close
            | Tag::Arrival
            | Tag::Name
            | Tag::Reply
            | Tag::Read
            | Tag::Write => Event::Host,
        }
    }

    fn seals(self) -> bool {
        matches!(
            self,
            Self::Started | Self::Settled | Self::Last | Self::Ended
        )
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Line(u64);

impl Line {
    pub(super) const HOST: Self = Self(0);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    at: Boundary,
    bytes: u64,
}

impl Cut {
    pub fn pulses(self) -> u64 {
        self.at.pulses()
    }

    pub fn bytes(self) -> u64 {
        self.bytes
    }
}

struct Stream<T> {
    file: T,
    order: Order,
    at: u64,
    failed: Option<String>,
}

// Ordinal, tag, opening, value and length.
const PREFIX: u64 = 8 + 1 + 8 + 8 + 4;

impl<T> Stream<T> {
    fn new(file: T) -> Self {
        Self {
            file,
            order: Order::default(),
            at: Format::HostV1.magic().len() as u64,
            failed: None,
        }
    }

    fn fail(&mut self, detail: impl std::fmt::Display) {
        if self.failed.is_none() {
            self.failed = Some(format!(
                "recording event {}: {detail}",
                self.order.next_event()
            ));
        }
    }

    fn status(&self) -> Result<(), String> {
        match &self.failed {
            Some(problem) => Err(problem.clone()),
            None => Ok(()),
        }
    }

    fn cut(&self) -> Result<Cut, String> {
        self.status()?;
        let at = self.order.boundary().ok_or("not between pulses")?;
        Ok(Cut { at, bytes: self.at })
    }

    fn accept(&mut self, ordinal: u64, tag: Tag, len: usize) -> io::Result<()> {
        self.order = self
            .order
            .after(ordinal, tag.event())
            .ok_or_else(|| invalid("event out of order"))?;
        self.at = self
            .at
            .checked_add(PREFIX + len as u64)
            .ok_or_else(|| invalid("recording too long"))?;
        Ok(())
    }
}

/// A host request never carries more than the maximum input queue.
/// Output is checked against what the game produced, never copied here.
fn size(len: usize) -> io::Result<usize> {
    if len > Client::MOST_TYPED {
        return Err(invalid("host event too long"));
    }
    Ok(len)
}

type Out = BufWriter<Box<dyn Write>>;

#[derive(Clone)]
pub struct Recorded(Rc<RefCell<Stream<Out>>>);

impl Recorded {
    pub(super) fn start(mut file: impl Write + 'static) -> io::Result<Self> {
        file.write_all(Format::HostV1.magic())?;
        let file: Out = BufWriter::new(Box::new(file));
        Ok(Self(Rc::new(RefCell::new(Stream::new(file)))))
    }

    /// Only the checked prefix owner continues a history. The caller
    /// has already copied exactly that prefix into the new stream.
    pub(super) fn resume(file: impl Write + 'static, at: Cut) -> Self {
        let file: Out = BufWriter::new(Box::new(file));
        Self(Rc::new(RefCell::new(Stream {
            file,
            order: at.at.resume(),
            at: at.bytes,
            failed: None,
        })))
    }

    pub fn status(&self) -> Result<(), String> {
        self.0.borrow().status()
    }

    pub fn cut(&self) -> Result<Cut, String> {
        self.0.borrow().cut()
    }

    pub fn finished(&self) -> Result<(), String> {
        let out = self.0.borrow();
        out.status()?;
        if !out.order.finished() {
            return Err("the recording did not end".into());
        }
        Ok(())
    }

    pub(super) fn note(&self, tag: Tag, line: Line, value: u64, data: &[u8]) -> Line {
        let mut out = self.0.borrow_mut();
        let ordinal = out.order.next_event();
        if out.failed.is_none() {
            let append = |out: &mut Stream<Out>| -> io::Result<()> {
                let len = size(data.len())?;
                out.accept(ordinal, tag, len)?;
                out.file.write_all(&ordinal.to_le_bytes())?;
                out.file.write_all(&[tag as u8])?;
                out.file.write_all(&line.0.to_le_bytes())?;
                out.file.write_all(&value.to_le_bytes())?;
                out.file.write_all(&(len as u32).to_le_bytes())?;
                out.file.write_all(data)?;
                if tag.seals() {
                    out.file.flush()?;
                }
                Ok(())
            };
            if let Err(why) = append(&mut out) {
                out.fail(why);
            }
        }
        Line(ordinal)
    }
}

type In = BufReader<Box<dyn Read>>;

struct Frame {
    ordinal: u64,
    tag: Tag,
    line: Line,
    value: u64,
    bytes: Vec<u8>,
}

fn read<const N: usize>(file: &mut In) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

impl Frame {
    fn read(file: &mut In) -> io::Result<Self> {
        let ordinal = u64::from_le_bytes(read(file)?);
        let tag = Tag::parse(read::<1>(file)?[0])?;
        let line = Line(u64::from_le_bytes(read(file)?));
        let value = u64::from_le_bytes(read(file)?);
        let len = size(u32::from_le_bytes(read(file)?) as usize)?;
        let mut bytes = vec![0; len];
        file.read_exact(&mut bytes)?;
        Ok(Self {
            ordinal,
            tag,
            line,
            value,
            bytes,
        })
    }
}

struct Source {
    stream: Stream<In>,
    pending: Option<Frame>,
}

#[derive(Clone)]
pub(super) struct ReadBack(Rc<RefCell<Source>>);

impl ReadBack {
    pub(super) fn open(file: impl Read + 'static) -> Result<Self, String> {
        let mut file: In = BufReader::new(Box::new(file));
        let magic = Format::HostV1.magic();
        let header = read::<7>(&mut file).map_err(|why| why.to_string())?;
        if header != *magic {
            return Err("not a recording of the Rust host".into());
        }
        Ok(Self(Rc::new(RefCell::new(Source {
            stream: Stream::new(file),
            pending: None,
        }))))
    }

    pub(super) fn status(&self) -> Result<(), String> {
        self.0.borrow().stream.status()
    }

    pub(super) fn cut(&self) -> Result<Cut, String> {
        self.0.borrow().stream.cut()
    }

    pub(super) fn fail(&self, what: &'static str) {
        self.0.borrow_mut().stream.fail(what);
    }

    pub(super) fn peek(&self) -> Result<(Tag, u64), String> {
        let mut input = self.0.borrow_mut();
        input.stream.status()?;
        if input.pending.is_none() {
            match Frame::read(&mut input.stream.file) {
                Ok(frame) => input.pending = Some(frame),
                Err(why) => {
                    input.stream.fail(why);
                    input.stream.status()?;
                }
            }
        }
        input
            .pending
            .as_ref()
            .map(|f| (f.tag, f.value))
            .ok_or_else(|| "no next event".into())
    }

    pub(super) fn take(&self, tag: Tag, line: Line) -> Option<(Line, u64, Vec<u8>)> {
        self.peek().ok()?;
        let mut input = self.0.borrow_mut();
        let frame = input.pending.take()?;
        if (frame.tag, frame.line) != (tag, line) {
            input
                .stream
                .fail(format_args!("expected {tag:?}, found {:?}", frame.tag));
            return None;
        }
        if let Err(why) = input.stream.accept(frame.ordinal, tag, frame.bytes.len()) {
            input.stream.fail(why);
            return None;
        }
        Some((Line(frame.ordinal), frame.value, frame.bytes))
    }

    pub(super) fn compare(&self, tag: Tag, line: Line, value: u64, data: &[u8]) {
        if let Some((_, number, bytes)) = self.take(tag, line)
            && (value != number || data != bytes)
        {
            self.fail("the game did something else");
        }
    }

    pub(super) fn finished(&self) -> Result<(), String> {
        let mut input = self.0.borrow_mut();
        input.stream.status()?;
        if !input.stream.order.finished() || input.pending.is_some() {
            return Err("the replay ended early".into());
        }
        let left = input
            .stream
            .file
            .fill_buf()
            .map_err(|why| why.to_string())?;
        if !left.is_empty() {
            return Err("events after the game ended".into());
        }
        Ok(())
    }
}
