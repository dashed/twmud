//! Colors in a text: `$CR` and so on, `format_string` in `comm.c`.
//!
//! It knows bytes only, and nobody who reads them: the menu needs it as well as the game.

pub(crate) mod sign;

use sign::{Sign, is_twice, sign};

pub(crate) const NORMAL: &str = "\x1b[0m";
pub(crate) const RED: &str = "\x1b[31m";
pub(crate) const GREEN: &str = "\x1b[32m";
pub(crate) const MAGENTA: &str = "\x1b[35m";
pub(crate) const CYAN: &str = "\x1b[36m";

/// The text as a client gets it. `$C` and a letter is a color, and `$c` and a letter one behind
/// the text; both are left out for whoever sees none, and a letter that is no color always. `$$`
/// is one `$`, and any other `$` stays.
pub fn colored(text: &[u8], sees: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let (sign, next) = sign(text, at);
        at = next;
        match sign {
            Sign::Byte(byte) => out.push(byte),
            Sign::Code(letter) => {
                out.push(b'$');
                out.push(letter);
            }
            Sign::Color(plane, letter) => {
                if sees && let Some(color) = code(plane, letter) {
                    out.extend_from_slice(color.as_bytes());
                }
            }
            Sign::CutOff => {}
        }
    }
    if sees {
        out.extend_from_slice(NORMAL.as_bytes());
    }
    out
}

/// A text of which [`colored`] makes the same text again, without a color.
///
/// ```
/// use game::color::{as_written, colored};
///
/// let line = b"say $n has $$5 $CR$";
/// assert_eq!(colored(&as_written(line), false), line);
/// ```
pub fn as_written(text: &[u8]) -> Vec<u8> {
    let bytes = text.iter().copied();
    let all = bytes.flat_map(|byte| std::iter::repeat_n(byte, 1 + usize::from(is_twice(byte))));
    all.collect()
}

fn code(plane: u8, letter: u8) -> Option<&'static str> {
    Some(match (plane, letter) {
        (b'C', b'K' | b'k') => "\x1b[30m",
        (b'C', b'R') => "\x1b[31;1m",
        (b'C', b'r') => RED,
        (b'C', b'G') => "\x1b[32;1m",
        (b'C', b'g') => GREEN,
        (b'C', b'Y') => "\x1b[33;1m",
        (b'C', b'y') => "\x1b[33m",
        (b'C', b'B') => "\x1b[34;1m",
        (b'C', b'b') => "\x1b[34m",
        (b'C', b'M') => "\x1b[35;1m",
        (b'C', b'm') => "\x1b[35m",
        (b'C', b'C') => "\x1b[36;1m",
        (b'C', b'c') => "\x1b[36m",
        // The capital letter is the darker one.
        (b'C', b'W') => "\x1b[37m",
        (b'C', b'w') => "\x1b[37;1m",
        (b'C', b'N') => NORMAL,
        (b'c', b'k') => "\x1b[40m",
        (b'c', b'r') => "\x1b[41m",
        (b'c', b'g') => "\x1b[42m",
        (b'c', b'y') => "\x1b[43m",
        (b'c', b'b') => "\x1b[44m",
        (b'c', b'm') => "\x1b[45m",
        (b'c', b'c') => "\x1b[46m",
        (b'c', b'w') => "\x1b[47m",
        _ => return None,
    })
}

/// The same for the text of an [`Act`](crate::telling::Act), which knows three letters more.
pub(crate) fn code_in_act(plane: u8, letter: u8) -> Option<&'static str> {
    match (plane, letter) {
        (b'C', b'O') => Some("\x1b[33;1m"),
        (b'C', b'o') => Some("\x1b[33m"),
        (b'C', b'v') => Some("\x1b[35m"),
        _ => code(plane, letter),
    }
}
