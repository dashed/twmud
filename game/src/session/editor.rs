//! A text that somebody writes line by line: a description, a note, a message on a board. This is
//! `string_add` in `modify.c` and all of `editor.c`, whose commands `help lineeditor` describes.

use crate::commands::is_space;
use crate::world::template::without_space;

/// What the help is about if the writer names nothing: `EDITOR_HELP_TOPIC`.
const HELP: &[u8] = b"LINEEDITOR";

/// The text so far. Each line of it ends with `\n\r`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor {
    text: Vec<u8>,
    most: usize,
}

/// What came of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edited {
    /// The writer goes on.
    Goes,
    /// The writer is told this, and goes on.
    Told(Vec<u8>),
    /// The writer reads this page by page, and goes on.
    Pages(Vec<u8>),
    /// The writer asks for help with this.
    Help(Vec<u8>),
    /// That was the end of the text, and the writer may be told something.
    Done(Option<Vec<u8>>),
}

/// How much of this line fits, and whether to give the truncation warning.
/// A second writer can have changed the field since the first one began.
fn fits(used: usize, more: usize, most: usize) -> (usize, bool) {
    match most.checked_sub(used) {
        Some(room) if more <= room => (more, false),
        Some(room) => (room, true),
        None => (0, true),
    }
}

#[cfg(kani)]
mod proofs {
    #[kani::proof]
    fn a_line_keeps_what_is_there_and_uses_only_free_space() {
        let (used, more, most): (usize, usize, usize) = kani::any();
        let (take, warns) = super::fits(used, more, most);
        kani::cover!(used > most && more == 0);
        kani::cover!(used < most && warns && take > 0);
        kani::cover!(used < most && take > 0 && !warns);
        assert!(take <= more);
        assert!(take == 0 || used + take <= most);
        assert!(warns == (used > most || take < more));
        if take < more {
            assert!(used + take >= most);
        }
    }
}

impl Editor {
    /// `text` is what is there already. The text can have so many bytes, with the ends of its
    /// lines.
    pub fn new(text: Vec<u8>, most: usize) -> Editor {
        Editor { text, most }
    }

    pub fn text(&self) -> &[u8] {
        &self.text
    }

    pub fn into_text(self) -> Vec<u8> {
        self.text
    }

    /// The number of the line that is written next.
    pub fn next_line(&self) -> usize {
        Self::next_line_in(&self.text)
    }

    pub(super) fn next_line_in(text: &[u8]) -> usize {
        text.iter().filter(|b| **b == b'\n').count() + 1
    }

    /// A line of the text, which an `@` at its end ends, or a command.
    pub fn line(&mut self, line: &[u8]) -> Edited {
        let Some((command, rest)) = command(line) else {
            return self.add(line);
        };
        let mut rest = without_space(rest);
        let first = number(&mut rest);
        // What follows the number for these two is text, also if it is a number. All others take
        // a second one, whether or not they have a use for it.
        let last = if matches!(command, b'i' | b'r') {
            first
        } else {
            first.and_then(|_| number(&mut rest)).or(first)
        };
        match command {
            b'l' | b'v' | b'p' | b'd' | b'i' | b'r' if self.lines().is_empty() => Edited::Goes,
            b's' => self.add(b"@"),
            b'h' | b'?' => Edited::Help(if rest.is_empty() { HELP } else { rest }.to_vec()),
            b'm' => {
                let (most, used) = (self.most, self.text.len());
                let left = most.cast_signed() - used.cast_signed();
                let told = format!(
                    "\n\rMemory Available: [{most}]  Used: [{used}]  Remaining: [{left}]\n\r\n\r"
                );
                Edited::Told(told.into_bytes())
            }
            b'i' => self.insert(first, rest),
            b'r' => self.replace(first, last, Some(rest)),
            b'l' => Edited::Pages(self.list(first, last, true)),
            b'p' => Edited::Pages(self.list(first, last, false)),
            b'v' => Edited::Told(self.list(first, last, false)),
            _ => self.replace(first, last, None),
        }
    }

    fn add(&mut self, line: &[u8]) -> Edited {
        let (more, ends) = match line.split_last() {
            Some((b'@', line)) => (line.to_vec(), true),
            _ => ([line, b"\n\r"].concat(), false),
        };
        let (take, short) = fits(self.text.len(), more.len(), self.most);
        self.text.extend_from_slice(&more[..take]);
        if short {
            Edited::Done(Some(b"String too long - Truncated.\n\r".to_vec()))
        } else if ends {
            Edited::Done(None)
        } else {
            Edited::Goes
        }
    }

    /// The lines without their ends. What follows the last end is no line.
    fn lines(&self) -> Vec<&[u8]> {
        let mut parts: Vec<_> = self.text.split(|b| *b == b'\n').collect();
        parts.pop();
        let begins = |part: &[u8]| {
            part.iter()
                .rposition(|b| *b == b'\r')
                .map_or(0, |at| at + 1)
        };
        parts.iter().map(|part| &part[begins(part)..]).collect()
    }

    /// These lines, or all if none is named.
    fn list(&self, first: Option<usize>, last: Option<usize>, numbered: bool) -> Vec<u8> {
        let lines = self.lines();
        let (first, last) = (first.unwrap_or(1), last.unwrap_or(usize::MAX));
        let mut list = Vec::new();
        for at in index(first, lines.len())..=index(last, lines.len()) {
            let Some(line) = lines.get(at) else { break };
            if numbered {
                list.extend(format!("{:2}] ", at + 1).into_bytes());
            }
            list.extend([line, &b"\n\r"[..]].concat());
        }
        list
    }

    /// Before this line, or before the last.
    fn insert(&mut self, at: Option<usize>, text: &[u8]) -> Edited {
        let mut lines = self.lines();
        lines.insert(index(at.unwrap_or(usize::MAX), lines.len()), text);
        self.accept(join(&lines), "\n\rLine inserted...\n\r")
    }

    /// These lines, or the last, go, and `text` comes for them. A range that ends before it begins
    /// has no lines, and then nothing comes.
    fn replace(
        &mut self,
        first: Option<usize>,
        last: Option<usize>,
        text: Option<&[u8]>,
    ) -> Edited {
        let mut lines = self.lines();
        let first = index(first.unwrap_or(usize::MAX), lines.len());
        let last = index(last.unwrap_or(usize::MAX), lines.len());
        let count = (last + 1).saturating_sub(first);
        if count > 0 {
            lines.splice(first..=last, text);
        }
        let done = if text.is_some() {
            "replaced"
        } else {
            "deleted"
        };
        self.accept(join(&lines), &format!("\n\r{count} line(s) {done}.\n\r"))
    }

    fn accept(&mut self, text: Vec<u8>, told: &str) -> Edited {
        if text.len() > self.most {
            return Edited::Told(b"\n\rString too long.\n\r".to_vec());
        }
        self.text = text;
        Edited::Told(told.as_bytes().to_vec())
    }
}

/// The small letter of a command, and what follows it.
fn command(line: &[u8]) -> Option<(u8, &[u8])> {
    let [b'.', letter, rest @ ..] = line else {
        return None;
    };
    let letter = letter.to_ascii_lowercase();
    let known = b"h?smlvpdir".contains(&letter);
    (known && matches!(rest.first(), None | Some(b' '))).then_some((letter, rest))
}

/// Takes the number of a line off the front, and the space after it. 0 is none, and `3rd` is text.
fn number(rest: &mut &[u8]) -> Option<usize> {
    let end = rest.iter().position(|b| !b.is_ascii_digit());
    let (digits, after) = rest.split_at(end.unwrap_or(rest.len()));
    if digits.is_empty() || after.first().is_some_and(|b| !is_space(*b)) {
        return None;
    }
    *rest = without_space(after);
    let add = |number: usize, digit: &u8| {
        number
            .saturating_mul(10)
            .saturating_add((digit - b'0').into())
    };
    Some(digits.iter().fold(0, add)).filter(|number| *number > 0)
}

/// The place of a line by its number, or of the last if there are not so many.
fn index(number: usize, lines: usize) -> usize {
    number.min(lines).saturating_sub(1)
}

fn join(lines: &[&[u8]]) -> Vec<u8> {
    lines
        .iter()
        .flat_map(|line| [line, &b"\n\r"[..]].concat())
        .collect()
}
