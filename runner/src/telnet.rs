//! The little telnet a MUD client needs: strip IAC commands out of the byte stream
//! (they may be split across reads), refuse every option except the server's ECHO,
//! and report when the server takes over echoing so the client can hide passwords.
//!
//! The server sends `IAC WILL ECHO` before asking for a password and
//! `IAC WONT ECHO` afterwards (src/interpreter.c); it sends nothing else.

pub const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
const ECHO: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Data,
    Iac,
    /// After WILL/WONT/DO/DONT, waiting for the option byte.
    Option(u8),
    /// After `IAC SB`: the option code, which may be any byte, 255 included.
    SubOption,
    /// Inside a subnegotiation, which is skipped up to `IAC SE`.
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
}

pub struct Parser {
    state: State,
    server_echoes: bool,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    pub fn new() -> Self {
        Parser {
            state: State::Data,
            server_echoes: false,
        }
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
                (State::SubOption, _) => State::Sub,
                (State::Sub, IAC) => State::SubIac,
                (State::Sub, _) => State::Sub,
                (State::SubIac, SE) => State::Data,
                (State::SubIac, _) => State::Sub,
            };
        }
        out
    }

    /// Answer only requests that change state, so the two sides cannot loop (RFC 854).
    fn negotiate(&mut self, verb: u8, option: u8, out: &mut Output) {
        match (verb, option) {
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
        let whole = Parser::new().feed(input);
        for cut in 0..=input.len() {
            let mut parser = Parser::new();
            let first = parser.feed(&input[..cut]);
            let second = parser.feed(&input[cut..]);
            let mut data = first.data;
            data.extend(second.data);
            let mut reply = first.reply;
            reply.extend(second.reply);
            assert_eq!(data, whole.data, "data differs when split at {cut}");
            assert_eq!(reply, whole.reply, "reply differs when split at {cut}");
            assert_eq!(
                second.local_echo.or(first.local_echo),
                whole.local_echo,
                "echo differs when split at {cut}"
            );
        }
        whole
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

    #[test]
    fn input_lines_end_in_crlf_and_iac_is_doubled() {
        assert_eq!(encode_input(b"look\n"), b"look\r\n");
        assert_eq!(encode_input(b"a\xffb\n\n"), b"a\xff\xffb\r\n\r\n");
    }
}
