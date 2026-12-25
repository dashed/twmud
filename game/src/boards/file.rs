//! The file of a board: `NUMBER.messages`.
//!
//! It has the number of messages, and for each its headline and its text. A headline or a text is how
//! many bytes it has, and those, of which the last one is 0 and no other. Each number has four bytes, the
//! lowest first. What is behind the last message means nothing: the server of old left it there when a
//! board became shorter. A file without any bytes is a board on which nobody has written.
//!
//! Any bytes can be read, in one pass and with no more memory than they have themselves. What comes
//! before the first damage is kept.

use std::fmt;

use super::{MOST_MESSAGES, Message};

/// What is in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Those before the damage, if there is any.
    pub messages: Vec<Message>,
    pub damage: Option<Damage>,
}

/// From here on the file means nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damage {
    /// At which byte the number or the message begins that is damaged.
    pub at: usize,
    /// How many messages are before it.
    pub whole: usize,
    pub what: Problem,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The file ends before it has said how many messages there are.
    NoNumber,
    /// No board has so many messages.
    Number(i32),
    /// The headline or the text of the next one is not there as a whole. There should be so many.
    Message { of: i32 },
}

impl fmt::Display for Damage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Damage { at, whole, what } = self;
        match what {
            Problem::NoNumber => write!(f, "it ends after {at} bytes"),
            Problem::Number(number) => write!(f, "it says that there are {number} messages"),
            Problem::Message { of } => {
                write!(f, "{whole} of {of} messages are whole, up to byte {at}")
            }
        }
    }
}

pub fn read(file: &[u8]) -> Found {
    let mut messages = Vec::new();
    let damage = |at, whole, what| Some(Damage { at, whole, what });
    if file.is_empty() {
        return Found {
            messages,
            damage: None,
        };
    }
    let Some((number, mut rest)) = number(file) else {
        let damage = damage(file.len(), 0, Problem::NoNumber);
        return Found { messages, damage };
    };
    let Some(count) = usize::try_from(number).ok().filter(|n| *n <= MOST_MESSAGES) else {
        let damage = damage(0, 0, Problem::Number(number));
        return Found { messages, damage };
    };
    while messages.len() < count {
        let Some((message, behind)) = message(rest) else {
            let what = Problem::Message { of: number };
            let damage = damage(file.len() - rest.len(), messages.len(), what);
            return Found { messages, damage };
        };
        messages.push(message);
        rest = behind;
    }
    Found {
        messages,
        damage: None,
    }
}

/// The bytes of a file with these messages: at most [`MOST_MESSAGES`], as there are on a board.
pub fn write(messages: &[Message]) -> Vec<u8> {
    let mut file = Vec::new();
    put_number(&mut file, messages.len());
    for message in messages {
        put_part(&mut file, &message.head);
        put_part(&mut file, &message.text);
    }
    file
}

fn message(bytes: &[u8]) -> Option<(Message, &[u8])> {
    let (head, rest) = part(bytes)?;
    let (text, rest) = part(rest)?;
    let message = Message {
        head: head.to_vec(),
        text: text.to_vec(),
    };
    Some((message, rest))
}

fn number(bytes: &[u8]) -> Option<(i32, &[u8])> {
    let (number, rest) = bytes.split_first_chunk()?;
    Some((i32::from_le_bytes(*number), rest))
}

/// A headline or a text without its end, and what is behind it. None if it is not there as a whole.
fn part(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = number(bytes)?;
    let (part, rest) = rest.split_at_checked(usize::try_from(length).ok()?)?;
    let (end, part) = part.split_last()?;
    (*end == 0 && !part.contains(&0)).then_some((part, rest))
}

/// What is counted here is a part of a file, or was typed: it fits.
fn put_number(file: &mut Vec<u8>, number: usize) {
    file.extend_from_slice(&(number as i32).to_le_bytes());
}

fn put_part(file: &mut Vec<u8>, part: &[u8]) {
    put_number(file, part.len() + 1);
    file.extend_from_slice(part);
    file.push(0);
}

#[cfg(kani)]
mod proofs {
    use super::*;

    const MOST: usize = 8;

    /// A headline or a text is there exactly if its length is that of some bytes which are left, and
    /// the last of these is 0 and no other. Then it is these bytes, and what is behind them is left.
    /// No bytes make it look behind the end, and none make it fail otherwise.
    #[kani::proof]
    #[kani::unwind(10)]
    fn a_part_is_what_its_bytes_say() {
        let bytes: [u8; MOST] = kani::any();
        let length: usize = kani::any_where(|length| *length <= MOST);
        let bytes = &bytes[..length];
        let says = bytes
            .first_chunk()
            .map(|number| i32::from_le_bytes(*number));
        let fits = says.is_some_and(|says| says > 0 && says as usize <= length - 4);
        let end = 4 + says.filter(|_| fits).unwrap_or(1) as usize - 1;
        let at: usize = kani::any_where(|at| *at < MOST);
        match part(bytes) {
            Some((text, rest)) => {
                kani::cover!(text.len() > 1 && !rest.is_empty());
                assert!(fits && bytes[end] == 0);
                assert!(text.len() == end - 4 && rest.len() == length - end - 1);
                if at < text.len() {
                    assert!(text[at] == bytes[4 + at] && text[at] != 0);
                }
                if at < rest.len() {
                    assert!(rest[at] == bytes[end + 1 + at]);
                }
            }
            None => {
                kani::cover!(fits, "a zero that is missing or too early");
                kani::cover!(!fits, "a length of something else");
                let is_ended = |end: usize| bytes[end] == 0 && !bytes[4..end].contains(&0);
                assert!(!fits || !is_ended(end));
            }
        }
    }

    /// A zero would end the text in the file, and what is behind it would look damaged. The C++ server has
    /// no text with one in it.
    #[kani::proof]
    #[kani::unwind(6)]
    fn a_message_is_what_was_written_without_zeros() {
        let written: [u8; 4] = kani::any();
        let at: usize = kani::any_where(|at| *at < written.len());
        let message = Message::new(written.to_vec(), written.to_vec());
        for part in [message.head(), message.text()] {
            let before = written[..at].iter().filter(|byte| **byte != 0).count();
            match written[at] {
                0 => assert!(at >= part.len() || part[at] != 0),
                byte => assert!(part[before] == byte),
            }
            let all = written.iter().filter(|byte| **byte != 0).count();
            assert!(part.len() == all);
        }
        kani::cover!(message.head().is_empty(), "only zeros");
        kani::cover!(written[0] == 0 && message.head().len() == 3, "one zero");
        kani::cover!(message.head().len() == 4, "none");
    }
}
