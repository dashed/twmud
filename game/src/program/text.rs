//! What the C++ server makes of the letters in a program: its small functions in `util_str.c`,
//! and those of the C library that it calls.

use crate::commands::{is_space, without_space};
use crate::world::template;

/// The number that a text begins with, after any space: `atoi`, which gives 0 for what is none and
/// keeps the low 32 bits of what is too large.
pub(super) fn small_number(text: &[u8]) -> i32 {
    template::number(text).map_or(0, |(number, _)| number as i32)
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
