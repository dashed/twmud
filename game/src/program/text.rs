//! What the C++ server makes of the letters in a program: its small functions in `util_str.c`,
//! and those of the C library that it calls.

/// `isspace`, which also takes a vertical tab for one.
pub(super) fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

pub(super) fn without_space(text: &[u8]) -> &[u8] {
    let start = text.iter().position(|byte| !is_space(*byte));
    &text[start.unwrap_or(text.len())..]
}

/// Whether this can be part of a name in the newer language.
pub(super) fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The number that a text begins with, after any space, or nothing if it does not begin with
/// one. What does not fit is the nearest number that does.
pub fn number(text: &[u8]) -> Option<i64> {
    let text = without_space(text);
    let (negative, digits) = match text {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, text),
    };
    if !digits.first()?.is_ascii_digit() {
        return None;
    }
    let digits = digits.iter().take_while(|byte| byte.is_ascii_digit());
    let value = digits.fold(0_i128, |value, digit| {
        (value * 10 + i128::from(digit - b'0')).min(1 << 64)
    });
    let value = if negative { -value } else { value };
    Some(value.clamp(i64::MIN.into(), i64::MAX.into()) as i64)
}

/// The number as the older language takes one: `atoi`, which gives 0 for what is none and keeps
/// the low 32 bits of what is too large.
pub(super) fn small_number(text: &[u8]) -> i32 {
    number(text).unwrap_or(0) as i32
}

/// Digits with at most one dot, also none at all: `is_number`.
pub(super) fn is_number(text: &[u8]) -> bool {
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

/// The letters that a name begins with: `fname`. For somebody `old-man`, that is `old`.
pub fn first_letters(name: &[u8]) -> &[u8] {
    let end = name.iter().position(|byte| !byte.is_ascii_alphabetic());
    &name[..end.unwrap_or(name.len())]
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

/// The first word in small letters, and what follows it. Some words are passed over, as in
/// `give it to him`: `one_argument`. Without a word it is empty.
pub(super) fn first_word(mut line: &[u8]) -> (Vec<u8>, &[u8]) {
    const PASSED_OVER: [&[u8]; 7] = [b"in", b"from", b"with", b"the", b"on", b"at", b"to"];
    loop {
        line = without_space(line);
        let end = line.iter().position(|byte| is_space(*byte));
        let (word, rest) = line.split_at(end.unwrap_or(line.len()));
        let word = word.to_ascii_lowercase();
        if !PASSED_OVER.contains(&&word[..]) {
            return (word, rest);
        }
        line = rest;
    }
}

/// A text without the codes for its colours, as `format_string` in `comm.c` gives it to somebody
/// who sees none. `$$` is a `$`.
pub(super) fn without_colours(text: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(text.len());
    let mut rest = text.iter();
    while let Some(byte) = rest.next() {
        match (byte, rest.as_slice().first()) {
            (b'$', Some(b'C' | b'c')) => {
                rest.nth(1);
            }
            (b'$', Some(b'$')) => {
                rest.next();
                plain.push(b'$');
            }
            // Any other letter behind it stays too.
            _ => plain.push(*byte),
        }
    }
    plain
}
