//! A long text, page by page: `page_string` and `show_string` in `modify.c`.

use super::color::colored;
use super::login::Answer;
use super::outside::Reader;
use crate::commands::{first_that_counts, is_space};

const LINES: usize = 22;
/// A page ends before this many bytes, also in the middle of a line (compat/0100).
const BYTES: usize = 4092;

/// What is left to read of a text. There is always something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pager {
    rest: Vec<u8>,
}

impl Pager {
    /// The first page, and the pager if there are more. Whoever wants no pages gets it all.
    pub fn show(text: Vec<u8>, reader: Reader) -> (Vec<u8>, Option<Pager>) {
        if !reader.pages {
            return (colored(&text, reader.colors), None);
        }
        Pager { rest: text }.next(reader)
    }

    /// The reader has pressed return, which gives the next page, or typed something else, which
    /// ends it. A line with nothing but words such as `the` counts as empty.
    pub(super) fn line(self, line: &[u8], reader: Reader, answer: &mut Answer) -> Option<Pager> {
        if !first_that_counts(line).0.is_empty() {
            return None;
        }
        let (page, more) = self.next(reader);
        answer.say(page);
        more
    }

    fn next(mut self, reader: Reader) -> (Vec<u8>, Option<Pager>) {
        let mut lines = 0;
        // A line ends with \n\r, so every other one of these bytes ends one. The page ends after
        // the first byte of the last, and the next page begins with the second.
        let mut begins = false;
        let end = self.rest.iter().enumerate().position(|(at, byte)| {
            if matches!(byte, b'\n' | b'\r') {
                begins = !begins;
                if begins {
                    lines += 1;
                    return false;
                }
            }
            lines >= LINES || at >= BYTES
        });
        let rest = self.rest.split_off(end.unwrap_or(self.rest.len()));
        let page = [&self.rest[..], b"$CN"].concat();
        let page = colored(&page, reader.colors);
        self.rest = rest;
        let more = !self.rest.iter().all(|b| is_space(*b));
        (page, more.then_some(self))
    }
}
