//! The file with the letters of a player: `next_letter`, `count_letters` and `write_letters` in
//! mail.c.
//!
//! A letter has five lines: a number that says what it is, who sent it, to whom, when, and how many
//! bytes come after them. Those are the item.
//!
//! A server that was killed in the middle could leave a part of a letter behind the others, before it
//! wrote the file anew each time. Whoever sent it still has the item, so it is none. Whatever else is
//! wrong with a file is [`Damaged`], and then nobody knows how many letters there are.

use crate::{Item, TooLong, read_item, write_item};

/// The first line of each letter. The number before it had only a part of the item.
const MAGIC: &[u8] = b"305419783";
/// Of the bytes of a line, with its end: `MAX_INPUT_LENGTH`, less one.
const LONGEST_LINE: usize = 1023;

/// A letter that is whole. Its item can be damaged all the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letter<'a> {
    pub from: &'a [u8],
    pub item: &'a [u8],
}

/// All letters of a player, from the oldest to the newest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found<'a> {
    pub letters: Vec<Letter<'a>>,
    /// The bytes of these.
    pub whole: &'a [u8],
    /// Behind them there is a part of another one.
    pub has_half: bool,
}

/// This is no file with letters, or something in it is not where it has to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged;

pub fn read(file: &[u8]) -> Result<Found<'_>, Damaged> {
    let mut found = Found::default();
    let mut left = file;
    while let Some((envelope, behind)) = next(left)? {
        found.letters.push(envelope.letter);
        left = behind;
    }
    found.whole = &file[..file.len() - left.len()];
    found.has_half = !left.is_empty();
    Ok(found)
}

/// One more letter behind these, which are whole.
pub fn add(
    whole: &[u8],
    from: &[u8],
    to: &[u8],
    sent_at: i64,
    item: &Item,
) -> Result<Vec<u8>, TooLong> {
    let item = write_item(item)?;
    let (sent_at, size) = (sent_at.to_string(), format!("{:010}", item.len()));
    let lines = [MAGIC, from, to, sent_at.as_bytes(), size.as_bytes()];
    let mut file = whole.to_vec();
    for line in lines {
        file.extend_from_slice(line);
        file.push(b'\n');
    }
    file.extend(item);
    Ok(file)
}

/// What the server reads as a line: `mail_line`.
enum Line<'a> {
    Whole(&'a [u8]),
    /// The file ends in it. What comes behind a byte 0 is not seen.
    Ends(&'a [u8]),
    /// It is too long, or has a byte 0.
    Damaged,
}

fn line<'a>(file: &mut &'a [u8]) -> Line<'a> {
    let most = &file[..file.len().min(LONGEST_LINE)];
    let end = most.iter().position(|byte| *byte == b'\n');
    let taken = &most[..end.unwrap_or(most.len())];
    let zero = taken.iter().position(|byte| *byte == 0);
    match end {
        Some(end) if zero.is_none() => {
            *file = &file[end + 1..];
            Line::Whole(taken)
        }
        None if most.len() < LONGEST_LINE => Line::Ends(&taken[..zero.unwrap_or(taken.len())]),
        _ => Line::Damaged,
    }
}

/// Only recovery needs the address and date written by the sender.
struct Envelope<'a> {
    letter: Letter<'a>,
    to: &'a [u8],
    when: &'a [u8],
}

/// The first letter of these and what is behind it. None if there is no whole one any more.
fn next(mut file: &[u8]) -> Result<Option<(Envelope<'_>, &[u8])>, Damaged> {
    match line(&mut file) {
        Line::Whole(MAGIC) => {}
        Line::Ends(part) if MAGIC.starts_with(part) => return Ok(None),
        _ => return Err(Damaged),
    }
    let mut lines = [&[][..]; 4];
    for one in &mut lines {
        *one = match line(&mut file) {
            Line::Whole(whole) => whole,
            Line::Ends(_) => return Ok(None),
            Line::Damaged => return Err(Damaged),
        };
    }
    let [from, to, when, size] = lines;
    let size = number(size).ok_or(Damaged)?;
    // It was 0 until all of the item was written.
    let fits = usize::try_from(size).ok().filter(|size| *size > 0);
    let Some((item, behind)) = fits.and_then(|size| file.split_at_checked(size)) else {
        return Ok(None);
    };
    let envelope = Envelope {
        letter: Letter { from, item },
        to,
        when,
    };
    Ok(Some((envelope, behind)))
}

/// The parties named by the last whole letter of an interrupted delivery.
pub struct Posted<'a> {
    pub from: &'a [u8],
    pub to: &'a [u8],
    /// What the writer copied before appending this letter.
    pub earlier: &'a [u8],
}

/// A committed delivery must end in exactly what [`add`] could have written.
/// Earlier letters were copied as they stood. Only their boundaries matter.
pub fn posted(bytes: &[u8]) -> Result<Posted<'_>, Damaged> {
    let mut file = bytes;
    while let Some((envelope, behind)) = next(file)? {
        if !behind.is_empty() {
            file = behind;
            continue;
        }
        let Envelope { letter, to, when } = envelope;
        let Letter { from, item } = letter;
        let (item, notes) = read_item(item).map_err(|_| Damaged)?;
        let when = std::str::from_utf8(when).map_err(|_| Damaged)?;
        let sent_at = when.parse::<i64>().map_err(|_| Damaged)?;
        let written = add(&[], from, to, sent_at, &item).map_err(|_| Damaged)?;
        if !notes.is_empty() || written != file {
            return Err(Damaged);
        }
        let earlier = &bytes[..bytes.len() - file.len()];
        return Ok(Posted { from, to, earlier });
    }
    Err(Damaged)
}

/// The number that a line begins with, as `sscanf` reads it, if it is not below 0.
fn number(line: &[u8]) -> Option<u64> {
    let is_space = |byte: &u8| matches!(byte, b' ' | b'\t'..=b'\r');
    let start = line.iter().position(|byte| !is_space(byte))?;
    let (is_below, digits) = match line[start..].split_at(1) {
        (b"-", digits) => (true, digits),
        (b"+", digits) => (false, digits),
        _ => (false, &line[start..]),
    };
    let digits = digits.iter().take_while(|byte| byte.is_ascii_digit());
    let digit = |byte: &u8| u64::from(byte - b'0');
    let number = digits.map(digit).fold(None, |number: Option<u64>, digit| {
        let tens = number.unwrap_or(0).saturating_mul(10);
        Some(tens.saturating_add(digit))
    });
    number.filter(|number| !is_below || *number == 0)
}
