//! What somebody typed to mean somebody or something, read once: `isname`, `get_number`, `getall`
//! and `getabunch` in `util_str.c`.

use std::num::NonZeroU32;

/// One of those that a name means: `sword`, or `2.sword` for the second one.
///
/// ```
/// use game::find::Wanted;
///
/// let second = Wanted::read(b"2.sword");
/// assert_eq!((second.typed(), second.name()), (&b"2.sword"[..], &b"sword"[..]));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted<'a> {
    typed: &'a [u8],
    /// Nothing for what is no number, as in `x.sword`: that means nobody.
    nth: Option<NonZeroU32>,
    name: &'a [u8],
}

impl<'a> Wanted<'a> {
    /// What is before the first dot is the number, if anything is behind that.
    pub fn read(word: &'a [u8]) -> Wanted<'a> {
        let dot = word.iter().position(|byte| *byte == b'.');
        let (nth, name) = match dot {
            Some(dot) if dot + 1 < word.len() => (whole_number(&word[..dot]), &word[dot + 1..]),
            _ => (Some(1), word),
        };
        // No list is so long that a number below 0, or 0, means one of those in it.
        let nth = nth.and_then(|nth| NonZeroU32::new(u32::try_from(nth).ok()?));
        Wanted {
            typed: word,
            nth,
            name,
        }
    }

    pub fn typed(self) -> &'a [u8] {
        self.typed
    }

    /// Without the number.
    pub fn name(self) -> &'a [u8] {
        self.name
    }

    /// Whether whoever typed it means themselves.
    pub(super) fn is_oneself(self) -> bool {
        self.typed.eq_ignore_ascii_case(b"self") || self.typed.eq_ignore_ascii_case(b"me")
    }

    /// Which one of those with the name it is, from 1. 0 means nobody.
    pub fn nth(self) -> u32 {
        self.nth.map_or(0, NonZeroU32::get)
    }

    /// The one that is meant of all these, in the order in which they come. Only those that
    /// `counts` says count.
    pub(super) fn among<T: Copy>(
        self,
        all: impl IntoIterator<Item = T>,
        counts: impl Fn(T) -> bool,
    ) -> Option<T> {
        let mut left = self.nth?.get();
        for one in all {
            if counts(one) {
                left -= 1;
                if left == 0 {
                    return Some(one);
                }
            }
        }
        None
    }
}

/// How much somebody asks for, in a command that takes more than one thing.
///
/// ```
/// use game::find::{Asked, Wanted};
///
/// let bread = Wanted::read(b"bread");
/// assert_eq!(Asked::read(b"all"), Asked::Everything);
/// assert_eq!(Asked::read(b"all.bread"), Asked::Every(bread));
/// assert_eq!(Asked::read(b"3*bread"), Asked::Some(3, bread));
/// assert_eq!(Asked::read(b"bread"), Asked::One(bread));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked<'a> {
    Everything,
    /// One after the other, until none is found.
    Every(Wanted<'a>),
    /// As many, one after the other: from 1 to 9.
    Some(u8, Wanted<'a>),
    One(Wanted<'a>),
}

impl<'a> Asked<'a> {
    pub fn read(word: &'a [u8]) -> Asked<'a> {
        if word.eq_ignore_ascii_case(b"all") {
            return Asked::Everything;
        }
        // Only in small letters.
        if let Some(name @ [_, ..]) = word.strip_prefix(b"all.") {
            return Asked::Every(Wanted::read(name));
        }
        match some(word) {
            Some((count, name)) => Asked::Some(count, Wanted::read(name)),
            None => Asked::One(Wanted::read(word)),
        }
    }
}

/// `3*bread`. More than 9 are 9, and less than 1 is no number.
fn some(word: &[u8]) -> Option<(u8, &[u8])> {
    let star = word.iter().position(|byte| *byte == b'*')?;
    let (count, name) = (&word[..star], &word[star + 1..]);
    let count = match count.strip_prefix(b"+").unwrap_or(count) {
        b"" => return None,
        digits => whole_number(digits)?,
    };
    match name {
        b"" => None,
        _ if count < 1 => None,
        _ => Some((count.min(9) as u8, name)),
    }
}

/// `atoi` for what is nothing but digits, and 0 for no digit at all. What does not fit keeps its low
/// 32 bits, and what does not fit into 64 bits is the most that does before.
fn whole_number(digits: &[u8]) -> Option<i32> {
    let mut value: i64 = 0;
    for byte in digits {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value.saturating_mul(10);
        value = value.saturating_add((byte - b'0').into());
    }
    Some(value as i32)
}

/// Whether somebody or something with these names is meant by `name`: each of its words is one
/// of theirs, and no two are the same one of theirs. With a dot at the end, it has to have as
/// many words. `isname`.
pub fn is_named(name: &[u8], names: &[u8]) -> bool {
    let mut wanted = words(name);
    let mut left = words(names);
    if let Some(last) = wanted.last_mut()
        && let [before @ .., b'.'] = *last
    {
        *last = before;
        if wanted.len() != left.len() {
            return false;
        }
    }
    wanted.iter().all(|word| {
        let same = left.iter().position(|name| name.eq_ignore_ascii_case(word));
        same.map(|place| left.swap_remove(place)).is_some()
    })
}

/// A text of separators alone is one word.
fn words(text: &[u8]) -> Vec<&[u8]> {
    let separates = |byte: &u8| matches!(byte, b'-' | b' ' | b'\t' | b'\n' | b'\r' | b',');
    let words = text.split(separates).filter(|word| !word.is_empty());
    let words: Vec<_> = words.collect();
    if words.is_empty() { vec![text] } else { words }
}

/// The letters that a list of names begins with: `fname`. For somebody `old-man`, that is `old`.
pub fn first_letters(names: &[u8]) -> &[u8] {
    let end = names.iter().position(|byte| !byte.is_ascii_alphabetic());
    &names[..end.unwrap_or(names.len())]
}

/// The word that `generic_find` looks for in a text: the last one, or the first `the`, `in`, `on` or
/// `at`. It was to pass over these, and stops at them. After a space at the end, there is none.
pub(super) fn word_to_find(text: &[u8]) -> &[u8] {
    const STOPS: [&[u8]; 4] = [b"the", b"in", b"on", b"at"];
    /// What is longer is cut.
    const LONGEST: usize = 255;
    let mut word: &[u8] = b"";
    let mut rest = text;
    while !rest.is_empty() {
        let begin = rest.iter().position(|byte| *byte != b' ');
        rest = &rest[begin.unwrap_or(rest.len())..];
        let end = rest.iter().position(|byte| *byte == b' ');
        let end = end.unwrap_or(rest.len());
        word = &rest[..end.min(LONGEST)];
        rest = &rest[end..];
        if STOPS.iter().any(|stop| word.eq_ignore_ascii_case(stop)) {
            break;
        }
    }
    word
}
