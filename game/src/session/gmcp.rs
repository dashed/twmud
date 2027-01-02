//! The client's choice of GMCP and its requests for fresh panels. Telnet
//! commands can straddle any read. The parser needs only two candidate
//! names and a length, even for an indefinitely long subnegotiation.

#[cfg(kani)]
mod proofs;

const SE: u8 = 240;
const SB: u8 = 250;
const WILL: u8 = 251;
const WONT: u8 = 252;
const DO: u8 = 253;
const DONT: u8 = 254;
const IAC: u8 = 255;
const GMCP: u8 = 201;
const MAX_MESSAGE: usize = 4096;
pub(crate) const MAX_QUEUED: usize = MAX_MESSAGE + 64;

pub(crate) fn frame(package: &str, body: &str) -> Option<Vec<u8>> {
    let start = [IAC, SB, GMCP];
    let end = [IAC, SE];
    let parts: [&[u8]; 5] = [&start, package.as_bytes(), b" ", body.as_bytes(), &end];
    let size: usize = parts.iter().map(|part| part.len()).sum();
    (size <= MAX_MESSAGE).then(|| parts.concat())
}

pub(crate) const OFFER: [u8; 3] = [IAC, WILL, GMCP];
const STOP: [u8; 3] = [IAC, WONT, GMCP];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum State {
    #[default]
    Data,
    Command,
    Option(u8),
    SubOption,
    Sub,
    SubCommand,
}

/// First word in Core.Supports.Set or Core.Supports.Add. Exactly 512 bytes
/// of subnegotiation still count. A quoted byte 255 is one byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Name {
    length: u16,
    set: bool,
    add: bool,
}

impl Name {
    const SET: &[u8] = b"Core.Supports.Set";
    const ADD: &[u8] = b"Core.Supports.Add";
    const LIMIT: u16 = 512;

    fn start() -> Name {
        Name {
            length: 0,
            set: true,
            add: true,
        }
    }

    fn keep(&mut self, byte: u8) {
        let matches = |word: &[u8]| match word.get(usize::from(self.length)) {
            Some(want) => byte.eq_ignore_ascii_case(want),
            None => usize::from(self.length) > word.len() || byte == b' ',
        };
        self.set &= matches(Self::SET);
        self.add &= matches(Self::ADD);
        self.length = self.length.saturating_add(1).min(Self::LIMIT + 1);
    }

    fn refresh(self) -> bool {
        self.length <= Self::LIMIT
            && ((self.set && usize::from(self.length) >= Self::SET.len())
                || (self.add && usize::from(self.length) >= Self::ADD.len()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum What {
    Text,
    Take,
    Refuse,
    Refresh,
    Ignore,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Filter {
    state: State,
    name: Option<Name>,
}

impl Filter {
    fn next(&mut self, byte: u8) -> What {
        use State::{Command, Data, Option, Sub, SubCommand, SubOption};
        use What::{Ignore, Refresh, Refuse, Take, Text};
        let (next, what) = match (self.state, byte) {
            (Data, 0) => (Data, Ignore),
            (Data, IAC) => (Command, Ignore),
            (Data, _) => (Data, Text),
            (Command, IAC) => (Data, Text),
            (Command, WILL..=DONT) => (Option(byte), Ignore),
            (Command, SB) => (SubOption, Ignore),
            (Command, _) => (Data, Ignore),
            (Option(DO), GMCP) => (Data, Take),
            (Option(DONT), GMCP) => (Data, Refuse),
            (Option(_), _) => (Data, Ignore),
            (SubOption, _) => {
                self.name = (byte == GMCP).then(Name::start);
                (Sub, Ignore)
            }
            (Sub, IAC) => (SubCommand, Ignore),
            (SubCommand, SE) => {
                let again = self.name.take().is_some_and(Name::refresh);
                (Data, if again { Refresh } else { Ignore })
            }
            (Sub, _) | (SubCommand, IAC) => {
                if let Some(name) = &mut self.name {
                    name.keep(byte);
                }
                (Sub, Ignore)
            }
            (SubCommand, _) => (Sub, Ignore),
        };
        self.state = next;
        what
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Choice {
    #[default]
    Offered,
    Off,
    On,
}

impl Choice {
    fn answer(&mut self, what: What) -> (bool, Option<[u8; 3]>) {
        use Choice::{Off, Offered, On};
        let (next, refresh, reply) = match (*self, what) {
            (Offered, What::Take) => (On, true, None),
            (Offered, What::Refuse) => (Off, false, None),
            (Off, What::Take) => (On, true, Some(OFFER)),
            (On, What::Refuse) => (Off, false, Some(STOP)),
            (On, What::Refresh) => (On, true, None),
            _ => return (false, None),
        };
        *self = next;
        (refresh, reply)
    }
}

/// In the order in which the client learns about the character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Name,
    Room,
    Vitals,
    Appearance,
}

impl Panel {
    pub const ALL: [Panel; 4] = [Panel::Name, Panel::Room, Panel::Vitals, Panel::Appearance];
}

/// One connection from greeting to close. A second login on it keeps the
/// negotiated option. A new connection has an offer of its own.
#[derive(Debug, Default)]
pub struct Terminal {
    choice: Choice,
    filter: Filter,
    last: [Vec<u8>; Panel::ALL.len()],
}

impl Terminal {
    pub fn enabled(&self) -> bool {
        self.choice == Choice::On
    }

    fn answer(&mut self, what: What) -> Option<[u8; 3]> {
        let (again, reply) = self.choice.answer(what);
        if again {
            self.forget();
        }
        reply
    }

    /// On going out to the menu, or when the client asks for everything.
    pub fn forget(&mut self) {
        for last in &mut self.last {
            last.clear();
        }
    }

    /// Called only when the whole message can be queued.
    pub(crate) fn changed(&mut self, kind: Panel, bytes: &[u8]) -> bool {
        if !self.enabled() {
            return false;
        }
        let last = &mut self.last[kind as usize];
        if last.as_slice() == bytes {
            return false;
        }
        last.clear();
        last.extend_from_slice(bytes);
        true
    }

    /// The bytes for Typing. A reply is always a whole option command.
    pub(crate) fn text(&mut self, mut bytes: Vec<u8>, mut reply: impl FnMut([u8; 3])) -> Vec<u8> {
        bytes.retain(|&byte| {
            let what = self.filter.next(byte);
            if let Some(response) = self.answer(what) {
                reply(response);
            }
            what == What::Text
        });
        bytes
    }
}
