//! The little telnet a MUD client needs: strip IAC commands out of the byte stream
//! (they may be split across reads), refuse every option except the server's ECHO,
//! and report when the server takes over echoing so the client can hide passwords.
//! A parser made with [`Parser::with_gmcp`] also accepts GMCP and hands over its
//! messages; one made with [`Parser::new`], as `tw connect` uses, refuses it.
//!
//! The server sends `IAC WILL ECHO` before asking for a password and
//! `IAC WONT ECHO` afterwards (src/interpreter.c). With compat/0063-gmcp.patch it also
//! offers GMCP (`IAC WILL GMCP`) to every new connection, and sends messages as
//! `IAC SB GMCP <package.message> <json> IAC SE` to a client that accepted.

pub const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
const ECHO: u8 = 1;
/// The Generic MUD Communication Protocol.
pub const GMCP: u8 = 201;
/// The longest GMCP message kept; a longer one is skipped. The server's are at most 4 KiB.
pub const GMCP_MAX: usize = 64 * 1024;

pub mod page;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Data,
    Iac,
    /// After WILL/WONT/DO/DONT, waiting for the option byte.
    Option(u8),
    /// After `IAC SB`: the option code, which may be any byte, 255 included.
    SubOption,
    /// Inside a subnegotiation, which is skipped up to `IAC SE` unless it is a GMCP
    /// message that this parser takes.
    Sub,
    SubIac,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// Text to show: everything that is not telnet protocol, ANSI colour included.
    pub data: Vec<u8>,
    /// Bytes to send back to the server.
    pub reply: Vec<u8>,
    /// Set when local echo should change: `Some(false)` while the server echoes
    /// (a password prompt), `Some(true)` once it stops.
    pub local_echo: Option<bool>,
    /// GMCP messages, each `Package.Message` and its JSON, as the server sent them.
    pub gmcp: Vec<Vec<u8>>,
    /// For each complete panel, how much of this read's text came before it.
    before: Vec<usize>,
    /// The server has just turned GMCP on: the time to say which packages to send.
    pub gmcp_started: bool,
}

pub struct Parser {
    state: State,
    server_echoes: bool,
    /// Whether GMCP is accepted when the server offers it.
    takes_gmcp: bool,
    gmcp_on: bool,
    /// The GMCP message being read, if the subnegotiation is one; `None` once too long.
    message: Option<Vec<u8>>,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    /// A parser that refuses GMCP, as every option but ECHO.
    pub fn new() -> Self {
        Parser {
            state: State::Data,
            server_echoes: false,
            takes_gmcp: false,
            gmcp_on: false,
            message: None,
        }
    }

    /// A parser that accepts GMCP and returns its messages in [`Output::gmcp`].
    pub fn with_gmcp() -> Self {
        Parser {
            takes_gmcp: true,
            ..Parser::new()
        }
    }

    /// Whether the server has GMCP turned on. One that has not may take a message for
    /// something typed.
    pub fn gmcp_on(&self) -> bool {
        self.gmcp_on
    }

    pub fn feed(&mut self, input: &[u8]) -> Output {
        let mut out = Output::default();
        for &byte in input {
            self.state = match (self.state, byte) {
                (State::Data, IAC) => State::Iac,
                // NUL only pads CR in NVT; showing it would be noise.
                (State::Data, 0) => State::Data,
                (State::Data, b) => {
                    out.data.push(b);
                    State::Data
                }
                (State::Iac, IAC) => {
                    out.data.push(IAC);
                    State::Data
                }
                (State::Iac, verb @ (WILL | WONT | DO | DONT)) => State::Option(verb),
                (State::Iac, SB) => State::SubOption,
                // GA, NOP and the other two-byte commands carry nothing for us.
                (State::Iac, _) => State::Data,
                (State::Option(verb), option) => {
                    self.negotiate(verb, option, &mut out);
                    State::Data
                }
                (State::SubOption, option) => {
                    self.message = (option == GMCP && self.gmcp_on).then(Vec::new);
                    State::Sub
                }
                (State::Sub, IAC) => State::SubIac,
                (State::Sub, b) => {
                    self.keep(b);
                    State::Sub
                }
                (State::SubIac, SE) => {
                    if let Some(message) = self.message.take() {
                        out.before.push(out.data.len());
                        out.gmcp.push(message);
                    }
                    State::Data
                }
                // A doubled IAC is a 255 in the data; any other command is ignored.
                (State::SubIac, b) => {
                    if b == IAC {
                        self.keep(b);
                    }
                    State::Sub
                }
            };
        }
        out
    }

    /// Add a byte to the GMCP message being read, if any, dropping a message that grows
    /// past [`GMCP_MAX`].
    fn keep(&mut self, byte: u8) {
        if let Some(message) = &mut self.message {
            if message.len() < GMCP_MAX {
                message.push(byte);
            } else {
                self.message = None;
            }
        }
    }

    /// Answer only requests that change state, so the two sides cannot loop (RFC 854).
    fn negotiate(&mut self, verb: u8, option: u8, out: &mut Output) {
        match (verb, option) {
            (WILL, GMCP) if self.takes_gmcp => {
                if !self.gmcp_on {
                    self.gmcp_on = true;
                    out.reply.extend([IAC, DO, GMCP]);
                    out.gmcp_started = true;
                }
            }
            (WONT, GMCP) if self.takes_gmcp => {
                if self.gmcp_on {
                    self.gmcp_on = false;
                    out.reply.extend([IAC, DONT, GMCP]);
                }
            }
            (WILL, ECHO) => {
                if !self.server_echoes {
                    self.server_echoes = true;
                    out.reply.extend([IAC, DO, ECHO]);
                }
                out.local_echo = Some(false);
            }
            (WONT, ECHO) => {
                if self.server_echoes {
                    self.server_echoes = false;
                    out.reply.extend([IAC, DONT, ECHO]);
                }
                out.local_echo = Some(true);
            }
            // We enable nothing else, so refuse offers and requests.
            (WILL, other) => out.reply.extend([IAC, DONT, other]),
            (DO, other) => out.reply.extend([IAC, WONT, other]),
            // WONT/DONT for an option that is already off need no answer.
            _ => {}
        }
    }
}

/// A GMCP message to the server, such as `Core.Supports.Set ["Room 1"]`, framed and
/// with any 0xFF byte doubled.
pub fn encode_gmcp(message: &[u8]) -> Vec<u8> {
    let mut wire = Vec::with_capacity(message.len() + 5);
    wire.extend([IAC, SB, GMCP]);
    for &byte in message {
        wire.push(byte);
        if byte == IAC {
            wire.push(IAC);
        }
    }
    wire.extend([IAC, SE]);
    wire
}

/// Turn typed input into what goes on the wire: lines end in CR LF, and a literal
/// 0xFF byte is doubled so the server does not take it for IAC.
pub fn encode_input(input: &[u8]) -> Vec<u8> {
    let mut wire = Vec::with_capacity(input.len() + 2);
    for &byte in input {
        match byte {
            b'\n' => wire.extend(b"\r\n"),
            IAC => wire.extend([IAC, IAC]),
            b => wire.push(b),
        }
    }
    wire
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feed `input` split at every possible point into two reads, and check the
    /// combined result is the same as one read.
    fn feed_split_everywhere(input: &[u8]) -> Output {
        split_everywhere(Parser::new, input)
    }

    fn split_everywhere(parser: fn() -> Parser, input: &[u8]) -> Output {
        let whole = parser().feed(input);
        for cut in 0..=input.len() {
            let mut parser = parser();
            let first = parser.feed(&input[..cut]);
            let second = parser.feed(&input[cut..]);
            assert_eq!(join(first, second), whole, "differs when split at {cut}");
        }
        whole
    }

    /// What two reads in a row give, as one.
    fn join(first: Output, second: Output) -> Output {
        let mut out = first;
        let offset = out.data.len();
        out.before
            .extend(second.before.into_iter().map(|at| offset + at));
        out.data.extend(second.data);
        out.reply.extend(second.reply);
        out.local_echo = second.local_echo.or(out.local_echo);
        out.gmcp.extend(second.gmcp);
        out.gmcp_started |= second.gmcp_started;
        out
    }

    #[test]
    fn password_prompt_turns_echo_off_then_on() {
        // What interpreter.c sends around the password prompt.
        let mut parser = Parser::new();
        let prompt = parser.feed(b"Password: \xff\xfb\x01");
        assert_eq!(prompt.data, b"Password: ");
        assert_eq!(prompt.reply, [IAC, DO, ECHO]);
        assert_eq!(prompt.local_echo, Some(false));

        let after = parser.feed(b"\xff\xfc\x01\r\nWelcome!\n\r");
        assert_eq!(after.data, b"\r\nWelcome!\n\r");
        assert_eq!(after.reply, [IAC, DONT, ECHO]);
        assert_eq!(after.local_echo, Some(true));
    }

    #[test]
    fn commands_split_across_reads() {
        let out = feed_split_everywhere(b"Name: \xff\xfb\x01pw\xff\xfc\x01\r\nok\xff\xf9");
        assert_eq!(out.data, b"Name: pw\r\nok");
        assert_eq!(out.reply, [IAC, DO, ECHO, IAC, DONT, ECHO]);
        assert_eq!(out.local_echo, Some(true));
    }

    #[test]
    fn repeated_echo_commands_are_answered_once() {
        let mut parser = Parser::new();
        assert_eq!(
            parser.feed(b"\xff\xfc\x01").reply,
            b"",
            "WONT while already off"
        );
        assert_eq!(parser.feed(b"\xff\xfb\x01").reply, [IAC, DO, ECHO]);
        let again = parser.feed(b"\xff\xfb\x01");
        assert_eq!(again.reply, b"");
        assert_eq!(again.local_echo, Some(false));
    }

    #[test]
    fn other_options_are_refused() {
        let out = feed_split_everywhere(b"\xff\xfd\x18\xff\xfb\x03\xff\xfe\x1f\xff\xfc\x05");
        // DO TTYPE -> WONT TTYPE, WILL SGA -> DONT SGA, DONT/WONT need no reply.
        assert_eq!(out.reply, [IAC, WONT, 0x18, IAC, DONT, 0x03]);
        assert!(out.data.is_empty());
        assert_eq!(out.local_echo, None);
    }

    #[test]
    fn escaped_iac_subnegotiation_and_ansi() {
        let input = b"\x1b[1;31mred\x1b[0m \xff\xff \xff\xfa\x18\x01\xff\xff\xff\xf0end\0";
        let out = feed_split_everywhere(input);
        assert_eq!(out.data, b"\x1b[1;31mred\x1b[0m \xff end");
        assert!(out.reply.is_empty());
    }

    #[test]
    fn subnegotiation_of_option_255_ends() {
        // IAC SB 255 <data 255, doubled> IAC SE: the option code is not doubled.
        let out = feed_split_everywhere(b"\xff\xfa\xff\xff\xff\xff\xf0shown");
        assert_eq!(out.data, b"shown");
    }

    const ROOM: &[u8] = br#"Room.Info {"num":3001,"name":"The Temple","exits":{"n":{"to":3002}}}"#;

    #[test]
    fn tw_connect_refuses_gmcp_and_shows_none_of_it() {
        let mut wire = vec![IAC, WILL, GMCP];
        wire.extend(b"Welcome");
        wire.extend(encode_gmcp(ROOM));
        let out = feed_split_everywhere(&wire);
        assert_eq!(out.data, b"Welcome");
        assert_eq!(out.reply, [IAC, DONT, GMCP]);
        assert!(out.gmcp.is_empty() && !out.gmcp_started);
    }

    #[test]
    fn gmcp_is_accepted_once_and_its_messages_kept_whole() {
        let mut wire = vec![IAC, WILL, GMCP];
        wire.extend(b"Hello ");
        wire.extend(encode_gmcp(ROOM));
        wire.extend([IAC, WILL, GMCP]); // again: no second answer
        wire.extend(encode_gmcp(b"Char.Vitals {\"hp\":5}"));
        wire.extend(b"world");
        let out = split_everywhere(Parser::with_gmcp, &wire);
        assert_eq!(out.data, b"Hello world");
        assert_eq!(out.reply, [IAC, DO, GMCP]);
        assert!(out.gmcp_started);
        // As at a death, panels between two pieces of text belong there
        // even when a single read takes all of them.
        let mut order = String::new();
        page::to_page(&out, |kind, body| {
            if kind == 'T' {
                order.push_str(body);
            } else if kind == 'G' {
                order.push('|');
            }
            true
        });
        assert_eq!(order, "Hello ||world");
        assert_eq!(
            out.gmcp,
            [ROOM.to_vec(), b"Char.Vitals {\"hp\":5}".to_vec()]
        );
    }

    #[test]
    fn gmcp_before_the_offer_or_after_wont_is_skipped() {
        let mut parser = Parser::with_gmcp();
        assert!(parser.feed(&encode_gmcp(ROOM)).gmcp.is_empty());
        let on = parser.feed(&[IAC, WILL, GMCP]);
        assert!(on.gmcp_started);
        assert_eq!(parser.feed(&encode_gmcp(ROOM)).gmcp, [ROOM.to_vec()]);
        let off = parser.feed(&[IAC, WONT, GMCP]);
        assert_eq!(off.reply, [IAC, DONT, GMCP]);
        let after = parser.feed(&[&encode_gmcp(ROOM)[..], b"text"].concat());
        assert!(after.gmcp.is_empty());
        assert_eq!(after.data, b"text");
    }

    #[test]
    fn a_255_in_a_gmcp_message_is_doubled_on_the_wire_and_single_in_the_message() {
        let message = b"X.Y \xff\xff\xfa\xf0";
        let wire = encode_gmcp(message);
        assert_eq!(&wire[..3], [IAC, SB, GMCP]);
        assert_eq!(&wire[wire.len() - 2..], [IAC, SE]);
        assert_eq!(wire.len(), message.len() + 5 + 2, "both 255s doubled");
        let mut all = vec![IAC, WILL, GMCP];
        all.extend(&wire);
        let out = split_everywhere(Parser::with_gmcp, &all);
        assert_eq!(out.gmcp, [message.to_vec()]);
    }

    #[test]
    fn a_gmcp_message_that_is_too_long_is_dropped_and_the_text_after_it_kept() {
        let mut parser = Parser::with_gmcp();
        parser.feed(&[IAC, WILL, GMCP]);
        let long = vec![b'a'; GMCP_MAX + 1];
        let mut wire = encode_gmcp(&long);
        wire.extend(encode_gmcp(b"Short.One"));
        wire.extend(b"after");
        let out = parser.feed(&wire);
        assert_eq!(out.gmcp, [b"Short.One".to_vec()]);
        assert_eq!(out.data, b"after");
        let exactly = vec![b'b'; GMCP_MAX];
        assert_eq!(parser.feed(&encode_gmcp(&exactly)).gmcp, [exactly]);
    }

    /// A small generator, so the tests need no crate for it.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
        /// Bytes that are often telnet commands.
        fn bytes(&mut self, most: usize) -> Vec<u8> {
            const ODD: [u8; 10] = [IAC, SB, SE, WILL, WONT, DO, DONT, GMCP, ECHO, 0];
            (0..self.below(most + 1))
                .map(|_| match self.below(3) {
                    0 => ODD[self.below(ODD.len())],
                    _ => self.next() as u8,
                })
                .collect()
        }
    }

    #[test]
    fn well_formed_streams_give_their_text_and_messages_however_they_are_split() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for _ in 0..2000 {
            let mut wire = vec![IAC, WILL, GMCP];
            let (mut text, mut messages) = (Vec::new(), Vec::new());
            let mut before = Vec::new();
            for _ in 0..rng.below(6) {
                match rng.below(4) {
                    0 => {
                        let t: Vec<u8> = rng
                            .bytes(12)
                            .into_iter()
                            .filter(|&b| b != IAC && b != 0)
                            .collect();
                        wire.extend(&t);
                        text.extend(t);
                    }
                    1 => {
                        let m = rng.bytes(12);
                        wire.extend(encode_gmcp(&m));
                        before.push(text.len());
                        messages.push(m);
                    }
                    2 => {
                        // another option's subnegotiation, skipped
                        let mut other = encode_gmcp(&rng.bytes(8));
                        other[2] = 24;
                        wire.extend(other);
                    }
                    _ => wire.extend([IAC, 241]), // NOP
                }
            }
            let mut parser = Parser::with_gmcp();
            let mut out = Output::default();
            let mut rest = &wire[..];
            while !rest.is_empty() {
                let (now, later) = rest.split_at(1 + rng.below(rest.len()));
                out = join(out, parser.feed(now));
                rest = later;
            }
            assert_eq!(out.data, text, "{wire:?}");
            assert_eq!(out.gmcp, messages, "{wire:?}");
            assert_eq!(out.before, before, "{wire:?}");
        }
    }

    #[test]
    fn any_bytes_parse_the_same_however_they_are_split() {
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        for _ in 0..3000 {
            let wire = rng.bytes(40);
            for parser in [Parser::new, Parser::with_gmcp] {
                let out = split_everywhere(parser, &wire);
                assert!(!out.data.contains(&0), "NUL is never shown");
            }
        }
    }

    #[test]
    fn input_lines_end_in_crlf_and_iac_is_doubled() {
        assert_eq!(encode_input(b"look\n"), b"look\r\n");
        assert_eq!(encode_input(b"a\xffb\n\n"), b"a\xff\xffb\r\n\r\n");
    }
}
