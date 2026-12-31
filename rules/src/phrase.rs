//! Reading `$` codes vs literal player-typed text (A9).
//!
//! Only text from game code, world files, or monster programs (`Source::Coded`) is scanned for
//! `$` codes and colors. Text that a player typed (`Source::Typed`) is always emitted byte-for-byte
//! verbatim so `$` can never be interpreted as a formatting code.

use alloc::vec::Vec;

/// Whether a slice of text may contain `$` codes or is player-typed literal bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Text from our own source, world files, or monster programs: `$` codes are read.
    Coded,
    /// Text that a player typed: every byte is emitted verbatim.
    Typed,
}

/// What stands at one place of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    /// This byte itself. In `Source::Coded`, `$$` is one `$`, and so is one at the end of the text.
    /// In `Source::Typed`, every byte is emitted as `Sign::Byte(byte)`.
    Byte(u8),
    /// `$` and this letter (only in `Source::Coded`).
    Code(u8),
    /// `$C` or `$c`, and the letter of the color (only in `Source::Coded`).
    Color(u8, u8),
    /// `$C` or `$c` at the end of the text, without a color (only in `Source::Coded`).
    CutOff,
}

/// What stands at `at` in `text`, and where the next step begins.
/// Returns `None` when `at >= text.len()`.
pub fn next_sign(source: Source, text: &[u8], at: usize) -> Option<(Sign, usize)> {
    if at >= text.len() {
        return None;
    }
    let byte = text[at];
    match source {
        Source::Typed => Some((Sign::Byte(byte), at + 1)),
        Source::Coded => {
            if byte != b'$' || text.len() - at < 2 {
                return Some((Sign::Byte(byte), at + 1));
            }
            let letter = text[at + 1];
            if letter == b'$' {
                Some((Sign::Byte(b'$'), at + 2))
            } else if letter != b'C' && letter != b'c' {
                Some((Sign::Code(letter), at + 2))
            } else if text.len() - at < 3 {
                Some((Sign::CutOff, at + 2))
            } else {
                Some((Sign::Color(letter, text[at + 2]), at + 3))
            }
        }
    }
}

/// Tokenize an entire byte slice according to its `Source`.
/// For `Source::Typed`, every byte becomes `Sign::Byte(byte)` verbatim.
pub fn tokenize(source: Source, text: &[u8]) -> Vec<Sign> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        match next_sign(source, text, at) {
            Some((sign, next)) => {
                out.push(sign);
                at = next;
            }
            None => break,
        }
    }
    out
}

#[cfg(kani)]
mod proofs {
    use super::*;

    const MOST: usize = 5;

    #[kani::proof]
    #[kani::unwind(8)]
    fn typed_text_never_emits_a_code() {
        let bytes: [u8; MOST] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= MOST);
        let text = &bytes[..len];
        let tokens = tokenize(Source::Typed, text);
        assert!(tokens.len() == len);
        let mut i = 0;
        while i < len {
            assert!(tokens[i] == Sign::Byte(text[i]));
            i += 1;
        }
        kani::cover!(len >= 2 && text[0] == b'$' && text[1] == b'N', "typed $N");
        kani::cover!(
            len >= 3 && text[0] == b'$' && text[1] == b'c' && text[2] == b'r',
            "typed color"
        );
    }

    #[kani::proof]
    #[kani::unwind(8)]
    #[kani::should_panic]
    fn reading_a_typed_dollar_as_a_code_is_noticed() {
        let bytes: [u8; 2] = [b'$', b'N'];
        let tokens = tokenize(Source::Typed, &bytes);
        kani::cover!(tokens.len() == 2, "two literal bytes");
        assert!(tokens[0] == Sign::Code(b'N'));
    }
}
