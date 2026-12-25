//! The file with the letters of a player: `next_letter`, `count_letters` and `write_letters` in
//! mail.c.
//!
//! A letter has five lines: a number that says what it is, who sent it, to whom, when, and how many
//! bytes come after them. Those are the item.
//!
//! A server that was killed in the middle could leave a part of a letter behind the others, before it
//! wrote the file anew each time. Whoever sent it still has the item, so it is none. Whatever else is
//! wrong with a file is [`Damaged`], and then nobody knows how many letters there are.

use crate::save::{self, Item, TooLong};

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
    while let Some((letter, behind)) = next(left)? {
        found.letters.push(letter);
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
    let item = save::write_item(item)?;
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

/// The first letter of these and what is behind it. None if there is no whole one any more.
fn next(mut file: &[u8]) -> Result<Option<(Letter<'_>, &[u8])>, Damaged> {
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
    let [from, _to, _sent_at, size] = lines;
    let size = number(size).ok_or(Damaged)?;
    // It was 0 until all of the item was written.
    let fits = usize::try_from(size).ok().filter(|size| *size > 0);
    let Some((item, behind)) = fits.and_then(|size| file.split_at_checked(size)) else {
        return Ok(None);
    };
    Ok(Some((Letter { from, item }, behind)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::{LongText, Problem, read_item, write_item};

    fn bow() -> Item {
        Item {
            number: 3022,
            values: [1, -2, 3, i32::MIN],
            name: LongText::cut(b"bow long").0,
            description: LongText::cut(&[b'x'; 4095]).0,
            ..Item::default()
        }
    }

    #[test]
    fn an_item_is_read_as_it_was_written() {
        let bytes = write_item(&bow()).unwrap();
        assert_eq!(bytes[..4], [33, 0, 206, 11]);
        assert_eq!(read_item(&bytes), Ok((bow(), Vec::new())));
        for length in 0..bytes.len() {
            let damage = read_item(&bytes[..length]).unwrap_err();
            assert_eq!(damage.problem, Problem::Ends, "{length}");
        }
        let mut later = bytes.clone();
        later[0] = 34;
        let damage = read_item(&later).unwrap_err();
        assert_eq!(damage.problem, Problem::Version(34));
        // Somebody has to say that something is behind it.
        let (item, notes) = read_item(&[&bytes[..], b"more"].concat()).unwrap();
        assert_eq!((item, notes.len()), (bow(), 1));
    }

    #[test]
    fn wherever_a_file_ends_the_letters_before_count() {
        let one = add(b"", b"Ann", b"ben", 7, &bow()).unwrap();
        let two = add(&one, b"Cid", b"ben", -8, &Item::default()).unwrap();
        assert!(two.starts_with(b"305419783\nAnn\nben\n7\n0000"));
        for length in 0..=two.len() {
            let found = read(&two[..length]).unwrap();
            let count = usize::from(length >= one.len()) + usize::from(length == two.len());
            assert_eq!(found.letters.len(), count, "{length}");
            assert_eq!(found.whole.len(), [0, one.len(), two.len()][count]);
            assert_eq!(found.has_half, length != found.whole.len(), "{length}");
            for (letter, from) in found.letters.iter().zip([b"Ann", b"Cid"]) {
                assert_eq!(letter.from, from);
                assert!(read_item(letter.item).is_ok());
            }
        }
    }

    #[test]
    fn whatever_else_is_wrong_is_said() {
        let long = [b'x'; 1100];
        for file in [
            &b"305419782\nAnn\nben\n7\n1\nx"[..],
            b"305419783 \nAnn\nben\n7\n1\nx",
            b"3054x",
            b"305419783\nAnn\nben\n7\n-1\nx",
            b"305419783\nAnn\nben\n7\nno\nx",
            b"305419783\nA\0n\nben\n7\n1\nx",
            &[&b"305419783\n"[..], &long, b"\nben\n7\n1\nx"].concat(),
        ] {
            assert_eq!(read(file), Err(Damaged), "{}", file.escape_ascii());
        }
        for (file, item) in [
            (&b"305419783\n\n\n\n +1 x\nx"[..], Some(&b"x"[..])),
            (b"305419783\n\n\n\n-0\nx", None),
            (b"305419783\n\n\n\n99999999999999999999999\nx", None),
        ] {
            let found = read(file).unwrap();
            assert_eq!(found.letters.first().map(|letter| letter.item), item);
        }
    }
}
