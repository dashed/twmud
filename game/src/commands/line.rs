//! What a line means: its first word, the rest, and the alias that it may stand for. All of it is
//! `command_interpreter` in `interpreter.c`.

use super::table::{Command, Handler};
use super::typing::LONGEST_LINE;
use crate::world::live::Aliases;
use crate::world::template::{is_space, without_space};

/// The most of a first word that is looked at. What follows is left out, and is not part of the
/// argument either.
const LONGEST_WORD: usize = 255;
/// The most that an alias may give, with what was typed after it and an end.
const LONGEST_EXPANSION: usize = 200;

/// What the interpreter takes for one line, whoever it comes from. A program can put more together
/// than anybody can type, but no command gets it: the rest is left out here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Line<'a>(&'a [u8]);

impl<'a> Line<'a> {
    pub(super) fn of(line: &'a [u8]) -> Line<'a> {
        Line(&line[..line.len().min(LONGEST_LINE)])
    }

    pub(super) fn bytes(self) -> &'a [u8] {
        self.0
    }
}

/// A line in two parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words<'a> {
    /// The first word in small letters, or one of `'`, `:` and `;`, which need no space after
    /// them. Never empty.
    pub word: Vec<u8>,
    /// Everything after it, as it was typed, also the space between the two: `say  Hi` gives
    /// `  Hi`, and `'Hi` gives `Hi`.
    pub argument: &'a [u8],
}

impl Words<'_> {
    /// Nothing for a line without any word. A line holds no byte 0.
    pub(super) fn of(line: Line<'_>) -> Option<Words<'_>> {
        let line = without_space(line.bytes());
        let first = *line.first()?;
        if is_shorthand(first) {
            return Some(Words {
                word: vec![first],
                argument: &line[1..],
            });
        }
        let (word, argument) = first_word(line);
        Some(Words { word, argument })
    }
}

/// Words that say nothing about who or what is meant: `fill` in util_str.c.
const FILL: [&[u8]; 7] = [b"in", b"from", b"with", b"the", b"on", b"at", b"to"];

/// Whether this is one of them. It must be in small letters: `fill_word`.
pub fn says_nothing(word: &[u8]) -> bool {
    FILL.contains(&word)
}

/// The first word of an argument that means somebody or something, in small letters, and what
/// follows it: `one_argument` in util_str.c. `on the Orc now` gives `orc`. The word is empty if
/// there is none.
pub fn first_that_counts(argument: &[u8]) -> (Vec<u8>, &[u8]) {
    let mut rest = argument;
    loop {
        let (word, behind) = first_word(without_space(rest));
        if !says_nothing(&word) {
            return (word, behind);
        }
        rest = behind;
    }
}

/// All of an argument as it was typed, without the spaces in front: `only_argument` in util_str.c, and
/// what a function comes to that skips the spaces by itself.
///
/// A command that reads its argument so finds nobody by `the orc`, nor by `orc now`. The other way to read
/// a name is [`first_that_counts`]. Which one a command takes is up to its function in the server, and
/// shows in nothing but such lines, so each is typed in both of these ways to both servers:
/// `stories::names_are_read_the_same`.
pub fn whole(argument: &[u8]) -> &[u8] {
    without_space(argument)
}

/// The first word of an argument as it was typed, and what follows it from its first word on:
/// `half_chop` in util_str.c.
pub(crate) fn halves(argument: &[u8]) -> (&[u8], &[u8]) {
    let argument = without_space(argument);
    let end = argument.iter().position(|b| is_space(*b));
    let (word, rest) = argument.split_at(end.unwrap_or(argument.len()));
    (word, without_space(rest))
}

/// `atoi` for what is nothing but digits, and 0 for no digit at all. What does not fit keeps its low
/// 32 bits, and what does not fit into 64 bits is the most that does before.
pub(crate) fn whole_number(digits: &[u8]) -> Option<i32> {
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

/// A digit or more, or none for 0, and maybe a dot with more of them, which say nothing: what
/// `is_number` lets through to `atoi`.
pub(crate) fn only_a_number(word: &[u8]) -> Option<i32> {
    let mut parts = word.split(|byte| *byte == b'.');
    let whole = whole_number(parts.next()?);
    let behind = parts.next().unwrap_or_default();
    match parts.next() {
        Some(_) => None,
        None => whole_number(behind).and(whole),
    }
}

/// Whether this is the beginning of the word, however it is written: `is_abbrev`.
pub(crate) fn begins(typed: &[u8], word: impl AsRef<[u8]>) -> bool {
    let start = word.as_ref().get(..typed.len());
    !typed.is_empty() && start.is_some_and(|start| start.eq_ignore_ascii_case(typed))
}

/// The number that an argument begins with, as `sscanf` reads it with `%d`: `12abc` has 12. None if
/// there is none. One with too many digits becomes the largest that there is, in 64 bits, and the
/// server keeps the lower half of that: 4294967297 is 1.
pub(crate) fn number(argument: &[u8]) -> Option<i32> {
    long_number(argument).map(|number| number as i32)
}

/// The number of a word that begins with a digit, where the server asks for one before it reads the rest:
/// all 64 bits of it, as `atol` gives them. Of `atoi`, it keeps the lower half.
pub(crate) fn without_sign(word: &[u8]) -> Option<i64> {
    word.first().filter(|first| first.is_ascii_digit())?;
    long_number(word)
}

/// The same with all 64 bits, as `atol` gives them. It gives 0 for what is no number.
pub(crate) fn long_number(argument: &[u8]) -> Option<i64> {
    super::scan_number(argument).map(|(number, _)| number)
}

/// With `%i`, a leading zero means octal and `0x` means hexadecimal. Even `0x` by itself gives zero.
pub(crate) fn auto_number(argument: &[u8]) -> Option<i32> {
    let text = without_space(argument);
    let (is_below_zero, digits) = match text {
        [b'-', digits @ ..] => (true, digits),
        [b'+', digits @ ..] | digits => (false, digits),
    };
    digits.first().filter(|digit| digit.is_ascii_digit())?;
    let (base, digits) = match digits {
        [b'0', b'x' | b'X', rest @ ..] => (16, rest),
        [b'0', ..] => (8, digits),
        _ => return number(argument),
    };
    let mut number = 0_i64;
    for &byte in digits {
        let Some(digit) = char::from(byte).to_digit(base) else {
            break;
        };
        let digit = i64::from(digit);
        let digit = if is_below_zero { -digit } else { digit };
        number = number.saturating_mul(i64::from(base)).saturating_add(digit);
    }
    Some(number as i32)
}

/// The line that is meant when this follows an alias for this line, or nothing if it is too long.
pub(super) fn expand(line: &[u8], argument: &[u8]) -> Option<Vec<u8>> {
    let line = [line, b" ", argument].concat();
    (line.len() < LONGEST_EXPANSION).then_some(line)
}

/// The line as a log may keep it. A god's `chpwd NAME PASSWORD` keeps the name and not the
/// password, and what follows an alias for `chpwd` is left out as a whole. `aliases` are those
/// that this line may use.
pub(super) fn loggable(line: Line<'_>, aliases: Option<&Aliases>) -> Vec<u8> {
    let line = line.bytes();
    // Not `Words`: this looks at the word before any of its rules.
    let (word, rest) = first_word(without_space(line));
    let secret = if changes_password(&word) {
        let name = without_space(rest);
        let end = name.iter().position(|b| is_space(*b));
        &name[end.unwrap_or(name.len())..]
    } else if aliases
        .and_then(|aliases| aliases.line_for(&word))
        .is_some_and(|line| changes_password(&first_word(without_space(line)).0))
    {
        rest
    } else {
        &[]
    };
    if secret.is_empty() {
        return line.to_vec();
    }
    [&line[..line.len() - secret.len()], b" >>SECRET<<"].concat()
}

/// Whether a word selects `chpwd`.
fn changes_password(word: &[u8]) -> bool {
    let shorthand = word.first().is_some_and(|b| is_shorthand(*b));
    !shorthand && Command::find(word).is_some_and(|c| c.handler() == Handler::Passwd)
}

/// Whether the whole word can reach the table as it is written.
pub(super) const fn can_be_typed(word: &[u8]) -> bool {
    if word.is_empty()
        || word.len() > LONGEST_LINE
        || word.len() > LONGEST_WORD
        || super::typing::recall(word).is_some()
        || (is_shorthand(word[0]) && word.len() != 1)
    {
        return false;
    }
    let mut at = 0;
    while at < word.len() {
        if !word[at].is_ascii_graphic() || word[at].is_ascii_uppercase() {
            return false;
        }
        at += 1;
    }
    true
}

const fn is_shorthand(byte: u8) -> bool {
    matches!(byte, b'\'' | b':' | b';')
}

/// The text after any blanks. A tab is none here, as where the server skips `' '` alone.
pub(crate) fn without_blanks(text: &[u8]) -> &[u8] {
    let start = text.iter().position(|byte| *byte != b' ');
    &text[start.unwrap_or(text.len())..]
}

/// The word that a line begins with, in small letters, and what follows it.
fn first_word(line: &[u8]) -> (Vec<u8>, &[u8]) {
    let end = line.iter().position(|b| is_space(*b));
    let (word, rest) = line.split_at(end.unwrap_or(line.len()));
    let word = &word[..word.len().min(LONGEST_WORD)];
    (word.to_ascii_lowercase(), rest)
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn signs(split: impl FnOnce(u8) -> bool) {
        let first = kani::any::<u8>();
        let next = kani::any::<u8>();
        kani::cover!(first == 39 && next == b'A', "say");
        kani::cover!(first == 58 && next == b'w', "emote");
        kani::cover!(first == 59 && next == b'h', "think");
        kani::cover!(first == b'w', "ordinary word");
        let alone = matches!(first, 39 | 58 | 59);
        assert!(split(first) == alone);
        if alone && next != 0 {
            let text = [b' ', first, next];
            let words = Words::of(Line::of(&text)).unwrap();
            assert!(words.word.as_slice() == [first]);
            assert!(words.argument == [next]);
        }
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn a_mark_and_its_very_next_byte() {
        signs(is_shorthand);
    }

    #[kani::proof]
    #[kani::unwind(5)]
    #[kani::should_panic]
    fn requiring_a_space_after_think_is_noticed() {
        signs(|first| first != b';' && is_shorthand(first));
    }
}
