//! Reads a file as the C++ server does with the C library: line by line into buffers of a fixed
//! size, numbers wherever they stand on a line, and text up to a `~`.
//!
//! Where the server would go on with what is left in a buffer, or past its end, there is an
//! error here.

use super::super::text::Text;
use super::Files;
use super::report::{LoadError, Note, Oddity, Place, Problem, Record, Reference, Target};

/// The buffer in which the server reads a line with numbers.
pub(super) const LINE: usize = 256;
/// The one in which it looks for a `#` at the beginning of a line, when it counts monsters and
/// items. The rest of a longer line is a line to it.
pub(super) const INDEX_LINE: usize = 82;
/// The one for most texts (`fread_string`, db.utility.c). Since patch 0157 a longer one is cut off:
/// before, it ended the server.
pub(super) const TEXT: usize = 4096;
/// The one for the texts of monsters and items (`ss_fread`, sstring.c).
const LONG_TEXT: usize = 16384;
/// The one for the lines of the older programs. A longer line comes in two pieces, which makes no
/// difference but for the first two bytes of the second.
pub(super) const PROGRAM_LINE: usize = 1024;
/// The one for the lists of the newer programs. The rest of a longer line is a line to the server,
/// which may begin with a number.
pub(super) const LIST_LINE: usize = 512;

/// What the reading of the files brings up besides the world.
#[derive(Default)]
pub(super) struct Findings<'a> {
    pub notes: Vec<Note>,
    /// Every number that names something. Whether it does is known when all files are read.
    pub wanted: Vec<Wanted<'a>>,
}

pub(super) struct Wanted<'a> {
    file: &'a str,
    line: usize,
    record: Option<Record>,
    pub reference: Reference,
    pub target: Target,
}

impl Wanted<'_> {
    pub fn place(&self) -> Place {
        Place {
            file: self.file.to_owned(),
            line: self.line,
            record: self.record,
        }
    }
}

pub(super) struct Reader<'a, 'f> {
    name: &'a str,
    bytes: &'a [u8],
    at: usize,
    /// Where the line or the text began that was read last. Errors are there.
    began: usize,
    /// What is left of the line that is read for numbers.
    line: &'a [u8],
    /// The number of the line that begins here, or has this byte in it.
    counted: (usize, usize),
    /// What is being described.
    pub record: Option<Record>,
    pub findings: &'f mut Findings<'a>,
}

impl<'a, 'f> Reader<'a, 'f> {
    pub fn open(
        files: &'a Files,
        name: &str,
        findings: &'f mut Findings<'a>,
    ) -> Result<Reader<'a, 'f>, LoadError> {
        let Some((name, bytes)) = files.entry(name) else {
            let place = Place {
                file: name.to_owned(),
                line: 1,
                record: None,
            };
            let problem = Problem::NoFile;
            return Err(LoadError { place, problem });
        };
        let mut reader = Reader {
            name,
            bytes,
            at: 0,
            began: 0,
            line: &[],
            counted: (0, 1),
            record: None,
            findings,
        };
        if let Some(zero) = reader.bytes.iter().position(|byte| *byte == 0) {
            reader.began = zero;
            return Err(reader.error(Problem::ZeroByte));
        }
        Ok(reader)
    }

    // ---- Where it is, and what is wrong there ----

    pub fn position(&self) -> usize {
        self.at
    }

    pub fn go_to(&mut self, position: usize) {
        self.at = position;
        self.began = position;
        self.line = &[];
    }

    fn line_number(&mut self) -> usize {
        if self.began < self.counted.0 {
            self.counted = (0, 1);
        }
        let (from, line) = self.counted;
        let passed = &self.bytes[from..self.began];
        let line = line + passed.iter().filter(|byte| **byte == b'\n').count();
        self.counted = (self.began, line);
        line
    }

    pub fn place(&mut self) -> Place {
        Place {
            file: self.name.to_owned(),
            line: self.line_number(),
            record: self.record,
        }
    }

    pub fn error(&mut self, problem: Problem) -> LoadError {
        LoadError {
            place: self.place(),
            problem,
        }
    }

    pub fn note(&mut self, oddity: Oddity) {
        let place = self.place();
        self.findings.notes.push(Note { place, oddity });
    }

    /// Notes a line that says nothing to the server, unless it is empty.
    pub fn skipped(&mut self, line: &[u8]) {
        if !without_space(line).is_empty() {
            self.note(Oddity::Skipped(line.trim_ascii_end().into()));
        }
    }

    /// Notes a number that is known to name nothing.
    pub fn dangling(&mut self, reference: Reference, target: Target) {
        self.note(Oddity::Dangling(reference, target));
    }

    /// Notes a number that should name something, to be looked up when all is read.
    pub fn want(&mut self, reference: Reference, target: Target) {
        let wanted = Wanted {
            file: self.name,
            line: self.line_number(),
            record: self.record,
            reference,
            target,
        };
        self.findings.wanted.push(wanted);
    }

    // ---- Lines ----

    /// The next line with its end, or as much of it as goes into a buffer of this size with a
    /// zero behind it: `fgets`.
    fn gets(&mut self, size: usize) -> Option<&'a [u8]> {
        let rest = &self.bytes[self.at..];
        let rest = &rest[..rest.len().min(size - 1)];
        let end = rest.iter().position(|byte| *byte == b'\n');
        let line = &rest[..end.map_or(rest.len(), |end| end + 1)];
        self.at += line.len();
        (!line.is_empty()).then_some(line)
    }

    /// Begins with the next line, if there is one, and returns it.
    pub fn next_line(&mut self, size: usize) -> Option<&'a [u8]> {
        self.began = self.at;
        self.line = self.gets(size)?;
        Some(self.line)
    }

    /// The same where there must be one, to go on with `what`.
    pub fn line(&mut self, what: &'static str) -> Result<&'a [u8], LoadError> {
        self.next_line(LINE)
            .ok_or_else(|| self.error(Problem::EndsIn(what)))
    }

    /// What is left of the line.
    pub fn rest(&self) -> &'a [u8] {
        self.line
    }

    /// Leaves out the next byte of the line, and returns it.
    pub fn letter(&mut self) -> Option<u8> {
        let (letter, rest) = self.line.split_first()?;
        self.line = rest;
        Some(*letter)
    }

    pub fn skip_space(&mut self) {
        self.line = without_space(self.line);
    }

    /// The next number of the line: `strtol`, and what the server keeps of it.
    pub fn number<T: Narrow>(&mut self, what: &'static str) -> Result<T, LoadError> {
        let Some((written, rest)) = number(self.line) else {
            return Err(self.error(Problem::NoNumber(what)));
        };
        self.line = rest;
        Ok(self.narrow(what, written))
    }

    /// The next number of the line, as a set of 64 bits: `strtoul`. It takes a minus, too.
    pub fn bits(&mut self, what: &'static str) -> Result<u64, LoadError> {
        let Some((minus, digits, rest)) = digits(self.line) else {
            return Err(self.error(Problem::NoNumber(what)));
        };
        self.line = rest;
        let number = digits.iter().try_fold(0u64, |number, digit| {
            number.checked_mul(10)?.checked_add((digit - b'0').into())
        });
        Ok(match number {
            Some(number) if minus => number.wrapping_neg(),
            Some(number) => number,
            None => u64::MAX,
        })
    }

    pub fn narrow<T: Narrow>(&mut self, what: &'static str, written: i64) -> T {
        let kept = T::lower_bits(written);
        if kept.wide() != written {
            let kept = kept.wide();
            self.note(Oddity::TooBig {
                what,
                written,
                kept,
            });
        }
        kept
    }

    // ---- Texts ----

    /// Text up to a `~` at the end of a line: `fread_string`. Each line in it ends with `\n\r`.
    /// Space behind the `~` counts as part of the end, and then the `~` stays in the text.
    pub fn text(&mut self) -> Result<Text, LoadError> {
        let (text, whole) = self.raw_text()?;
        if !whole {
            self.note(Oddity::TextCutOff);
        }
        Ok(self.read(text))
    }

    /// A line that is a text, without its end, or nothing for one that begins with a `#`:
    /// `fread_action`. A full buffer also counts as a line. Its last byte is
    /// dropped just like a newline, leaving the rest for the following text.
    pub fn text_line(&mut self) -> Result<Option<Text>, LoadError> {
        self.began = self.at;
        match self.gets(TEXT) {
            Some([text @ .., last]) if *last == b'\n' || text.len() == TEXT - 2 => {
                Ok((!text.starts_with(b"#")).then(|| self.read(text.to_vec())))
            }
            _ => Err(self.error(Problem::EndsIn("a text"))),
        }
    }

    /// The spelling kept by generate_indices. What is odd about it is not noted.
    pub fn index_text(&mut self) -> Result<Vec<u8>, LoadError> {
        self.raw_text().map(|(bytes, _)| bytes)
    }

    /// The name on the kind and in the index usually share their text. They may
    /// differ on a blank line, space after a terminator or a very long name.
    pub fn names(&mut self, index: &[u8]) -> Result<(Text, Text), LoadError> {
        let name = self.long_text()?;
        let listed = if name.as_bytes() == index {
            name.clone()
        } else {
            index.into()
        };
        Ok((name, listed))
    }

    /// The text, and whether that is all of it.
    fn raw_text(&mut self) -> Result<(Vec<u8>, bool), LoadError> {
        self.began = self.at;
        let mut text = Vec::new();
        loop {
            let Some(line) = self.gets(TEXT) else {
                return Err(self.error(Problem::EndsIn("a text")));
            };
            if text.len() + line.len() + 2 > TEXT {
                self.at -= line.len();
                self.skip_long_text()?;
                return Ok((text, false));
            }
            text.extend_from_slice(line);
            let before_last = &text[..text.len() - 1];
            let end = before_last.iter().rposition(|byte| !is_space(*byte));
            if end.is_some_and(|end| text[end] == b'~') {
                text.truncate(text.len() - 2);
                return Ok((text, true));
            }
            text.push(b'\r');
        }
    }

    /// Text of a monster or an item, up to a `~` at the end of a line: `ss_fread`. Each line in it
    /// ends with `\n\r`, and an empty one with one `\n` more. The server cuts off what is too long.
    /// Space may stand behind the `~` since patch 0086: before, the text went on, and monster 10210
    /// could not be read.
    pub fn long_text(&mut self) -> Result<Text, LoadError> {
        self.began = self.at;
        let mut text = Vec::new();
        loop {
            let Some(line) = self.gets(LONG_TEXT - 3 - text.len()) else {
                return Err(self.error(Problem::EndsIn("a text")));
            };
            let end = line.iter().rposition(|byte| !is_space(*byte));
            if let Some(end) = end.filter(|end| line[*end] == b'~') {
                text.extend_from_slice(&line[..end]);
                break;
            }
            let last = line.iter().rposition(|byte| *byte != b'\n').unwrap_or(0);
            text.extend_from_slice(&line[..=last]);
            text.extend_from_slice(b"\n\r");
            if text.len() + 5 > LONG_TEXT {
                self.note(Oddity::TextCutOff);
                self.skip_long_text()?;
                break;
            }
        }
        Ok(self.read(text))
    }

    /// The rest of a text that is too long.
    fn skip_long_text(&mut self) -> Result<(), LoadError> {
        loop {
            let Some(line) = self.gets(TEXT) else {
                return Err(self.error(Problem::EndsIn("a text")));
            };
            let ended = line.last() == Some(&b'\n') || self.at == self.bytes.len();
            let last = line.iter().rfind(|byte| !is_space(**byte));
            if ended && last == Some(&b'~') {
                return Ok(());
            }
        }
    }

    /// Notes what is odd about the bytes of a text.
    pub fn read(&mut self, text: Vec<u8>) -> Text {
        let text = Text::from(text);
        let odd = text.bytes_not_utf8();
        if odd > 0 {
            self.note(Oddity::NotUtf8(odd));
        }
        text
    }

    // ---- Numbers that do not stand on a line of their own: `fscanf` ----

    /// A whole number, and the space around it: `%d`.
    pub fn scan<T: Narrow>(&mut self, what: &'static str) -> Result<T, LoadError> {
        self.scan_optional(what)
            .ok_or_else(|| self.error(Problem::NoNumber(what)))
    }

    /// The position of a social may be missing. A failed `%d` still consumes
    /// any leading sign, leaving the next byte for its first text.
    pub fn scan_optional<T: Narrow>(&mut self, what: &'static str) -> Option<T> {
        let rest = self.scan_from();
        let Some((written, rest)) = number(rest) else {
            if matches!(rest, [b'+' | b'-', ..]) {
                self.at += 1;
            }
            return None;
        };
        self.scan_to(rest);
        Some(self.narrow(what, written))
    }

    /// A number with a decimal point, and the space around it: `%lf`.
    pub fn scan_decimal(&mut self, what: &'static str) -> Result<f64, LoadError> {
        let rest = self.scan_from();
        let end = rest.iter().position(|byte| is_space(*byte));
        let (word, rest) = rest.split_at(end.unwrap_or(rest.len()));
        let plain = |byte: &u8| byte.is_ascii_digit() || b"+-.".contains(byte);
        let number = std::str::from_utf8(word)
            .ok()
            .filter(|_| word.iter().all(plain));
        let Some(number) = number.and_then(|word| word.parse().ok()) else {
            return Err(self.error(Problem::NoNumber(what)));
        };
        self.scan_to(rest);
        Ok(number)
    }

    /// A word, or nothing at the end of the file: `%s`.
    pub fn scan_word(&mut self) -> Option<&'a [u8]> {
        self.scan_word_up_to(self.bytes.len())
    }

    /// Like `%99s`: any suffix is for the next field, even without a space.
    pub fn scan_word_up_to(&mut self, width: usize) -> Option<&'a [u8]> {
        let rest = self.scan_from();
        let rest = &rest[..rest.len().min(width)];
        let end = rest.iter().position(|byte| is_space(*byte));
        let word = &rest[..end.unwrap_or(rest.len())];
        self.at += word.len();
        (!word.is_empty()).then_some(word)
    }

    /// Whether this byte comes next, after any space.
    pub fn scan_is(&mut self, byte: u8) -> bool {
        self.scan_from().first() == Some(&byte)
    }

    /// Whether there is nothing but space any more.
    pub fn scan_ends(&mut self) -> bool {
        self.scan_from().is_empty()
    }

    /// Whether every byte was read.
    pub fn at_end(&self) -> bool {
        self.at == self.bytes.len()
    }

    /// Everything that was not read yet.
    pub fn all(&mut self) -> &'a [u8] {
        self.began = self.at;
        &self.bytes[self.at..]
    }

    fn scan_from(&mut self) -> &'a [u8] {
        self.scan_to(&self.bytes[self.at..]);
        self.began = self.at;
        &self.bytes[self.at..]
    }

    fn scan_to(&mut self, rest: &[u8]) {
        self.at = self.bytes.len() - without_space(rest).len();
    }
}

/// A number of the server, which is narrower than one of the files.
pub(super) trait Narrow: Copy {
    fn lower_bits(written: i64) -> Self;
    fn wide(self) -> i64;
}

macro_rules! narrow {
    ($($number:ty)*) => {$(
        impl Narrow for $number {
            fn lower_bits(written: i64) -> $number {
                written as $number
            }
            fn wide(self) -> i64 {
                self as i64
            }
        }
    )*};
}
narrow!(i8 u8 i16 u32 i32 i64 u64);

/// `isspace` in the C library, which also takes a vertical tab for one.
pub(crate) fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

/// What is there from the first byte on that is no space.
pub(crate) fn without_space(bytes: &[u8]) -> &[u8] {
    let start = bytes.iter().position(|byte| !is_space(*byte));
    &bytes[start.unwrap_or(bytes.len())..]
}

/// Whether there is a minus, the digits after it, and what follows.
fn digits(bytes: &[u8]) -> Option<(bool, &[u8], &[u8])> {
    let bytes = without_space(bytes);
    let (minus, bytes) = match bytes {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, bytes),
    };
    let end = bytes.iter().position(|byte| !byte.is_ascii_digit());
    let (digits, rest) = bytes.split_at(end.unwrap_or(bytes.len()));
    (!digits.is_empty()).then_some((minus, digits, rest))
}

/// `strtol`: a number that is too large becomes the largest.
pub(crate) fn number(bytes: &[u8]) -> Option<(i64, &[u8])> {
    let (minus, digits, rest) = digits(bytes)?;
    let sign = if minus { -1 } else { 1 };
    let number = digits.iter().try_fold(0i64, |number, digit| {
        number
            .checked_mul(10)?
            .checked_add(sign * i64::from(digit - b'0'))
    });
    let farthest = if minus { i64::MIN } else { i64::MAX };
    Some((number.unwrap_or(farthest), rest))
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// What is kept of a number is the lower bits of it, and it is another number if and only if
    /// the server has no room for the one in the file: then there is a note.
    macro_rules! keeps_the_lower_bits {
        ($($proof:ident $number:ty;)*) => {$(
            #[kani::proof]
            fn $proof() {
                let written: i64 = kani::any();
                let kept = <$number>::lower_bits(written);
                let fits = <$number>::try_from(written).is_ok();
                assert!((kept.wide() == written) == fits);
                // They differ by a multiple of 2 to the number of bits.
                let lost = written.wrapping_sub(kept.wide());
                assert!(lost.trailing_zeros() >= <$number>::BITS);
                kani::cover!(fits && written != 0, "a number that fits");
                kani::cover!(!fits && kept != 0, "a number that does not");
            }
        )*};
    }

    keeps_the_lower_bits! {
        an_i8_has_the_lower_bits i8;
        a_u8_has_the_lower_bits u8;
        an_i16_has_the_lower_bits i16;
        a_u32_has_the_lower_bits u32;
        an_i32_has_the_lower_bits i32;
    }
}
