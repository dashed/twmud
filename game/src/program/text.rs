//! What the C++ server makes of the letters in a program: its small functions in `util_str.c`,
//! and those of the C library that it calls.

use crate::world::template;

/// Whether this can be part of a name in the newer language.
pub(super) fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The number that a text begins with, after any space, or nothing if it does not begin with one.
/// What does not fit is the nearest number that does.
pub(super) fn number(text: &[u8]) -> Option<i64> {
    template::number(text).map(|(number, _)| number)
}

/// The number as the older language takes one: `atoi`, which gives 0 for what is none and keeps
/// the low 32 bits of what is too large.
pub(super) fn small_number(text: &[u8]) -> i32 {
    number(text).unwrap_or(0) as i32
}

/// Digits with at most one dot, also none at all: `is_number`.
pub(crate) fn is_number(text: &[u8]) -> bool {
    let dots = text.iter().filter(|byte| **byte == b'.').count();
    dots < 2
        && text
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b'.')
}

/// Where a pattern begins in a text, at `from` or after it. Capital letters make no difference.
/// `FindSubStr` in `mobprog2.c`.
pub fn find(text: &[u8], pattern: &[u8], from: usize) -> Option<usize> {
    let rest = text.get(from..)?;
    if pattern.is_empty() {
        return Some(from);
    }
    let mut places = rest.windows(pattern.len());
    let found = places.position(|place| place.eq_ignore_ascii_case(pattern));
    found.map(|place| from + place)
}
