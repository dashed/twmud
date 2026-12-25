//! What somebody typed to mean somebody or something, read once: `isname`, `get_number`, `getall`
//! and `getabunch` in `util_str.c`.

use std::num::NonZeroU32;

use crate::commands::whole_number;
use crate::world::template::without_space;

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
/// let recall = Wanted::read(b"scroll recall");
/// assert_eq!(Asked::read(b"2*scroll recall"), Asked::Some(2, recall));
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
    /// What was typed for the name, without `all.` or a count. None if they mean everything.
    pub fn name(self) -> Option<&'a [u8]> {
        match self {
            Asked::Everything => None,
            Asked::Every(wanted) | Asked::Some(_, wanted) | Asked::One(wanted) => {
                Some(wanted.typed())
            }
        }
    }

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

    /// The same for a command to which `all` alone is a name like any other.
    pub fn of_a_name(word: &'a [u8]) -> Asked<'a> {
        match Asked::read(word) {
            Asked::Everything => Asked::One(Wanted::read(word)),
            asked => asked,
        }
    }
}

/// `3*bread`, or `3*scroll recall`. More than 9 are 9, and less than 1 is no number.
fn some(word: &[u8]) -> Option<(u8, &[u8])> {
    let star = word.iter().position(|byte| *byte == b'*')?;
    let (count, name) = (&word[..star], &word[star + 1..]);
    let count = match count.strip_prefix(b"+").unwrap_or(count) {
        b"" => return None,
        digits => whole_number(digits)?,
    };
    let name = without_space(name);
    match name {
        b"" => None,
        _ if count < 1 => None,
        _ => Some((count.min(9) as u8, name)),
    }
}

/// What a word means to somebody of this level, in a list of what is called so and is for which level on,
/// the lowest first. Without a word it is the last that is for them, or the first of all: `FindPoly`.
pub fn best_named<'a, T>(all: &'a [(&str, u8, T)], word: &[u8], level: u8) -> Option<&'a T> {
    let mut can = all.iter().filter(|(_, from, _)| *from <= level);
    let best = match word.is_empty() {
        true => can.next_back().or(all.first()),
        false => can.find(|(names, ..)| is_named(word, names.as_bytes())),
    };
    best.map(|(.., what)| what)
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

/// The letters that a list of names begins with, up to 99 of them: `fname`. For somebody
/// `old-man`, that is `old`.
pub fn first_letters(names: &[u8]) -> &[u8] {
    const MOST: usize = 99;
    let end = names.iter().position(|byte| !byte.is_ascii_alphabetic());
    &names[..end.unwrap_or(names.len()).min(MOST)]
}

/// The word that `generic_find` looks for in a text: the last one, but for `the`, `in`, `on` and `at`.
pub(super) fn word_to_find(text: &[u8]) -> &[u8] {
    const SMALL: [&[u8]; 4] = [b"the", b"in", b"on", b"at"];
    /// What is longer is cut.
    const LONGEST: usize = 255;
    let is_small = |word: &[u8]| SMALL.iter().any(|small| word.eq_ignore_ascii_case(small));
    let words = text.split(|byte| *byte == b' ');
    let mut words = words.map(|word| &word[..word.len().min(LONGEST)]);
    let last = words.rfind(|word| !word.is_empty() && !is_small(word));
    last.unwrap_or_default()
}
