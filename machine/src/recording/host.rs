//! Version one of the game host stream.

use std::io;
use std::time::Duration;

// Explicit tags are part of the format. A line number is its opening
// event within this part. The time of a moment is a signed Unix second.
macro_rules! tags {
    ($($tag:ident = $code:literal),+ $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Tag { $($tag = $code),+ }

        impl Tag {
            fn parse(code: u8) -> io::Result<Self> {
                match code {
                    $($code => Ok(Self::$tag),)+
                    _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unknown host event")),
                }
            }
        }
    };
}

tags! {
    Started = b'S', Before = b'B', Begin = b'P', Settled = b'F', Last = b'L', Stop = b'X', Ended = b'E',
    Visitor = b'V', Show = b'W', Close = b'C', Arrival = b'A', Name = b'N', Reply = b'H',
    Read = b'R', Write = b'O', Command = b'D', Parked = b'K', Alarm = b'!',
}

/// The same event header is written by the host, read on replay and
/// scanned by the launcher. A replay alone can confirm what the game did.
pub const PRESENT: u64 = 1;

pub struct Header {
    pub ordinal: u64,
    pub tag: Tag,
    pub line: u64,
    pub value: u64,
    pub length: u32,
}

impl Header {
    pub const LENGTH: u64 = 8 + 1 + 8 + 8 + 4;

    pub fn write(&self, out: &mut impl io::Write) -> io::Result<()> {
        out.write_all(&self.ordinal.to_le_bytes())?;
        out.write_all(&[self.tag as u8])?;
        out.write_all(&self.line.to_le_bytes())?;
        out.write_all(&self.value.to_le_bytes())?;
        out.write_all(&self.length.to_le_bytes())
    }

    pub fn read(file: &mut impl io::Read) -> io::Result<Self> {
        fn word<const N: usize>(file: &mut impl io::Read) -> io::Result<[u8; N]> {
            let mut bytes = [0; N];
            file.read_exact(&mut bytes)?;
            Ok(bytes)
        }
        Ok(Self {
            ordinal: u64::from_le_bytes(word(file)?),
            tag: Tag::parse(word::<1>(file)?[0])?,
            line: u64::from_le_bytes(word(file)?),
            value: u64::from_le_bytes(word(file)?),
            length: u32::from_le_bytes(word(file)?),
        })
    }
}

/// Only Begin has a fractional part. Whole-second samples carry no
/// payload, so earlier turns play at the precision they were recorded.
pub fn pulse_at(second: u64, bytes: &[u8]) -> Option<Duration> {
    if bytes.is_empty() {
        return Some(Duration::from_secs(second));
    }
    let micros = u32::from_le_bytes(bytes.try_into().ok()?);
    (1..1_000_000)
        .contains(&micros)
        .then(|| Duration::new(second, micros * 1000))
}

/// The game sees whole seconds. A correction to the wall clock must
/// never make the time of a later pulse wrap around.
#[derive(Default)]
pub struct Clock {
    first: Option<i64>,
    elapsed: u64,
}

impl Clock {
    pub fn micros(&mut self, at: Duration) -> u64 {
        let now = at.as_secs().cast_signed();
        let first = *self.first.get_or_insert(now);
        if now >= first {
            let passed = now.saturating_sub(first) as u64;
            let micros = passed
                .saturating_mul(1_000_000)
                .saturating_add(at.subsec_micros().into());
            self.elapsed = self.elapsed.max(micros);
        }
        self.elapsed
    }
}

pub struct Index {
    pub clock: Vec<u64>,
    pub connections: usize,
    pub complete: usize,
}

impl Index {
    /// Index whole events, including the last whole one before a short
    /// write. A complete index is no substitute for replay to the end.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let (super::Format::HostV1, mut rest) = super::Format::split(bytes)? else {
            return None;
        };
        let mut result = Self {
            clock: Vec::new(),
            connections: 0,
            complete: 0,
        };
        let mut time = Clock::default();
        let mut ordinal = 0;
        while !rest.is_empty() {
            let header = match Header::read(&mut rest) {
                Ok(header) => header,
                Err(why) if why.kind() == io::ErrorKind::UnexpectedEof => break,
                Err(_) => return None,
            };
            let Some(after) = rest.get(header.length as usize..) else {
                break;
            };
            if header.ordinal != ordinal || (ordinal == 0) != (header.tag == Tag::Started) {
                return None;
            }
            match header.tag {
                Tag::Started | Tag::Begin => {
                    let at = if header.tag == Tag::Started {
                        Duration::from_secs(header.value)
                    } else {
                        pulse_at(header.value, &rest[..header.length as usize])?
                    };
                    result.clock.push(time.micros(at));
                }
                Tag::Arrival if header.value == PRESENT => result.connections += 1,
                Tag::Ended | Tag::Parked if !after.is_empty() => return None,
                _ => {}
            }
            ordinal += 1;
            rest = after;
            result.complete = bytes.len() - rest.len();
        }
        (!result.clock.is_empty()).then_some(result)
    }
}
